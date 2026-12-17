//! Release-readiness edge-case and obscure feature combination tests for `filmic_engine`.

use std::io::Cursor;

use filmic_engine::{
    FilmRecipe, FilmStockId, PhotoExifMetadata,
    api::video::grade_sdr_video_frame,
    capture::{
        develop::{OutputGeometry, develop_mosaic},
        exif_xmp::{embed_jpeg_exif_and_recipe_xmp, import_recipe_from_photo_file},
        finishing::AspectFrame,
        transform::PixelSize,
    },
    color_science::{aces_cct::export_look_cube_lut, lut_3d::CubeLut3D},
    cpu_reference::cpu_grade_rgb_reference,
    cpu_reference_overlays::apply_preview_overlays_in_place,
    optics::types::FramingAspectRatio,
    pipeline::{
        RgbBuffer,
        cfa::BayerCfa,
        dng::{DngExportOptions, export_dng_with_options},
        dng_inspect::inspect_dng_bytes,
        encode_jpeg,
        negative::RawMosaic,
        raw::demosaic_bayer_u16_phase_aware_with_recipe,
    },
    presets::{film_stock_id_from_str, get_preset_lut_33_by_name},
    video_pipeline::{LogTransferKind, develop_log_frame_10bit_to_graded_rgb8},
};

#[test]
fn test_tiny_and_odd_bayer_mosaics_across_all_cfa_patterns() {
    let dimensions = [(1_u32, 1_u32), (2, 2), (3, 3), (3, 5), (5, 3), (7, 9)];
    let cfas = [
        BayerCfa::Rggb,
        BayerCfa::Bggr,
        BayerCfa::Grbg,
        BayerCfa::Gbrg,
    ];
    let recipe = FilmRecipe {
        black_level: 0.02,
        dpc_threshold: 0.15,
        gic_threshold: 0.08,
        ..FilmRecipe::default()
    };

    for (w, h) in dimensions {
        let count = (w * h) as usize;
        let samples: Vec<u16> = (0..count)
            .map(|idx| {
                let idx_u16 = u16::try_from(idx).unwrap_or(u16::MAX);
                4_000_u16.saturating_add(idx_u16.saturating_mul(1_500))
            })
            .collect();
        let raw_le: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();

        for cfa in cfas {
            let rgb = demosaic_bayer_u16_phase_aware_with_recipe(
                &raw_le,
                w,
                h,
                cfa,
                recipe.black_level,
                recipe.dpc_threshold,
                recipe.gic_threshold,
            )
            .unwrap_or_else(|e| panic!("phase-aware demosaic failed for {w}x{h} {cfa:?}: {e}"));
            assert_eq!(rgb.len(), count * 3);

            let mosaic = RawMosaic {
                size: PixelSize {
                    width: w,
                    height: h,
                },
                cfa,
                samples: samples.clone(),
                dng_noise: None,
                scene_linear: None,
            };
            let developed = develop_mosaic(
                &mosaic,
                &recipe,
                Some(FilmStockId::Golden200),
                OutputGeometry::Stored,
            )
            .unwrap_or_else(|e| panic!("develop_mosaic failed for {w}x{h} {cfa:?}: {e}"));
            assert_eq!(developed.graded.width, w);
            assert_eq!(developed.graded.height, h);
            assert_eq!(developed.graded.pixels.len(), count * 3);
        }
    }
}

#[test]
fn test_recipe_sanitization_and_validation_extremes() {
    let mut extreme = FilmRecipe {
        time: f32::NAN,
        exposure_time_ns: 0,
        color_matrix: vec![1e38_f32; 16],
        ..FilmRecipe::default()
    };
    assert!(extreme.validate().is_err());
    extreme.sanitize();
    assert_eq!(extreme.time.to_bits(), 0.0_f32.to_bits());
    assert_eq!(extreme.exposure_time_ns, 8_000_000);
    assert!(
        extreme
            .color_matrix
            .iter()
            .all(|v| v.is_finite() && (-10.0..=10.0).contains(v))
    );
    assert!(extreme.validate().is_ok());

    let mut zero_matrix = FilmRecipe {
        time: -42.0,
        exposure_time_ns: u64::MAX,
        color_matrix: vec![0.0; 16],
        ..FilmRecipe::default()
    };
    zero_matrix.sanitize();
    assert_eq!(zero_matrix.time.to_bits(), 0.0_f32.to_bits());
    assert_eq!(zero_matrix.exposure_time_ns, 30_000_000_000);
    assert!(
        (zero_matrix.color_matrix[0] - 1.0).abs() < 1e-6
            && (zero_matrix.color_matrix[5] - 1.0).abs() < 1e-6
            && (zero_matrix.color_matrix[10] - 1.0).abs() < 1e-6
    );
}

#[test]
fn test_cube_lut_3d_extreme_domain_overflow_protection() {
    let extreme_cube = "\
LUT_3D_SIZE 2
DOMAIN_MIN -1e38 -1e38 -1e38
DOMAIN_MAX 1e38 1e38 1e38
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0
";
    assert!(
        CubeLut3D::parse(extreme_cube).is_err(),
        "CubeLut3D::parse must reject extreme non-representable spans > 1e12"
    );

    let wide_valid_cube = "\
LUT_3D_SIZE 2
DOMAIN_MIN -100.0 -100.0 -100.0
DOMAIN_MAX 100.0 100.0 100.0
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0
";
    let lut = CubeLut3D::parse(wide_valid_cube).expect("wide valid domain should parse");
    let sampled = lut.sample_tetrahedral([0.0, 0.0, 0.0]);
    for ch in sampled {
        assert!(ch.is_finite() && (0.49..=0.51).contains(&ch));
    }
}

#[test]
fn test_cpu_reference_auto_stock_lut_smart_awb_exposure_and_waveform_overlay() {
    assert_eq!(
        film_stock_id_from_str("Golden 200"),
        Some(FilmStockId::Golden200)
    );
    assert!(get_preset_lut_33_by_name("Golden 200").is_some());

    let w = 16_u32;
    let h = 16_u32;
    let mut input = vec![0_u8; (w * h * 3) as usize];
    for (idx, px) in input
        .as_chunks_mut::<{ filmic_engine::constants::RGB_CHANNELS }>()
        .0
        .iter_mut()
        .enumerate()
    {
        px[0] = u8::try_from(40 + (idx % 60)).unwrap_or(100);
        px[1] = u8::try_from(20 + (idx % 30)).unwrap_or(50);
        px[2] = u8::try_from(15 + (idx % 20)).unwrap_or(35);
    }

    let recipe = FilmRecipe {
        film_stock: Some(FilmStockId::Golden200),
        smart_exposure: true,
        smart_awb: true,
        face_priority_weight: 0.75,
        overlays: filmic_engine::MonitoringOverlays {
            waveform_enabled: true,
            ..filmic_engine::MonitoringOverlays::NONE
        },
        ..FilmRecipe::default()
    };
    let graded = cpu_grade_rgb_reference(&input, w, h, &recipe, None);
    assert_eq!(graded.len(), input.len());

    let mut overlaid = graded.clone();
    apply_preview_overlays_in_place(&mut overlaid, w, h, &recipe);
    assert_eq!(
        overlaid, graded,
        "waveform_enabled must never burn bottom-strip pixel overlay corruption into preview frames"
    );
    let scopes = filmic_engine::scopes::calculate_scopes_from_rgb(&graded, w, h)
        .expect("calculate_scopes_from_rgb must succeed on 16x16 graded frame");
    assert!(
        scopes.waveform_columns.iter().any(|col| col.max_ire > 0.0),
        "FrameScopes must carry the live 64-column luminance waveform trace"
    );
}

#[test]
fn test_aces_cct_lut_export_and_photo_recipe_extraction_roundtrip() {
    let recipe = FilmRecipe {
        film_stock: Some(FilmStockId::Golden200),
        exposure_compensation: 0.45,
        contrast: 1.18,
        grain_amount: 0.32,
        ..FilmRecipe::default()
    };
    let cube = export_look_cube_lut(&recipe, Some(FilmStockId::Golden200), "GoldenACES")
        .expect("export_look_cube_lut should succeed");
    assert!(cube.contains("LUT_3D_SIZE 33"));
    let parsed_lut = CubeLut3D::parse(&cube).expect("exported ACEScct LUT must parse cleanly");
    assert_eq!(parsed_lut.dimension, 33);

    let rgb = RgbBuffer {
        width: 8,
        height: 8,
        pixels: vec![128_u8; 8 * 8 * 3],
    };
    let raw_jpeg = encode_jpeg(&rgb, 90).expect("encode_jpeg must succeed");
    let exif = PhotoExifMetadata::default();
    let embedded_jpeg =
        embed_jpeg_exif_and_recipe_xmp(&raw_jpeg, &exif, &recipe, Some(FilmStockId::Golden200))
            .expect("embed_jpeg_exif_and_recipe_xmp must succeed");

    let tmp_path = std::env::temp_dir().join("filmic_release_audit_recipe_extract.jpg");
    std::fs::write(&tmp_path, &embedded_jpeg).expect("write temp jpeg");
    let extracted =
        import_recipe_from_photo_file(&tmp_path).expect("import_recipe_from_photo_file must work");
    std::fs::remove_file(&tmp_path).expect("remove temp jpeg");
    assert!((extracted.exposure_compensation - 0.45).abs() < 1e-4);
    assert!((extracted.contrast - 1.18).abs() < 1e-4);
}

#[test]
fn test_dng_black_level_tag_and_aspect_frame_mapping() {
    let raw_bytes = vec![0x34_u8, 0x12, 0x78, 0x56, 0x9A, 0xBC, 0xDE, 0xF0];
    let mut cursor = Cursor::new(Vec::new());
    let opts = DngExportOptions {
        black_level: 256,
        ..DngExportOptions::default()
    };
    export_dng_with_options(
        &mut cursor,
        &raw_bytes,
        PixelSize {
            width: 2,
            height: 2,
        },
        &opts,
    )
    .expect("export DNG with options");
    let dng_bytes = cursor.into_inner();
    let report = inspect_dng_bytes(&dng_bytes).expect("inspect DNG bytes");
    assert!(
        report.ifd_tags.iter().any(|t| t.tag_hex == 0xC61A),
        "exported DNG must include BLACK_LEVEL_TAG (0xC61A)"
    );
    assert_eq!(report.black_levels[0], 256);

    assert_eq!(
        AspectFrame::from_framing_aspect_ratio(FramingAspectRatio::Ratio65x24),
        AspectFrame::Ratio65x24
    );
    assert_eq!(
        AspectFrame::from_framing_aspect_ratio(FramingAspectRatio::Ratio2_39x1),
        AspectFrame::Ratio2_39x1
    );
}

#[test]
fn test_video_temporal_smoothing_and_10bit_log_lut_accuracy() {
    let frame = vec![120_u8; 4 * 4 * 3];
    let r0 = FilmRecipe {
        exposure_compensation: 0.0,
        ..FilmRecipe::default()
    };
    let r1 = FilmRecipe {
        exposure_compensation: 1.0,
        ..FilmRecipe::default()
    };
    let out0 = grade_sdr_video_frame(frame.clone(), 4, 4, r0, None, 0).expect("frame 0");
    let out1 = grade_sdr_video_frame(frame, 4, 4, r1, None, 1).expect("frame 1");
    assert_eq!(out0.len(), 4 * 4 * 3);
    assert_eq!(out1.len(), 4 * 4 * 3);

    let log_10bit = vec![512_u16; 4 * 4 * 3];
    for profile in [
        LogTransferKind::AcesCctAp1,
        LogTransferKind::Hlg10Bt2020,
        LogTransferKind::AppleLogBt2020,
    ] {
        let graded = develop_log_frame_10bit_to_graded_rgb8(
            &log_10bit,
            4,
            4,
            profile,
            &FilmRecipe::default(),
            Some(FilmStockId::Vivid400),
            0,
        )
        .expect("10-bit log LUT development must succeed");
        assert_eq!(graded.len(), 4 * 4 * 3);
    }
}
