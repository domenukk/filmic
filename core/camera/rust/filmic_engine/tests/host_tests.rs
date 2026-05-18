#[cfg(test)]
mod tests {

    const JPEG_SOI_0: u8 = 0xFF;
    const JPEG_SOI_1: u8 = 0xD8;
    const MIN_PHOTO_VARIANCE: f32 = 50.0;
    const MIN_PHOTO_MEAN: f32 = 20.0;
    const MAX_PHOTO_MEAN: f32 = 235.0;
    const FALLBACK_WIDTH: u32 = 1012;
    const FALLBACK_HEIGHT: u32 = 759;

    // Mock AHardwareBuffer boundary
    pub struct MockAHardwareBuffer {
        data: Vec<u8>,
        width: u32,
        height: u32,
        _format: u32,
    }

    impl MockAHardwareBuffer {
        pub fn new(width: u32, height: u32, format: u32) -> Self {
            const BYTES_PER_PIXEL: usize = 4;
            let size = (width * height) as usize * BYTES_PER_PIXEL; // assuming RGBA/RAW
            Self {
                data: vec![0; size],
                width,
                height,
                _format: format,
            }
        }

        pub fn lock(&mut self) -> &mut [u8] {
            &mut self.data
        }
    }

    #[test]
    fn test_mock_ahardwarebuffer_creation() {
        const BYTES_PER_PIXEL: usize = 4;
        let mut buffer = MockAHardwareBuffer::new(1920, 1080, 0x20); // 0x20 is RAW_SENSOR
        assert_eq!(buffer.width, 1920);
        assert_eq!(buffer.height, 1080);

        let data = buffer.lock();
        assert_eq!(data.len(), 1920 * 1080 * BYTES_PER_PIXEL);
        const MAX_BRIGHTNESS: u8 = 255;
        data[0] = MAX_BRIGHTNESS;
        assert_eq!(data[0], MAX_BRIGHTNESS);
    }

    // Validate DNG forward matrices math
    // A simplified DNG forward matrix application: [R, G, B] * Matrix3x3
    fn apply_color_matrix(rgb: [f32; 3], matrix: &[f32; 9]) -> [f32; 3] {
        [
            rgb[0] * matrix[0] + rgb[1] * matrix[1] + rgb[2] * matrix[2],
            rgb[0] * matrix[3] + rgb[1] * matrix[4] + rgb[2] * matrix[5],
            rgb[0] * matrix[6] + rgb[1] * matrix[7] + rgb[2] * matrix[8],
        ]
    }

    #[test]
    fn test_dng_forward_matrix() {
        // Identity matrix
        let identity = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

        let rgb = [0.5, 0.2, 0.8];
        let result = apply_color_matrix(rgb, &identity);
        assert_eq!(result, rgb);

        // Simple scale
        let scale = [2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0];
        let result = apply_color_matrix(rgb, &scale);
        assert_eq!(result, [1.0, 0.4, 1.6]);
    }

    #[test]
    fn test_jpeg_encoding() {
        let width = 2;
        let height = 2;
        // Red, Green, Blue, White pixels
        let rgb_data = vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];
        let buffer = filmic_engine::pipeline::RgbBuffer {
            width,
            height,
            pixels: rgb_data,
        };
        let jpeg_bytes = filmic_engine::encode_jpeg(&buffer, 95).expect("Failed to encode JPEG");
        assert!(!jpeg_bytes.is_empty());
        // Verify JPEG magic bytes
        assert_eq!(jpeg_bytes[0], 0xFF);
        assert_eq!(jpeg_bytes[1], 0xD8);
    }

    #[test]
    fn test_wgsl_shader_compilation() {
        use filmic_engine::{
            shaders::{DEMOSAIC_SHADER_WGSL, compile_wgsl_to_spirv},
            vulkan::shader_bindings::preprocess_shader,
        };

        // 5.1 Demosaic Compute Shader test
        let demosaic_spv = compile_wgsl_to_spirv(&preprocess_shader(DEMOSAIC_SHADER_WGSL))
            .expect("Failed to compile Demosaic WGSL to SPIR-V");
        assert!(!demosaic_spv.is_empty());
    }

    #[test]
    fn test_receive_raws_from_other_apps() {
        // Test that we can process pure DNG bytes as if received via an Intent from a gallery
        use filmic_engine::{
            pipeline::{formats::OutputFormat, process_external_raw_bytes},
            recipe::FilmRecipe,
        };

        let file_bytes = std::fs::read("test_data/dngs/sample1.dng").expect("Failed to read dng");

        // Emulate the JNI logic that extracts dimensions and CFA data using rawloader
        let mut cursor = std::io::Cursor::new(&file_bytes);
        let mut width = FALLBACK_WIDTH;
        let mut height = FALLBACK_HEIGHT;
        let mut raw_bytes = file_bytes.clone();

        match rawloader::decode(&mut cursor) {
            Ok(mut raw) => {
                width = raw.width as u32;
                height = raw.height as u32;
                match &mut raw.data {
                    rawloader::RawImageData::Integer(data) => {
                        filmic_engine::pipeline::raw::normalize_raw_image(
                            raw.width,
                            raw.height,
                            &raw.cfa,
                            &raw.blacklevels,
                            &raw.whitelevels,
                            data,
                        );
                        let byte_slice = unsafe {
                            std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2)
                        };
                        raw_bytes = byte_slice.to_vec();
                    }
                    other => {
                        eprintln!(
                            "Warning: Expected Integer raw image data in sample1.dng, got {:?}",
                            other
                        );
                    }
                }
            }
            Err(e) => {
                eprintln!(
                    "Warning: Failed to decode sample1.dng with rawloader: {:?}",
                    e
                );
            }
        }

        let recipe = FilmRecipe::default();
        let output =
            process_external_raw_bytes(raw_bytes, recipe, width, height, 95, OutputFormat::Jpeg)
                .unwrap();
        let jpeg_bytes = output.jpeg.unwrap();

        assert!(!jpeg_bytes.is_empty());
        assert_eq!(jpeg_bytes[0], JPEG_SOI_0);
        assert_eq!(jpeg_bytes[1], JPEG_SOI_1);

        // Decode JPEG to verify content makes sense
        let img = image::load_from_memory(&jpeg_bytes).expect("Failed to decode produced JPEG");
        let rgb = img.to_rgb8();

        // Calculate mean and variance of a sample of pixels
        let mut sum = 0.0;
        let mut count = 0;
        let mut pixels = Vec::new();

        for y in (0..height).step_by(10) {
            for x in (0..width).step_by(10) {
                let pixel = rgb.get_pixel(x, y);
                let luma =
                    0.299 * pixel[0] as f32 + 0.587 * pixel[1] as f32 + 0.114 * pixel[2] as f32;
                sum += luma;
                pixels.push(luma);
                count += 1;
            }
        }
        let mean = sum / count as f32;

        let mut var_sum = 0.0;
        for luma in &pixels {
            let diff = luma - mean;
            var_sum += diff * diff;
        }
        let variance = var_sum / count as f32;

        println!("Decoded image mean: {}, variance: {}", mean, variance);

        // Assert that the image is not flat (variance should be non-zero for a real photo)
        assert!(
            variance > MIN_PHOTO_VARIANCE,
            "Image is too uniform! Variance: {}",
            variance
        );
        // Assert that it's not completely black or white
        assert!(
            mean > MIN_PHOTO_MEAN && mean < MAX_PHOTO_MEAN,
            "Image brightness is outside reasonable range! Mean: {}",
            mean
        );

        // Decode JPEG to verify content makes sense
        let img = image::load_from_memory(&jpeg_bytes).expect("Failed to decode produced JPEG");
        let rgb = img.to_rgb8();

        // Calculate mean and variance of a sample of pixels
        let mut sum = 0.0;
        let mut count = 0;
        let mut pixels = Vec::new();

        for y in (0..height).step_by(10) {
            for x in (0..width).step_by(10) {
                let pixel = rgb.get_pixel(x, y);
                let luma =
                    0.299 * pixel[0] as f32 + 0.587 * pixel[1] as f32 + 0.114 * pixel[2] as f32;
                sum += luma;
                pixels.push(luma);
                count += 1;
            }
        }
        let mean = sum / count as f32;

        let mut var_sum = 0.0;
        for luma in &pixels {
            let diff = luma - mean;
            var_sum += diff * diff;
        }
        let variance = var_sum / count as f32;

        println!("Decoded image mean: {}, variance: {}", mean, variance);

        // Assert that the image is not flat (variance should be non-zero for a real photo)
        assert!(
            variance > MIN_PHOTO_VARIANCE,
            "Image is too uniform! Variance: {}",
            variance
        );
        // Assert that it's not completely black or white
        assert!(
            mean > 20.0 && mean < 235.0,
            "Image brightness is outside reasonable range! Mean: {}",
            mean
        );
    }

    #[test]
    fn test_reload_raws_we_wrote_earlier() {
        // Test that we can read back a DNG that we saved to MediaStore
        use filmic_engine::{
            pipeline::{formats::OutputFormat, process_external_raw_bytes},
            recipe::FilmRecipe,
        };

        // In RawProcessingService, we write "image/x-adobe-dng". We use sample1.dng as a proxy.
        let file_bytes = std::fs::read("test_data/dngs/sample1.dng").expect("Failed to read dng");

        // We must successfully extract the CFA format using rawloader
        let mut cursor = std::io::Cursor::new(&file_bytes);
        let raw = rawloader::decode(&mut cursor).expect("Failed to decode previously written DNG");

        assert!(raw.width > 0);
        assert!(raw.height > 0);

        let extracted_cfa = match &raw.data {
            rawloader::RawImageData::Integer(data) => unsafe {
                std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2)
            },
            _ => panic!("Expected integer data for raw image"),
        };

        let recipe = FilmRecipe::default();
        let output = process_external_raw_bytes(
            extracted_cfa.to_vec(),
            recipe,
            raw.width as u32,
            raw.height as u32,
            95,
            OutputFormat::Jpeg,
        )
        .unwrap();
        let jpeg_bytes = output.jpeg.unwrap();

        assert!(!jpeg_bytes.is_empty());
        assert_eq!(jpeg_bytes[0], JPEG_SOI_0);
        assert_eq!(jpeg_bytes[1], JPEG_SOI_1);
    }
}
