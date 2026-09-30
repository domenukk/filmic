use super::*;

/// Mid-grey sample value.
const MID_GREY: u8 = 128;
/// Dark sample value.
const DARK: u8 = 10;
/// Bright sample value.
const BRIGHT: u8 = 240;
/// Largest deviation Lanczos3 ringing may add to a flat or step image here.
const RESAMPLE_TOLERANCE: u8 = 12;
/// Source edge length for the downscale tests.
const SOURCE_EDGE: u32 = 16;
/// Target edge length for the downscale tests.
const TARGET_EDGE: u32 = 8;

fn solid(size: PixelSize, value: u8) -> RgbBuffer {
    RgbBuffer {
        width: size.width,
        height: size.height,
        pixels: vec![value; usize::try_from(size.pixel_count()).expect("fits") * RGB_CHANNELS],
    }
}

fn square(edge: u32) -> PixelSize {
    PixelSize {
        width: edge,
        height: edge,
    }
}

#[test]
fn crop_and_orient_moves_whole_pixels() {
    // 3×2 image whose red channel holds the pixel index; green/blue mirror it.
    let size = PixelSize {
        width: 3,
        height: 2,
    };
    let pixels = (0u8..6).flat_map(|index| [index, index, index]).collect();
    let image = RgbBuffer {
        width: size.width,
        height: size.height,
        pixels,
    };
    let region = PixelRect {
        x: 1,
        y: 0,
        width: 2,
        height: 2,
    };
    // Crop  1 2   then rotate 90° clockwise:  4 1
    //       4 5                               5 2
    let out = crop_and_orient(image, region, TiffOrientation::RightTop).expect("crop");
    assert_eq!((out.width, out.height), (2, 2));
    let reds: Vec<u8> = out
        .pixels
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .map(|p| p[0])
        .collect();
    assert_eq!(reds, vec![4, 1, 5, 2]);
    assert!(
        out.pixels
            .as_chunks::<RGB_CHANNELS>()
            .0
            .iter()
            .all(|p| p[0] == p[1] && p[1] == p[2])
    );
}

#[test]
fn downscale_keeps_flat_fields_and_edge_positions() {
    let flat = downscale_lanczos3(solid(square(SOURCE_EDGE), MID_GREY), square(TARGET_EDGE))
        .expect("downscale");
    assert_eq!((flat.width, flat.height), (TARGET_EDGE, TARGET_EDGE));
    assert!(
        flat.pixels.iter().all(|&v| v.abs_diff(MID_GREY) <= 1),
        "flat field changed"
    );

    // Left half dark, right half bright.
    let mut step = solid(square(SOURCE_EDGE), DARK);
    for (index, pixel) in step
        .pixels
        .as_chunks_mut::<RGB_CHANNELS>()
        .0
        .iter_mut()
        .enumerate()
    {
        if index % SOURCE_EDGE as usize >= (SOURCE_EDGE / 2) as usize {
            pixel.fill(BRIGHT);
        }
    }
    let small = downscale_lanczos3(step, square(TARGET_EDGE)).expect("downscale");
    let row = &small.pixels[..TARGET_EDGE as usize * RGB_CHANNELS];
    let first = row[0];
    let last = row[row.len() - 1];
    assert!(
        first.abs_diff(DARK) <= RESAMPLE_TOLERANCE,
        "left edge {first}"
    );
    assert!(
        last.abs_diff(BRIGHT) <= RESAMPLE_TOLERANCE,
        "right edge {last}"
    );
}

#[test]
fn downscale_refuses_upscaling_and_passes_through_same_size() {
    let source = || solid(square(TARGET_EDGE), MID_GREY);
    let err = downscale_lanczos3(source(), square(SOURCE_EDGE)).expect_err("upscale");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
    let err = downscale_lanczos3(source(), square(0)).expect_err("empty");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
    let same = downscale_lanczos3(source(), square(TARGET_EDGE)).expect("same size");
    assert_eq!(same.pixels, source().pixels);
    let copy = downscaled_lanczos3(&same, square(TARGET_EDGE)).expect("same-size copy");
    assert_eq!(copy.pixels, same.pixels);
    let err = downscaled_lanczos3(&same, square(SOURCE_EDGE)).expect_err("upscale");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
}

#[test]
fn identity_crop_returns_the_same_buffer() {
    let image = solid(square(TARGET_EDGE), MID_GREY);
    let pointer = image.pixels.as_ptr();
    let full = PixelRect::full(square(TARGET_EDGE));
    let out = crop_and_orient(image, full, TiffOrientation::TopLeft).expect("identity");
    assert_eq!(out.pixels.as_ptr(), pointer, "identity crop must not copy");
}
