//! End-to-end integration tests for hardware-SIMD JPEG XL (`.jxl`), restrained shoulder-only
//! Filmic highlight headroom (ISO 21496-1 `jhgm` & Ultra HDR JPEG), axial `LoCA` defringe, Nyquist
//! moiré suppression, optical glass diffusion, atmospheric dehaze, inscribed distortion auto-crop,
//! `LensCorrectionMode`, DNG 1.7.1.0 opcodes, Camera2 calibration tags, and Film Sim sharing.

use filmic_engine::{
    api::{
        capture::{
            PhotoMetadataRestampRequest, extract_photo_user_caption,
            extract_recipe_from_photo_bytes, photo_delivery_file_extension,
            photo_delivery_mime_type, re_stamp_encoded_photo_metadata,
            read_capture_timestamp_from_photo_bytes,
        },
        decode_recipe_deep_link, develop_dng_bytes_with_format,
        develop_encoded_image_bytes_with_format, encode_recipe_deep_link,
        encode_recipe_web_share_url,
        framing_and_limits::{PhotoFrameSpec, PhotoFrameStyle, render_framed_photo},
        get_film_stock_presets,
    },
    capture::{
        exif_xmp::{CaptureTimestamp, PhotoExifMetadata, extract_source_photo_exif},
        gps::GpsCoordinates,
        transform::{PixelSize, TiffOrientation},
    },
    color_science::{
        MAX_FILMIC_HDR_HEADROOM_STOPS, OutputColorSpace, apply_axial_defringe_12tap,
        apply_moire_suppression_3x3, build_filmic_display_gain_map,
        filmic_hdr::FILMIC_SHOULDER_ONSET_LINEAR, jpeg_has_iso21496_gain_map,
        photo_encoder::PhotoDeliveryFormat,
    },
    cpu_reference::cpu_grade_rgb_reference,
    gpu_compute_kernels::{FILM_SIM_UNIFORMS_BYTES, FilmSimUniforms},
    gpu_compute_pipeline::FilmicComputePipeline,
    optics::{apply_brown_conrady_uv_auto_crop, compute_brown_conrady_inscribed_scale},
    pipeline::{
        cfa::BayerCfa,
        dng::{
            DngCompressionMode, SensorBlackLevels, SensorDngMetadata, SensorDngOpticalCalibration,
            SensorRawFormat,
            sensor_dng::{
                PostRawExposureMetadata, SensorPlaneInput, write_sensor_raw_dng_with_calibration,
            },
        },
        dng_opcode::{
            apply_stage1_defect_and_table_opcodes_u16, build_camera2_warp_rectilinear_opcode_list3,
            build_hot_pixel_opcode_list1, extract_dng_tiff_metadata,
            extract_optional_dng_noise_model, parse_dng_opcode_slice,
        },
        grading::shared_compute_device,
        jxl::{
            JxlMetadata, decode_jxl_raw_rgb8, decode_jxl_to_linear_rec2020_stored,
            encode_rgb8_jxl_slice, encode_rgb16_jxl_slice, has_jxl_gain_map_box, is_jxl,
            is_jxl_container,
        },
    },
    presets::{FilmStockId, preset_for_stock},
    recipe::{FilmRecipe, LensCorrectionMode, sanitize_recipe},
    scopes::encode_rgb_to_bmp,
};

const TEST_W: u32 = 48;
const TEST_H: u32 = 36;
const LOSSLESS_QUALITY: u8 = 100;
const ARCHIVAL_QUALITY: u8 = 95;
const SHARE_ORIGIN: &str = "https://filmic.example/studio";
const TEST_CAPTION: &str = "Zurich Twilight Roll 04";

fn make_gradient_rgb8(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            let r = u8::try_from((x * 255) / width.saturating_sub(1).max(1)).unwrap_or(0);
            let g = u8::try_from((y * 255) / height.saturating_sub(1).max(1)).unwrap_or(0);
            let b = u8::try_from(((x + y) * 127) / (width + height).max(1)).unwrap_or(0);
            out.extend_from_slice(&[r, g, b]);
        }
    }
    out
}

#[test]
fn test_jxl_lossless_16bit_wide_gamut_and_metadata_restamp() {
    assert_eq!(
        photo_delivery_file_extension(PhotoDeliveryFormat::Jxl),
        "jxl"
    );
    assert_eq!(
        photo_delivery_mime_type(PhotoDeliveryFormat::Jxl),
        "image/jxl"
    );

    let rgb = make_gradient_rgb8(TEST_W, TEST_H);

    // 1. Lossless Modular (q = 100) is bit-for-bit exact across every single pixel.
    let jxl_lossless = encode_rgb8_jxl_slice(
        &rgb,
        TEST_W,
        TEST_H,
        LOSSLESS_QUALITY,
        JxlMetadata::default(),
    )
    .expect("lossless JXL encode");
    assert!(is_jxl(&jxl_lossless));
    let (decoded_lossless, _icc) = decode_jxl_raw_rgb8(&jxl_lossless).expect("lossless JXL decode");
    assert_eq!(
        (decoded_lossless.width, decoded_lossless.height),
        (TEST_W, TEST_H)
    );
    assert_eq!(decoded_lossless.pixels, rgb);

    // 2. 16-bit Display-P3 JXL preserves wide-gamut saturation above sRGB into SceneLinearRec2020.
    let saturated_p3_red_16: Vec<u16> = [u16::MAX, 0_u16, 0_u16].repeat(16 * 16);
    let jxl_p3_16 = encode_rgb16_jxl_slice(
        &saturated_p3_red_16,
        16,
        16,
        LOSSLESS_QUALITY,
        OutputColorSpace::DisplayP3,
        JxlMetadata::default(),
    )
    .expect("16-bit P3 JXL encode");
    let (rec2020_px, rec2020_sz, _) =
        decode_jxl_to_linear_rec2020_stored(&jxl_p3_16).expect("decode P3 JXL to Rec.2020");
    assert_eq!((rec2020_sz.width, rec2020_sz.height), (16, 16));
    assert!(rec2020_px[0][0] > 0.72 && rec2020_px[0][1] > 0.02);

    // 3. Pipeline JXL delivery + lossless EXIF/XMP/caption/GPS re-stamp + re-import + framed JXL.
    let mut recipe = preset_for_stock(FilmStockId::Golden200).recipe;
    recipe.defringe_amount = 0.45;
    let dev = develop_encoded_image_bytes_with_format(
        encode_rgb_to_bmp(&rgb, TEST_W, TEST_H),
        recipe.clone(),
        Some(FilmStockId::Golden200),
        PhotoDeliveryFormat::Jxl,
        ARCHIVAL_QUALITY,
    )
    .expect("develop RGB to JXL");
    assert!(is_jxl_container(&dev.jpeg_bytes));
    assert!(!has_jxl_gain_map_box(&dev.jpeg_bytes));
    verify_jxl_restamp_reimport_and_framing(dev.jpeg_bytes, recipe);
}

fn verify_jxl_restamp_reimport_and_framing(jxl_bytes: Vec<u8>, recipe: FilmRecipe) {
    let ts = CaptureTimestamp {
        unix_epoch_ms: 1_763_752_000_000,
        utc_offset_minutes: 60,
    };
    let restamped = re_stamp_encoded_photo_metadata(
        jxl_bytes,
        PhotoMetadataRestampRequest {
            make: "Filmic".to_string(),
            model: "Rangefinder".to_string(),
            lens_model: "35mm f/2".to_string(),
            shutter_speed_s: 1.0 / 250.0,
            iso: 200,
            focal_length_mm: 35.0,
            focal_length_35mm_equiv: 35,
            aperture_f_number: Some(2.0),
            capture_timestamp: Some(ts),
            gps: Some(GpsCoordinates {
                latitude_deg: 47.3769,
                longitude_deg: 8.5417,
                altitude_m: Some(408.0),
                timestamp_utc_unix_s: Some(1_763_752_000),
            }),
            user_caption: Some(TEST_CAPTION.to_string()),
            recipe: recipe.clone(),
            stock_id: Some(FilmStockId::Golden200),
        },
    )
    .expect("lossless JXL metadata re-stamp");
    assert_eq!(
        extract_photo_user_caption(restamped.clone()).as_deref(),
        Some(TEST_CAPTION)
    );
    assert_eq!(
        read_capture_timestamp_from_photo_bytes(&restamped),
        Some(ts)
    );
    let parsed_exif: PhotoExifMetadata = extract_source_photo_exif(&restamped, &recipe);
    assert_eq!(parsed_exif.iso_speed, 200);
    assert!(parsed_exif.gps.is_some());

    let reimported = develop_encoded_image_bytes_with_format(
        restamped.clone(),
        recipe.clone(),
        Some(FilmStockId::Golden200),
        PhotoDeliveryFormat::Jxl,
        ARCHIVAL_QUALITY,
    )
    .expect("re-import JXL and develop");
    assert_eq!((reimported.width, reimported.height), (TEST_W, TEST_H));

    let framed = render_framed_photo(
        restamped,
        PhotoFrameSpec {
            style: PhotoFrameStyle::GalleryWhite,
            film_simulation: "Golden 200".to_string(),
            stock_code: "GD-200".to_string(),
            focal_length_mm: 35.0,
            aperture_f_number: 2.0,
            shutter_speed_s: 1.0 / 250.0,
            iso: 200,
            caption_label: TEST_CAPTION.to_string(),
            show_film_simulation: true,
            show_exposure_metadata: true,
            show_caption_label: true,
        },
        recipe,
        Some(FilmStockId::Golden200),
        PhotoDeliveryFormat::Jxl,
        ARCHIVAL_QUALITY,
    )
    .expect("render framed JXL");
    let (framed_rgb, _) = decode_jxl_raw_rgb8(&framed).expect("decode framed JXL");
    assert!(framed_rgb.width > TEST_W && framed_rgb.height > TEST_H);
}

#[test]
fn test_filmic_hdr_headroom_never_over_hdrs_shadows_midtones_or_skin() {
    // 1. Every built-in stock defaults to pure 0.0 EV SDR paper-print density.
    for stock in get_film_stock_presets() {
        assert!(
            stock.recipe.hdr_headroom.abs() <= f32::EPSILON,
            "stock {} must default to 0.0 EV SDR headroom, got {}",
            stock.name,
            stock.recipe.hdr_headroom
        );
    }

    // 2. Sanitization hard-caps headroom to [0.0, 2.0 EV].
    let over = sanitize_recipe(FilmRecipe {
        hdr_headroom: 9.5,
        ..FilmRecipe::default()
    });
    assert!((over.hdr_headroom - MAX_FILMIC_HDR_HEADROOM_STOPS).abs() <= f32::EPSILON);
    let under = sanitize_recipe(FilmRecipe {
        hdr_headroom: -1.5,
        ..FilmRecipe::default()
    });
    assert!(under.hdr_headroom.abs() <= f32::EPSILON);

    // 3. Every sample <= ~68 IRE (0.42 linear: all shadows, midtones, foliage, Monk Skin Tones)
    // gets exact 0 gain (1.000x SDR unity), while speculars smoothly roll up monotonically.
    let mut ramp_rgb = Vec::with_capacity(256 * 4 * 3);
    for _row in 0..4 {
        for v in 0_u8..=255_u8 {
            ramp_rgb.extend_from_slice(&[v, v, v]);
        }
    }
    assert!(
        build_filmic_display_gain_map(&ramp_rgb, 256, 4, OutputColorSpace::Srgb, 0.0).is_none()
    );
    let gm = build_filmic_display_gain_map(&ramp_rgb, 256, 4, OutputColorSpace::Srgb, 0.85)
        .expect("shoulder gain map");
    const { assert!(FILMIC_SHOULDER_ONSET_LINEAR >= 0.40) };
    for (col, &gain_byte) in gm.gray8.iter().enumerate().take(85) {
        assert_eq!(
            gain_byte, 0,
            "midtone/skin column {col} must have exact 0.0 EV HDR gain, got {gain_byte}"
        );
    }
    assert!(
        gm.gray8[127] > 200,
        "peak specular highlight should smoothly open"
    );
    assert!(gm.gray8.windows(2).take(127).all(|w| w[1] >= w[0]));

    // 4. Both JPEG XL (`jhgm`) and JPEG (Ultra HDR ISO 21496-1 `APP2`) embed & decode cleanly.
    let slide_recipe = FilmRecipe {
        hdr_headroom: 0.75,
        ..preset_for_stock(FilmStockId::Vivid400).recipe
    };
    let ramp_bmp = encode_rgb_to_bmp(&ramp_rgb, 256, 4);
    let dev_jxl = develop_encoded_image_bytes_with_format(
        ramp_bmp.clone(),
        slide_recipe.clone(),
        Some(FilmStockId::Vivid400),
        PhotoDeliveryFormat::Jxl,
        ARCHIVAL_QUALITY,
    )
    .expect("slide headroom JXL");
    assert!(has_jxl_gain_map_box(&dev_jxl.jpeg_bytes));
    assert_eq!(
        decode_jxl_raw_rgb8(&dev_jxl.jpeg_bytes)
            .expect("decode")
            .0
            .width,
        256
    );

    let dev_jpg = develop_encoded_image_bytes_with_format(
        ramp_bmp,
        slide_recipe,
        Some(FilmStockId::Vivid400),
        PhotoDeliveryFormat::Jpeg,
        ARCHIVAL_QUALITY,
    )
    .expect("slide headroom Ultra HDR JPEG");
    assert!(jpeg_has_iso21496_gain_map(&dev_jpg.jpeg_bytes));
}

#[test]
fn test_optical_defringe_moire_inscribed_warp_and_gpu_cpu_parity() {
    assert_eq!(size_of::<FilmSimUniforms>(), FILM_SIM_UNIFORMS_BYTES);

    // 1. Axial LoCA defringe kills purple fringes next to specular edges; keeps uniform magenta untouched.
    let purple_fringe = [0.52_f32, 0.16, 0.54];
    let mut edge_ring = [[0.14_f32, 0.14, 0.14]; 12];
    edge_ring[0] = [0.96, 0.96, 0.96];
    edge_ring[8] = [0.98, 0.98, 0.98];
    let defringed = apply_axial_defringe_12tap(purple_fringe, &edge_ring, 1.0);
    let raw_purple = purple_fringe[0].min(purple_fringe[2]) - purple_fringe[1];
    let out_purple = defringed[0].min(defringed[2]) - defringed[1];
    assert!(out_purple < raw_purple * 0.40);

    let uniform_flower = [0.55_f32, 0.22, 0.52];
    let uniform_out = apply_axial_defringe_12tap(uniform_flower, &[uniform_flower; 12], 1.0);
    for (actual, expected) in uniform_out.iter().zip(uniform_flower.iter()) {
        assert!((actual - expected).abs() <= f32::EPSILON);
    }

    // 2. Moiré suppression damps Nyquist chroma oscillation while keeping monotonic edges untouched.
    let moire_center = [0.62_f32, 0.42, 0.30];
    let moire_nb = [[0.30_f32, 0.52, 0.62]; 8];
    let damped = apply_moire_suppression_3x3(moire_center, &moire_nb, 1.0);
    assert!((damped[0] - damped[2]).abs() < (moire_center[0] - moire_center[2]).abs() * 0.35);

    let step_nb = [
        [0.5, 0.4, 0.3],
        [0.5, 0.4, 0.3],
        [0.2, 0.4, 0.6],
        [0.8, 0.4, 0.1],
        [0.2, 0.4, 0.6],
        [0.8, 0.4, 0.1],
        [0.2, 0.4, 0.6],
        [0.8, 0.4, 0.1],
    ];
    let step_center = [0.5_f32, 0.4, 0.3];
    let step_out = apply_moire_suppression_3x3(step_center, &step_nb, 1.0);
    for (actual, expected) in step_out.iter().zip(step_center.iter()) {
        assert!((actual - expected).abs() <= f32::EPSILON);
    }

    // 3. Inscribed Brown-Conrady auto-crop keeps every warped boundary sample inside `[0, 1]^2`.
    for (k1, k2) in [(-0.35_f32, -0.10_f32), (0.35, 0.12)] {
        let scale = compute_brown_conrady_inscribed_scale(4.0 / 3.0, k1, k2);
        assert!(scale > 0.2 && scale <= 1.0);
        for uv in [
            [0.0_f32, 0.0],
            [0.5, 0.0],
            [1.0, 0.0],
            [1.0, 0.5],
            [1.0, 1.0],
        ] {
            let [su, sv] = apply_brown_conrady_uv_auto_crop(uv, 4.0 / 3.0, k1, k2, true);
            assert!(
                (-1.0e-3..=1.001).contains(&su) && (-1.0e-3..=1.001).contains(&sv),
                "out-of-bounds smeared sample ({su}, {sv}) for ({k1}, {k2})"
            );
        }
    }

    // 4. GPU compute vs CPU reference 1:1 parity with defringe + moire + diffusion + dehaze active.
    let rgb = make_gradient_rgb8(TEST_W, TEST_H);
    let mut recipe = FilmRecipe::default().for_rgb_input();
    recipe.defringe_amount = 0.65;
    recipe.moire_suppression = 0.55;
    recipe.diffusion_amount = 0.35;
    recipe.dehaze_amount = 0.30;
    let cpu_pixels = cpu_grade_rgb_reference(&rgb, TEST_W, TEST_H, &recipe, None);
    if let Some((dev, _name)) = shared_compute_device()
        && let Ok(pipe) = FilmicComputePipeline::new(dev)
        && let Ok(gpu_pixels) =
            pipe.grade_rgba_tiled(&rgb, TEST_W, TEST_H, &recipe, None, 128 * 1024 * 1024)
    {
        let total_diff: u32 = cpu_pixels
            .iter()
            .zip(&gpu_pixels)
            .map(|(&a, &b)| u32::from(a.abs_diff(b)))
            .sum();
        let mean_diff = f64::from(total_diff) / f64::from(TEST_W * TEST_H * 3);
        assert!(
            mean_diff <= 1.5,
            "GPU vs CPU optics parity drifted: {mean_diff:.3} LSB"
        );
    }
}

#[test]
fn test_auto_lens_correction_dng17_opcodes_and_camera2_calibration_dng() {
    // 1. LensCorrectionMode::Auto enables RAW lateral CA while Off disables it.
    let mut r = FilmRecipe::default();
    assert_eq!(r.lens_correction, LensCorrectionMode::Auto);
    assert!(r.effective_raw_auto_ca_amount() > 0.0);
    r.lens_correction = LensCorrectionMode::Off;
    assert!(r.effective_raw_auto_ca_amount().abs() <= f32::EPSILON);

    // 2. DNG 1.7 OpcodeList1 FixBadPixelsList repairs Camera2 hot pixel on a 16-bit Bayer mosaic.
    let mut mosaic_u16 = vec![1024_u16; 16 * 16];
    mosaic_u16[6 * 16 + 8] = 4095;
    let op1_bytes = build_hot_pixel_opcode_list1(&[8, 6], 16, 16).expect("OpcodeList1 bytes");
    let parsed_op1 = parse_dng_opcode_slice(&op1_bytes);
    assert_eq!(parsed_op1.bad_pixels_list.len(), 1);
    apply_stage1_defect_and_table_opcodes_u16(
        &mut mosaic_u16,
        16,
        16,
        &parsed_op1.bad_pixels_constant,
        &parsed_op1.bad_pixels_list,
        &parsed_op1.map_tables,
    );
    assert_eq!(mosaic_u16[6 * 16 + 8], 1024);

    // 3. Camera2 LENS_DISTORTION + LENS_INTRINSIC_CALIBRATION -> OpcodeList3 WarpRectilinear.
    let op3_bytes = build_camera2_warp_rectilinear_opcode_list3(
        &[-0.06_f32, 0.015, 0.0, 0.0, 0.0],
        &[1200.0_f32, 1200.0, 16.0, 12.0, 0.0],
        32,
        24,
    )
    .expect("OpcodeList3 WarpRectilinear");
    assert_eq!(parse_dng_opcode_slice(&op3_bytes).warp_rectilinear.len(), 1);

    // 4. Sensor DNG embeds NoiseProfile (0xC761), OpcodeList1 (0xC740), and OpcodeList3 (0xC74E).
    let raw16_bytes: Vec<u8> = (0_u32..(32 * 24))
        .flat_map(|i| u16::try_from(256 + (i % 512)).unwrap_or(256).to_le_bytes())
        .collect();
    let plane = SensorPlaneInput {
        plane_bytes: &raw16_bytes,
        size: PixelSize {
            width: 32,
            height: 24,
        },
        row_stride: 32 * 2,
        format: SensorRawFormat::Raw16,
    };
    let meta = SensorDngMetadata {
        make: "Filmic",
        model: "CalibratedSensor",
        unique_camera_model: "Filmic CalibratedSensor",
        cfa: BayerCfa::Rggb,
        orientation: TiffOrientation::TopLeft,
        black_levels: SensorBlackLevels::CfaQuad([64.0; 4]),
        camera_white_level: Some(4095),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    let noise_pairs = [2.4e-4_f64, 1.8e-6_f64];
    let op1_for_dng = build_hot_pixel_opcode_list1(&[10, 8], 32, 24).expect("op1");
    let mut dng_buf = Vec::new();
    write_sensor_raw_dng_with_calibration(
        &mut dng_buf,
        plane,
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration {
            noise_profile: Some(&noise_pairs),
            opcode_list_1: Some(&op1_for_dng),
            opcode_list_3: Some(&op3_bytes),
        },
    )
    .expect("write calibrated sensor DNG");

    let noise = extract_optional_dng_noise_model(&dng_buf).expect("parsed NoiseProfile 0xC761");
    assert!((noise.noise_a - 2.4e-4).abs() < 1.0e-6);
    let tiff_meta = extract_dng_tiff_metadata(&dng_buf);
    assert!(tiff_meta.opcodes.has_stage1_defect_or_table_opcodes());
    assert_eq!(tiff_meta.opcodes.warp_rectilinear_3.len(), 1);

    let developed_jxl = develop_dng_bytes_with_format(
        dng_buf,
        FilmRecipe::default(),
        Some(FilmStockId::Standard),
        PhotoDeliveryFormat::Jxl,
        ARCHIVAL_QUALITY,
    )
    .expect("develop calibrated DNG to JXL");
    assert!(is_jxl(&developed_jxl.jpeg_bytes));
}

#[test]
fn test_film_sim_extraction_and_sparse_share_links_preserve_all_new_optics_and_hdr() {
    let mut custom = preset_for_stock(FilmStockId::Vivid400).recipe;
    custom.defringe_amount = 0.62;
    custom.moire_suppression = 0.44;
    custom.diffusion_amount = 0.28;
    custom.dehaze_amount = -0.18;
    custom.hdr_headroom = 0.65;
    custom.lens_correction = LensCorrectionMode::Off;
    custom.shadow_lift = 0.42;

    // Layer-1 per-shot optics/sensor fields strip to neutral defaults; Layer-2/3 look fields stay.
    let sim = custom.extract_film_sim();
    assert!(sim.defringe_amount.abs() <= f32::EPSILON);
    assert!(sim.moire_suppression.abs() <= f32::EPSILON);
    assert_eq!(
        sim.diffusion_amount.to_bits(),
        custom.diffusion_amount.to_bits()
    );
    assert_eq!(sim.dehaze_amount.to_bits(), custom.dehaze_amount.to_bits());
    assert_eq!(sim.hdr_headroom.to_bits(), custom.hdr_headroom.to_bits());
    assert_eq!(sim.lens_correction, LensCorrectionMode::Auto);
    assert!(sim.shadow_lift.abs() <= f32::EPSILON);

    let target_raw = FilmRecipe {
        shadow_lift: 0.31,
        defringe_amount: 0.55,
        lens_correction: LensCorrectionMode::Off,
        ..FilmRecipe::default()
    };
    let applied = sim.apply_film_sim_preserving_raw_develop(&target_raw);
    assert_eq!(applied.hdr_headroom.to_bits(), sim.hdr_headroom.to_bits());
    assert_eq!(
        applied.defringe_amount.to_bits(),
        target_raw.defringe_amount.to_bits()
    );
    assert_eq!(applied.lens_correction, LensCorrectionMode::Off);
    assert_eq!(
        applied.diffusion_amount.to_bits(),
        sim.diffusion_amount.to_bits()
    );
    assert_eq!(applied.dehaze_amount.to_bits(), sim.dehaze_amount.to_bits());
    assert_eq!(applied.lens_correction, LensCorrectionMode::Off);
    assert_eq!(
        applied.shadow_lift.to_bits(),
        target_raw.shadow_lift.to_bits()
    );

    // Exact 0-ULP round-trip across filmic:// deep links, ?recipe= Web URLs, and JXL XMP packets.
    let deep = encode_recipe_deep_link(sim.clone()).expect("deep link");
    assert_eq!(
        decode_recipe_deep_link(deep).expect("import deep link"),
        sim
    );

    let web_url =
        encode_recipe_web_share_url(SHARE_ORIGIN.to_string(), sim.clone()).expect("web share URL");
    assert_eq!(
        decode_recipe_deep_link(web_url).expect("import web URL"),
        sim
    );

    let jxl_photo = develop_encoded_image_bytes_with_format(
        encode_rgb_to_bmp(&make_gradient_rgb8(24, 24), 24, 24),
        custom.clone(),
        Some(FilmStockId::Vivid400),
        PhotoDeliveryFormat::Jxl,
        ARCHIVAL_QUALITY,
    )
    .expect("JXL with XMP recipe");
    let from_jxl_xmp = extract_recipe_from_photo_bytes(&jxl_photo.jpeg_bytes).expect("JXL XMP");
    assert_eq!(
        from_jxl_xmp.hdr_headroom.to_bits(),
        custom.hdr_headroom.to_bits()
    );
    assert_eq!(
        from_jxl_xmp.defringe_amount.to_bits(),
        custom.defringe_amount.to_bits()
    );
    assert_eq!(
        from_jxl_xmp.moire_suppression.to_bits(),
        custom.moire_suppression.to_bits()
    );
    assert_eq!(
        from_jxl_xmp.diffusion_amount.to_bits(),
        custom.diffusion_amount.to_bits()
    );
    assert_eq!(
        from_jxl_xmp.dehaze_amount.to_bits(),
        custom.dehaze_amount.to_bits()
    );
    assert_eq!(from_jxl_xmp.lens_correction, LensCorrectionMode::Off);
}
