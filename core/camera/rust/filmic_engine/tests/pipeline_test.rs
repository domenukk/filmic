use filmic_engine::{
    constants::{
        BYTE_TO_U16_SCALE, BYTES_PER_U16, ICC_PROFILE_HEADER, JPEG_APP2_MARKER, JPEG_SOI_MARKER,
        LUMA_B, LUMA_G, LUMA_R, LUMA_SUM_TOLERANCE, MID_GRAY_U8, MIN_TIFF_HEADER_BYTES,
        RGB_CHANNELS, U8_MODULUS, U16_MODULUS,
    },
    pipeline::{RgbBuffer, encode_jpeg, export_dng},
};

const WIDTH: u32 = 32;
const HEIGHT: u32 = 32;
const LOW_QUALITY: u8 = 10;
const HIGH_QUALITY: u8 = 100;
const APP2_PAYLOAD_OFFSET: usize = 4;

/// Asserts that the JPEG preview `thumbnail` is exactly the compact thumbnail encoding of the
/// lossless live-viewfinder `render` (bit-identical pixels in, deterministic encoder out).
fn assert_thumbnail_matches_render(render: &[u8], thumbnail: &[u8], context: &str) {
    let reference = image::load_from_memory(render)
        .expect("decode viewfinder render")
        .to_rgb8();
    let expected = filmic_engine::color_science::encode_preview_thumbnail_jpeg(
        filmic_engine::color_science::Rgb8Image {
            pixels: reference.as_raw(),
            width: reference.width(),
            height: reference.height(),
        },
    )
    .expect("encode reference thumbnail");
    assert!(
        expected == thumbnail,
        "{context}: preview thumbnail differs from the render"
    );
}

#[test]
fn rgb_buffer_dimensions_and_pixel_count() {
    let buffer = RgbBuffer::try_new_rgb(WIDTH, HEIGHT).expect("buffer allocation");

    assert_eq!(buffer.width, WIDTH);
    assert_eq!(buffer.height, HEIGHT);

    let expected_len = WIDTH as usize * HEIGHT as usize * RGB_CHANNELS;
    assert_eq!(buffer.pixels.len(), expected_len);
    assert!(
        buffer.pixels.iter().all(|&b| b == 0),
        "fresh buffer should be zero-initialized"
    );
}

#[test]
fn encode_jpeg_produces_valid_soi_and_embedded_icc_profile() {
    let buffer = RgbBuffer::try_new_rgb(WIDTH, HEIGHT).expect("buffer allocation");
    let jpeg = encode_jpeg(&buffer, HIGH_QUALITY).expect("JPEG encoding");

    // Verify SOI marker
    assert_eq!(
        &jpeg[..JPEG_SOI_MARKER.len()],
        &JPEG_SOI_MARKER,
        "JPEG must start with SOI marker"
    );

    // Verify APP2 ICC_PROFILE segment immediately after SOI
    assert_eq!(
        &jpeg[JPEG_SOI_MARKER.len()..APP2_PAYLOAD_OFFSET],
        &JPEG_APP2_MARKER,
        "APP2 marker must follow SOI for ICC embedding"
    );

    // Find the ICC_PROFILE header string inside the APP2 segment
    let app2_payload = &jpeg[APP2_PAYLOAD_OFFSET..];
    let found_icc = app2_payload
        .windows(ICC_PROFILE_HEADER.len())
        .any(|w| w == ICC_PROFILE_HEADER);
    assert!(
        found_icc,
        "embedded ICC_PROFILE header not found in APP2 segment"
    );
}

#[test]
fn different_quality_levels_produce_different_sizes() {
    let mut buffer = RgbBuffer::try_new_rgb(WIDTH, HEIGHT).expect("buffer allocation");
    // Fill with non-uniform data so compression actually varies with quality
    for (i, pixel) in buffer.pixels.iter_mut().enumerate() {
        *pixel = u8::try_from(i % U8_MODULUS).expect("modulo U8_MODULUS fits in u8");
    }

    let low_quality_jpeg = encode_jpeg(&buffer, LOW_QUALITY).expect("low quality encode");
    let high_quality_jpeg = encode_jpeg(&buffer, HIGH_QUALITY).expect("high quality encode");

    assert!(
        high_quality_jpeg.len() > low_quality_jpeg.len(),
        "high quality ({} B) should be larger than low quality ({} B)",
        high_quality_jpeg.len(),
        low_quality_jpeg.len()
    );
}

#[test]
fn export_dng_roundtrip_8bit() {
    let raw_data = vec![MID_GRAY_U8; WIDTH as usize * HEIGHT as usize];
    let dng = export_dng(raw_data, WIDTH, HEIGHT).expect("DNG export");

    // TIFF/DNG files start with byte order marker (II = 0x4949 little-endian or MM = 0x4D4D big-endian)
    assert!(
        dng.len() > MIN_TIFF_HEADER_BYTES,
        "DNG output should contain at least a TIFF header"
    );
    let is_tiff = (dng[0] == b'I' && dng[1] == b'I') || (dng[0] == b'M' && dng[1] == b'M');
    assert!(
        is_tiff,
        "DNG must start with a valid TIFF byte-order marker"
    );
}

#[test]
fn export_dng_roundtrip_16bit() {
    const SENSOR_NOISE_PRIME_A: u32 = 0x9E37_79B1;
    const SENSOR_NOISE_PRIME_B: u32 = 0x85EB_CA6B;
    const NOISE_SHIFT_16: u32 = 16;
    const NOISE_SHIFT_13: u32 = 13;

    let pixel_count = WIDTH as usize * HEIGHT as usize;
    let mut expected_samples = Vec::with_capacity(pixel_count);
    let mut raw_data = Vec::with_capacity(pixel_count * BYTES_PER_U16);
    let mut raw_8bit = Vec::with_capacity(pixel_count);
    for i in 0..pixel_count {
        let idx = u32::try_from(i).expect("pixel index fits in u32");
        let mut h = idx.wrapping_add(1).wrapping_mul(SENSOR_NOISE_PRIME_A);
        h = (h ^ (h >> NOISE_SHIFT_16)).wrapping_mul(SENSOR_NOISE_PRIME_B);
        h ^= h >> NOISE_SHIFT_13;
        let val = u16::try_from(h % u32::try_from(U16_MODULUS).expect("U16_MODULUS fits u32"))
            .expect("modulo U16_MODULUS fits in u16");
        expected_samples.push(val);
        raw_data.extend_from_slice(&val.to_le_bytes());
        raw_8bit.push(u8::try_from(val / BYTE_TO_U16_SCALE).expect("MSB quantized sample fits u8"));
    }

    let dng = export_dng(raw_data, WIDTH, HEIGHT).expect("16-bit DNG export");

    let is_tiff = (dng[0] == b'I' && dng[1] == b'I') || (dng[0] == b'M' && dng[1] == b'M');
    assert!(
        is_tiff,
        "16-bit DNG must start with a valid TIFF byte-order marker"
    );

    let decoded = filmic_engine::pipeline::negative::decode_and_normalize_mosaic(&dng)
        .expect("lossless Deflate 16-bit DNG must round-trip decode");
    assert_eq!(decoded.size.width, WIDTH);
    assert_eq!(decoded.size.height, HEIGHT);
    assert_eq!(
        decoded.samples, expected_samples,
        "16-bit lossless Deflate DNG must preserve every sample bit-exactly"
    );

    let inspected =
        filmic_engine::api::inspect_raw_dng_bytes(dng.clone()).expect("inspect 16-bit DNG");
    assert_eq!(inspected.width, WIDTH);
    assert_eq!(inspected.height, HEIGHT);
    assert!(inspected.white_levels.iter().all(|&wl| wl == u16::MAX));
    assert!(inspected.wb_coeffs.iter().all(|w| w.is_finite()));

    // For the same non-linear scene, 16-bit lossless Deflate DNG carries twice the bit-depth
    // entropy of its 8-bit quantized counterpart.
    let dng_8bit = export_dng(raw_8bit, WIDTH, HEIGHT).expect("8-bit DNG for comparison");
    assert!(
        dng.len() > dng_8bit.len(),
        "16-bit DNG ({} B) should be larger than 8-bit DNG ({} B)",
        dng.len(),
        dng_8bit.len()
    );
}

#[test]
fn luma_constants_sum_to_one() {
    let sum = LUMA_R + LUMA_G + LUMA_B;
    assert!(
        (sum - 1.0).abs() < LUMA_SUM_TOLERANCE,
        "LUMA_R + LUMA_G + LUMA_B = {sum}, expected ≈ 1.0"
    );
}

#[test]
fn embedded_icc_profile_has_d50_pcs_bradford_adapted_srgb_primaries_and_iec_trc() {
    const S15_FIXED_16_SCALE: f32 = 65_536.0;
    const EXPECTED_D50_X: f32 = 0.9642;
    const EXPECTED_D50_Y: f32 = 1.0000;
    const EXPECTED_D50_Z: f32 = 0.8249;
    const EXPECTED_IEC_TRC_LINEAR_SLOPE_C: i32 = 5072;

    let buffer = RgbBuffer::try_new_rgb(WIDTH, HEIGHT).expect("buffer allocation");
    let jpeg = encode_jpeg(&buffer, HIGH_QUALITY).expect("JPEG encoding");
    // SOI (2) + APP2 marker (2) + segment_len (2) + ICC_PROFILE\0 (12) + chunk_num/total (2) = 20
    let icc_start =
        JPEG_SOI_MARKER.len() + JPEG_APP2_MARKER.len() + 2 + ICC_PROFILE_HEADER.len() + 2;
    let seg_len = u16::from_be_bytes([jpeg[4], jpeg[5]]) as usize;
    let icc_end = JPEG_SOI_MARKER.len() + JPEG_APP2_MARKER.len() + seg_len;
    let icc = &jpeg[icc_start..icc_end];

    let tag_count = u32::from_be_bytes([icc[128], icc[129], icc[130], icc[131]]) as usize;
    let mut r_xyz = [0.0f32; 3];
    let mut g_xyz = [0.0f32; 3];
    let mut b_xyz = [0.0f32; 3];
    let mut wtpt = [0.0f32; 3];

    for i in 0..tag_count {
        let off = 132 + i * 12;
        let sig = &icc[off..off + 4];
        let t_off =
            u32::from_be_bytes([icc[off + 4], icc[off + 5], icc[off + 6], icc[off + 7]]) as usize;
        let parse_s15_fixed16 = |b0: u8, b1: u8, b2: u8, b3: u8| -> f32 {
            let int_part = i16::from_be_bytes([b0, b1]);
            let frac_part = u16::from_be_bytes([b2, b3]);
            f32::from(int_part) + f32::from(frac_part) / S15_FIXED_16_SCALE
        };
        let read_xyz = |base: usize| -> [f32; 3] {
            let x = parse_s15_fixed16(icc[base + 8], icc[base + 9], icc[base + 10], icc[base + 11]);
            let y = parse_s15_fixed16(
                icc[base + 12],
                icc[base + 13],
                icc[base + 14],
                icc[base + 15],
            );
            let z = parse_s15_fixed16(
                icc[base + 16],
                icc[base + 17],
                icc[base + 18],
                icc[base + 19],
            );
            [x, y, z]
        };
        match sig {
            b"wtpt" => wtpt = read_xyz(t_off),
            b"rXYZ" => r_xyz = read_xyz(t_off),
            b"gXYZ" => g_xyz = read_xyz(t_off),
            b"bXYZ" => b_xyz = read_xyz(t_off),
            b"rTRC" | b"gTRC" | b"bTRC" => {
                let c_raw = i32::from_be_bytes([
                    icc[t_off + 24],
                    icc[t_off + 25],
                    icc[t_off + 26],
                    icc[t_off + 27],
                ]);
                assert_eq!(
                    c_raw, EXPECTED_IEC_TRC_LINEAR_SLOPE_C,
                    "IEC 61966-2-1 parametric TRC linear slope c must be 1/12.92 (5072/65536)"
                );
            }
            _ => {}
        }
    }

    assert!((wtpt[0] - EXPECTED_D50_X).abs() < 1e-3);
    assert!((wtpt[1] - EXPECTED_D50_Y).abs() < 1e-3);
    assert!((wtpt[2] - EXPECTED_D50_Z).abs() < 1e-3);

    let sum_x = r_xyz[0] + g_xyz[0] + b_xyz[0];
    let sum_y = r_xyz[1] + g_xyz[1] + b_xyz[1];
    let sum_z = r_xyz[2] + g_xyz[2] + b_xyz[2];
    assert!(
        (sum_x - EXPECTED_D50_X).abs() < 1e-3
            && (sum_y - EXPECTED_D50_Y).abs() < 1e-3
            && (sum_z - EXPECTED_D50_Z).abs() < 1e-3,
        "D50-adapted RGB XYZ colorants must sum to D50 PCS ({sum_x}, {sum_y}, {sum_z})"
    );
}

const SCENE_SIZE: u32 = 32;
const SCENE_SAMPLE_X: u32 = 16;
const SKY_SAMPLE_Y: u32 = 4;
const BRIGHT_WHITE_MIN: u8 = 250;
const CHROME_64_SLIDE_SKY_MIN: u8 = 215;
const CHROME_64_NEUTRAL_EV_SKY_MIN: u8 = 245;
const NEUTRAL_RED_BLUE_TOLERANCE: u8 = 2;
const SCENE_JPEG_QUALITY: u8 = 95;

/// Four horizontal bands (white sky, yellow-green attic, terracotta roof, green wall) as packed
/// `RGB8` plus the matching 16-bit little-endian RGGB Bayer mosaic.
fn four_band_scene() -> (Vec<u8>, Vec<u8>) {
    let (w, h) = (SCENE_SIZE, SCENE_SIZE);
    let mut rgb = vec![0u8; (w * h * 3) as usize];
    let mut bayer_u16 = Vec::with_capacity((w * h * 2) as usize);
    for y in 0..h {
        for x in 0..w {
            let color: [u8; 3] = if y < 8 {
                [255, 255, 255] // White sky
            } else if y < 16 {
                [219, 254, 90] // Yellow-green attic
            } else if y < 24 {
                [172, 115, 91] // Terracotta brown roof
            } else {
                [52, 214, 101] // Green wall
            };
            let idx = ((y * w + x) * 3) as usize;
            rgb[idx..idx + 3].copy_from_slice(&color);

            let ch = match (y & 1, x & 1) {
                (0, 0) => color[0],
                (0, 1) | (1, 0) => color[1],
                _ => color[2],
            };
            let sample = u16::from(ch) * BYTE_TO_U16_SCALE;
            bayer_u16.extend_from_slice(&sample.to_le_bytes());
        }
    }
    (rgb, bayer_u16)
}

/// Develops [`four_band_scene`] through the viewfinder RGB path and the RAW Bayer path with
/// `stock`'s recipe, returning both decoded JPEGs after checking they share one backend.
fn develop_four_band_scene(
    stock: filmic_engine::presets::FilmStockId,
) -> (image::RgbImage, image::RgbImage) {
    use filmic_engine::{
        api::{develop_bayer_raw_bytes, develop_rgb_image},
        presets::preset_for_stock,
    };

    let (rgb, bayer_u16) = four_band_scene();
    let recipe = preset_for_stock(stock).recipe;
    let vf_out = develop_rgb_image(
        rgb,
        SCENE_SIZE,
        SCENE_SIZE,
        recipe.clone(),
        Some(stock),
        SCENE_JPEG_QUALITY,
    )
    .expect("viewfinder develop_rgb_image");
    let dng_out = develop_bayer_raw_bytes(
        bayer_u16,
        SCENE_SIZE,
        SCENE_SIZE,
        recipe,
        Some(stock),
        SCENE_JPEG_QUALITY,
        true,
    )
    .expect("darkroom develop_bayer_raw_bytes");
    assert_eq!(
        vf_out.execution_backend, dng_out.execution_backend,
        "Main preview and rendered DNG must use the exact same execution backend"
    );
    let decode = |jpeg: &[u8]| {
        image::load_from_memory(jpeg)
            .expect("decode developed jpeg")
            .to_rgb8()
    };
    (decode(&vf_out.jpeg_bytes), decode(&dng_out.jpeg_bytes))
}

#[test]
fn white_sky_stays_neutral_white_on_the_standard_stock_in_viewfinder_and_dng() {
    let (vf_img, dng_img) = develop_four_band_scene(filmic_engine::presets::FilmStockId::Standard);
    for (label, img) in [("Viewfinder", &vf_img), ("DNG", &dng_img)] {
        let sky = img.get_pixel(SCENE_SAMPLE_X, SKY_SAMPLE_Y).0;
        assert!(
            sky.iter().all(|&c| c >= BRIGHT_WHITE_MIN)
                && sky[0].abs_diff(sky[2]) <= NEUTRAL_RED_BLUE_TOLERANCE,
            "{label} sky {sky:?} must stay neutral white (>={BRIGHT_WHITE_MIN})"
        );
    }
}

#[test]
fn viewfinder_rgb_and_raw_dng_develop_produce_matching_colors_without_blue_taint() {
    use filmic_engine::{
        api::{
            LiveViewfinderFrameRequest, develop_dng_bytes, export_synthetic_raw_dng,
            render_live_viewfinder_frame,
        },
        presets::{FilmStockId, preset_for_stock},
        scopes::SyntheticScenePreset,
    };

    let recipe = preset_for_stock(FilmStockId::Chrome64).recipe;
    let (vf_img, dng_img) = develop_four_band_scene(FilmStockId::Chrome64);

    // Chrome 64 carries a calibrated -0.33 EV slide highlight-protection offset plus +80K AWB
    // warmth and a warm highlight split tone, so at stock default (-0.33 EV) the sky preserves
    // slide highlight headroom (>= CHROME_64_SLIDE_SKY_MIN) without turning blue/cyan, and when
    // dialed to 0.0 EV it reaches bright white (>= CHROME_64_NEUTRAL_EV_SKY_MIN).
    let vf_sky = vf_img.get_pixel(SCENE_SAMPLE_X, SKY_SAMPLE_Y).0;
    let dng_sky = dng_img.get_pixel(SCENE_SAMPLE_X, SKY_SAMPLE_Y).0;
    for (label, [r, g, b]) in [("Viewfinder", vf_sky), ("DNG", dng_sky)] {
        assert!(
            r >= CHROME_64_SLIDE_SKY_MIN && g >= CHROME_64_SLIDE_SKY_MIN,
            "{label} sky {:?} must preserve bright slide highlight (>= {CHROME_64_SLIDE_SKY_MIN})",
            [r, g, b]
        );
        assert!(
            b <= r && b <= g.saturating_add(NEUTRAL_RED_BLUE_TOLERANCE),
            "{label} sky {:?} must not pick up a blue taint",
            [r, g, b]
        );
    }

    let (rgb_zero_ev, _) = four_band_scene();
    let mut neutral_ev_recipe = recipe.clone();
    neutral_ev_recipe.exposure_compensation = 0.0;
    let zero_ev_out = filmic_engine::api::develop_rgb_image(
        rgb_zero_ev,
        SCENE_SIZE,
        SCENE_SIZE,
        neutral_ev_recipe,
        Some(FilmStockId::Chrome64),
        SCENE_JPEG_QUALITY,
    )
    .expect("viewfinder develop_rgb_image at 0.0 EV");
    let zero_ev_img = image::load_from_memory(&zero_ev_out.jpeg_bytes)
        .expect("decode 0.0 EV jpeg")
        .to_rgb8();
    let [zr, zg, zb] = zero_ev_img.get_pixel(SCENE_SAMPLE_X, SKY_SAMPLE_Y).0;
    assert!(
        zr >= CHROME_64_NEUTRAL_EV_SKY_MIN
            && zg >= CHROME_64_NEUTRAL_EV_SKY_MIN
            && zb <= zr
            && zb <= zg,
        "Chrome 64 at 0.0 EV sky [{zr}, {zg}, {zb}] must stay bright white (>= {CHROME_64_NEUTRAL_EV_SKY_MIN}) without blue taint"
    );

    for &(name, y) in &[
        ("sky", SKY_SAMPLE_Y),
        ("attic", 12),
        ("roof", 20),
        ("wall", 28),
    ] {
        let vf_px = vf_img.get_pixel(SCENE_SAMPLE_X, y).0;
        let dng_px = dng_img.get_pixel(SCENE_SAMPLE_X, y).0;
        for ch in 0..3 {
            let diff = (i16::from(vf_px[ch]) - i16::from(dng_px[ch])).abs();
            assert!(
                diff <= 8,
                "{name} channel {ch} diverged: VF={vf_px:?} vs DNG={dng_px:?}"
            );
        }
    }

    // Also verify render_live_viewfinder_frame (use_bayer_raw_pipeline = true) and
    // develop_dng_bytes on the same synthetic scene use the exact same pipeline and grading.
    let preview_frame = render_live_viewfinder_frame(LiveViewfinderFrameRequest {
        scene: SyntheticScenePreset::GoldenHourPortrait,
        width: 64,
        height: 64,
        recipe: recipe.clone(),
        stock_id: Some(FilmStockId::Chrome64),
        iso: 400,
        shutter_speed_s: 1.0 / 125.0,
        focus_distance_m: 1.2,
        time_sec: 0.0,
        use_bayer_raw_pipeline: true,
    })
    .expect("render_live_viewfinder_frame");
    let synth_dng = export_synthetic_raw_dng(
        SyntheticScenePreset::GoldenHourPortrait,
        64,
        64,
        400,
        1.0 / 125.0,
        1.2,
    )
    .expect("export_synthetic_raw_dng");
    let rendered_dng = develop_dng_bytes(synth_dng, recipe, Some(FilmStockId::Chrome64), 95)
        .expect("develop_dng_bytes");
    assert_eq!(
        preview_frame.execution_backend, rendered_dng.execution_backend,
        "Live viewfinder frame and rendered DNG must use the exact same pipeline"
    );
    assert_thumbnail_matches_render(
        &preview_frame.graded_bmp_bytes,
        &rendered_dng.preview_bmp_bytes,
        "Live viewfinder BMP and rendered DNG preview thumbnail must match",
    );
}

const HIGHLIGHT_TEST_SIZE: u32 = 32;
const HIGHLIGHT_CORE_MIN: u32 = 12;
const HIGHLIGHT_CORE_MAX: u32 = 20;
const CLOUD_RING_MIN: u32 = 8;
const CLOUD_RING_MAX: u32 = 24;
const CORE_SAMPLE_COORD: u32 = 16;
const CLOUD_SAMPLE_COORD: u32 = 10;
const SURROUND_SAMPLE_COORD: u32 = 4;
const DAYLIGHT_WB_R: f32 = 2.25;
const DAYLIGHT_WB_G: f32 = 1.00;
const DAYLIGHT_WB_B: f32 = 1.68;
const SURROUND_SCENE_LINEAR: f32 = 0.22;
const CLOUD_SCENE_LINEAR: f32 = 1.45;
const SUB_CLIP_SATURATION_FRAC: f32 = 0.985;
const U16_FULL_SCALE_F32: f32 = 65_535.0;
const MAX_NEUTRAL_HIGHLIGHT_DIFF: u8 = 8;
const SPECULAR_HIGHLIGHT_MIN_U8: u8 = 195;

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded f32 sensor code values fit in u16"
)]
fn build_clipped_highlight_bayer_rggb_u16() -> Vec<u8> {
    let mut bayer_le =
        Vec::with_capacity((HIGHLIGHT_TEST_SIZE * HIGHLIGHT_TEST_SIZE) as usize * BYTES_PER_U16);
    for y in 0..HIGHLIGHT_TEST_SIZE {
        for x in 0..HIGHLIGHT_TEST_SIZE {
            let in_core = (HIGHLIGHT_CORE_MIN..HIGHLIGHT_CORE_MAX).contains(&x)
                && (HIGHLIGHT_CORE_MIN..HIGHLIGHT_CORE_MAX).contains(&y);
            let in_cloud_ring = (CLOUD_RING_MIN..CLOUD_RING_MAX).contains(&x)
                && (CLOUD_RING_MIN..CLOUD_RING_MAX).contains(&y);
            let wb_gain = match (y & 1, x & 1) {
                (0, 0) => DAYLIGHT_WB_R,
                (0, 1) | (1, 0) => DAYLIGHT_WB_G,
                _ => DAYLIGHT_WB_B,
            };
            let norm = if in_core {
                1.0_f32
            } else if in_cloud_ring {
                (CLOUD_SCENE_LINEAR / wb_gain).clamp(0.0, SUB_CLIP_SATURATION_FRAC)
            } else {
                (SURROUND_SCENE_LINEAR / wb_gain).clamp(0.0, 1.0)
            };
            let sample = (norm * U16_FULL_SCALE_F32).round() as u16;
            bayer_le.extend_from_slice(&sample.to_le_bytes());
        }
    }
    bayer_le
}

#[test]
fn clipped_raw_highlights_reconstruct_neutral_without_magenta_cast() {
    use filmic_engine::{
        FilmRecipe,
        pipeline::{
            cfa::BayerCfa,
            negative::{decode_raw_image, normalized_mosaic},
            raw::{RawWhiteBalance, develop_raw_to_rgb},
        },
        presets::{FilmStockId, preset_for_stock},
    };

    let bayer_le = build_clipped_highlight_bayer_rggb_u16();
    let daylight_wb = RawWhiteBalance::from_rawloader_coeffs(&[
        DAYLIGHT_WB_R,
        DAYLIGHT_WB_G,
        DAYLIGHT_WB_B,
        DAYLIGHT_WB_G,
    ]);
    let mut recipe: FilmRecipe = preset_for_stock(FilmStockId::Standard).recipe;
    recipe.grain_amount = 0.0;
    recipe.vignette_amount = 0.0;

    let developed = develop_raw_to_rgb(
        &bayer_le,
        HIGHLIGHT_TEST_SIZE,
        HIGHLIGHT_TEST_SIZE,
        BayerCfa::Rggb,
        daylight_wb,
        &recipe,
    )
    .expect("develop_raw_to_rgb with asymmetric daylight WB");

    let sample_rgb = |buf: &RgbBuffer, x: u32, y: u32| -> [u8; RGB_CHANNELS] {
        let idx = ((y * buf.width + x) as usize) * RGB_CHANNELS;
        [buf.pixels[idx], buf.pixels[idx + 1], buf.pixels[idx + 2]]
    };

    for (zone, coord) in [
        ("specular_core", CORE_SAMPLE_COORD),
        ("clipped_green_cloud", CLOUD_SAMPLE_COORD),
    ] {
        let [r, g, b] = sample_rgb(&developed, coord, coord);
        assert!(
            r >= SPECULAR_HIGHLIGHT_MIN_U8
                && g >= SPECULAR_HIGHLIGHT_MIN_U8
                && b >= SPECULAR_HIGHLIGHT_MIN_U8,
            "{zone} highlight pixel [{r}, {g}, {b}] must remain bright (>={SPECULAR_HIGHLIGHT_MIN_U8})"
        );
        assert!(
            r.abs_diff(g) <= MAX_NEUTRAL_HIGHLIGHT_DIFF
                && b.abs_diff(g) <= MAX_NEUTRAL_HIGHLIGHT_DIFF,
            "{zone} highlight pixel [{r}, {g}, {b}] must reconstruct neutral white (|R-G|<={MAX_NEUTRAL_HIGHLIGHT_DIFF}, |B-G|<={MAX_NEUTRAL_HIGHLIGHT_DIFF}), not magenta"
        );
    }

    let [sr, sg, sb] = sample_rgb(&developed, SURROUND_SAMPLE_COORD, SURROUND_SAMPLE_COORD);
    assert!(
        sr.abs_diff(sg) <= MAX_NEUTRAL_HIGHLIGHT_DIFF
            && sb.abs_diff(sg) <= MAX_NEUTRAL_HIGHLIGHT_DIFF,
        "unclipped neutral surround [{sr}, {sg}, {sb}] must also balance neutral"
    );

    // Also verify DNG negative normalization + develop_raw_to_rgb on a DNG container carrying AsShotNeutral.
    let dng = export_dng(bayer_le, HIGHLIGHT_TEST_SIZE, HIGHLIGHT_TEST_SIZE)
        .expect("export synthetic 16-bit highlight DNG");
    let mut raw_img = decode_raw_image(&dng).expect("decode synthetic 16-bit highlight DNG");
    raw_img.wb_coeffs = [DAYLIGHT_WB_R, DAYLIGHT_WB_G, DAYLIGHT_WB_B, DAYLIGHT_WB_G];
    let norm_mosaic = normalized_mosaic(raw_img).expect("normalize mosaic with daylight WB");
    let cloud_r = norm_mosaic.samples
        [(CLOUD_SAMPLE_COORD * HIGHLIGHT_TEST_SIZE + CLOUD_SAMPLE_COORD) as usize];
    let cloud_g = norm_mosaic.samples
        [(CLOUD_SAMPLE_COORD * HIGHLIGHT_TEST_SIZE + CLOUD_SAMPLE_COORD + 1) as usize];
    assert!(
        cloud_r.abs_diff(cloud_g) <= BYTE_TO_U16_SCALE,
        "normalized_mosaic clipped cloud quad must stay neutral (R={cloud_r}, G={cloud_g})"
    );
    let dng_rgb = develop_raw_to_rgb(
        &dng,
        HIGHLIGHT_TEST_SIZE,
        HIGHLIGHT_TEST_SIZE,
        BayerCfa::Rggb,
        daylight_wb,
        &recipe,
    )
    .expect("develop_raw_to_rgb on DNG container");
    let [dr, dg, db] = sample_rgb(&dng_rgb, CORE_SAMPLE_COORD, CORE_SAMPLE_COORD);
    assert!(
        dr.abs_diff(dg) <= MAX_NEUTRAL_HIGHLIGHT_DIFF
            && db.abs_diff(dg) <= MAX_NEUTRAL_HIGHLIGHT_DIFF,
        "DNG highlight pixel [{dr}, {dg}, {db}] must stay neutral white"
    );
}
