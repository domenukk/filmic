use std::io::Cursor;

use bayer::{BayerDepth, CFA, Demosaic, RasterDepth, RasterMut};
use filmic_engine::constants::RGB_CHANNELS;

const GRID_WIDTH: usize = 4;
const GRID_HEIGHT: usize = 4;
const BAYER_RED: u8 = 255;
const BAYER_GREEN: u8 = 100;
const BAYER_BLUE: u8 = 50;

#[test]
fn test_demosaic_reference_oracle() {
    let bayer_buffer: Vec<u8> = vec![
        BAYER_RED,
        BAYER_GREEN,
        BAYER_RED,
        BAYER_GREEN, // Row 0
        BAYER_GREEN,
        BAYER_BLUE,
        BAYER_GREEN,
        BAYER_BLUE, // Row 1
        BAYER_RED,
        BAYER_GREEN,
        BAYER_RED,
        BAYER_GREEN, // Row 2
        BAYER_GREEN,
        BAYER_BLUE,
        BAYER_GREEN,
        BAYER_BLUE, // Row 3
    ];

    let mut dst_rgb = vec![0u8; GRID_WIDTH * GRID_HEIGHT * RGB_CHANNELS];

    let mut cursor = Cursor::new(&bayer_buffer[..]);
    let mut raster = RasterMut::new(GRID_WIDTH, GRID_HEIGHT, RasterDepth::Depth8, &mut dst_rgb);

    bayer::run_demosaic(
        &mut cursor,
        BayerDepth::Depth8,
        CFA::RGGB,
        Demosaic::Linear,
        &mut raster,
    )
    .expect("Oracle failed to demosaic");

    assert_eq!(dst_rgb.len(), GRID_WIDTH * GRID_HEIGHT * RGB_CHANNELS);

    let px_0_0_idx = 0;
    let r = dst_rgb[px_0_0_idx];
    let g = dst_rgb[px_0_0_idx + 1];
    let b = dst_rgb[px_0_0_idx + 2];

    println!("Top Left Pixel (0,0) Interpolated: R:{r}, G:{g}, B:{b}");

    assert_eq!(r, BAYER_RED);
    assert_eq!(
        g, BAYER_GREEN,
        "interpolated G at Red site (0,0) should be 100"
    );
    assert_eq!(
        b, BAYER_BLUE,
        "interpolated B at Red site (0,0) should be 50"
    );
}
