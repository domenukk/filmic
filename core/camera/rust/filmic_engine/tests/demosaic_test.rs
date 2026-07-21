use std::io::Cursor;

use bayer::{BayerDepth, CFA, Demosaic, RasterDepth, RasterMut};

/// We will use this module to validate our GPU-bound math.
/// But for now, we'll write a simple test that confirms our test framework
/// can parse a tiny Bayer array and compare it against the CPU oracle.

#[test]
fn test_demosaic_reference_oracle() {
    // 1. Create a tiny 4x4 RGGB Bayer grid.
    // Pattern:
    // R  G
    // G  B
    // Let's assume an 8-bit depth for simplicity in this specific unit test.

    let width = 4;
    let height = 4;

    // R, G
    // G, B
    let bayer_buffer: Vec<u8> = vec![
        255, 100, 255, 100, // Row 0
        100, 50, 100, 50, // Row 1
        255, 100, 255, 100, // Row 2
        100, 50, 100, 50, // Row 3
    ];

    let mut dst_rgb = vec![0u8; width * height * 3];

    // 2. Invoke the `bayer` CPU crate as our ground truth oracle.
    // It will interpolate the missing colors using standard Bilinear.
    let mut cursor = Cursor::new(&bayer_buffer[..]);
    let mut raster = RasterMut::new(width, height, RasterDepth::Depth8, &mut dst_rgb);

    bayer::run_demosaic(
        &mut cursor,
        BayerDepth::Depth8,
        CFA::RGGB,
        Demosaic::Linear,
        &mut raster,
    )
    .expect("Oracle failed to demosaic");

    // Let's assert the length is correct.
    assert_eq!(dst_rgb.len(), width * height * 3);

    // Pixel (0,0) is Red in RGGB. The surrounding pixels are G, G, B.
    // The oracle should have interpolated the Green and Blue values for pixel 0,0.
    let px_0_0_idx = 0;
    let r = dst_rgb[px_0_0_idx];
    let g = dst_rgb[px_0_0_idx + 1];
    let b = dst_rgb[px_0_0_idx + 2];

    println!("Top Left Pixel (0,0) Interpolated: R:{r}, G:{g}, B:{b}");

    // We expect absolute Red (255) to be preserved.
    assert_eq!(r, 255);

    // Green at a Red site (0,0): interpolated from adjacent G pixels.
    // With bilinear on a 4×4 border pixel, expect ≈100.
    assert_eq!(g, 100, "interpolated G at Red site (0,0) should be 100");

    // Blue at a Red site (0,0): interpolated from diagonal B pixel.
    // Nearest B is at (1,1)=50, so expect ≈50.
    assert_eq!(b, 50, "interpolated B at Red site (0,0) should be 50");
}
