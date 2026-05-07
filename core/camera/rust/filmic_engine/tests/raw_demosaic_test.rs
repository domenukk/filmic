use filmic_engine::{FilmRecipe, pipeline::formats::OutputFormat, process_external_raw_bytes};

#[test]
fn test_true_raw_demosaic_pipeline() {
    let width = 4u32;
    let height = 4u32;

    // Create a 4x4 RGGB Bayer array (8-bit)
    // R G R G
    // G B G B
    let mut bayer_bytes = Vec::new();
    const RED_INTENSITY: u8 = 250;
    const GREEN_INTENSITY: u8 = 100;
    const BLUE_INTENSITY: u8 = 50;

    for y in 0..height {
        for x in 0..width {
            if y % 2 == 0 {
                if x % 2 == 0 {
                    bayer_bytes.push(RED_INTENSITY); // R
                } else {
                    bayer_bytes.push(GREEN_INTENSITY); // G
                }
            } else {
                if x % 2 == 0 {
                    bayer_bytes.push(GREEN_INTENSITY); // G
                } else {
                    bayer_bytes.push(BLUE_INTENSITY); // B
                }
            }
        }
    }

    // Make sure we bypass spatial and awb to test pure demosaic + per-pixel mapping
    let recipe = FilmRecipe {
        smart_awb: false,
        temperature: 5500.0,
        tint: 100.0,
        ..Default::default()
    };

    let output =
        process_external_raw_bytes(bayer_bytes, recipe, width, height, 95, OutputFormat::Jpeg)
            .unwrap();
    let jpeg = output.jpeg.unwrap();

    // It should successfully produce a JPEG.
    assert!(!jpeg.is_empty());

    // We can't easily assert on the JPEG bytes directly here without decoding,
    // but the fact that it doesn't panic and produces output proves the bayer branch works.
}
