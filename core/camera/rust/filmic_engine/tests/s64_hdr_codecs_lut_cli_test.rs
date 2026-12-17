//! Track S64.1 verification suite: mustache Brown-Conrady auto-crop, `C^1` Zone curve & Yrg cusp,
//! Rec.2020 `LoCA` negative-channel gating, post-exposure + L5/L6 halation, Display P3 EXIF `0xFFFF`,
//! unified XMP namespace + legacy alias, Ultra HDR framed `0.0 EV` border masking + MPF survival
//! across re-stamp/`COM`, 16-bit PNG/TIFF/JXL CLI export, `.jxl`/`.webp` batch, `burst`,
//! `completions`, `--json`, and race-free scoped CLI custom LUTs.

use std::fs;

use clap::Parser;
use filmic_engine::{
    api::framing_and_limits::render_framed_photo,
    capture::{
        develop::{OutputGeometry, develop_imported_photo_bytes, encode_finished_photo},
        exif_xmp::{
            EXIF_COLOR_SPACE_SRGB, EXIF_COLOR_SPACE_UNCALIBRATED, FILMIC_XMP_LEGACY_NAMESPACE,
            FILMIC_XMP_NAMESPACE, PhotoEmbedMetadata, PhotoExifMetadata, build_recipe_xmp_packet,
            extract_recipe_from_photo_xmp, re_stamp_encoded_photo_bytes,
        },
        image_ops::decode_encoded_image_to_wide_gamut_rec2020_stored,
        photo_frame::{PhotoFrameSpec, PhotoFrameStyle},
    },
    cli::{Cli, Commands, run_from_args},
    color_science::{
        MultiscalePyramidConfig, OutputColorSpace, apply_multiscale_pyramid_cpu,
        filmic_hdr::{extract_jpeg_gain_map, jpeg_has_iso21496_gain_map},
        gamut_map_yrg::{
            YRG_CUSP_KNEE_START, gamut_map_linear_rec2020_yrg, yrg_soft_knee_ray_scale,
        },
        photo_encoder::PhotoDeliveryFormat,
        zone_system::apply_hd_zone_curve_scalar,
    },
    pipeline::{
        RgbBuffer,
        batch::{BatchConfig, BatchOutputFormat, discover_input_files, execute_batch_with_options},
        cfa::BayerCfa,
        dng::{DngExportOptions, export_dng_with_options},
    },
    presets::{FilmStockId, get_active_custom_lut},
    recipe::FilmRecipe,
};
use tempfile::TempDir;

fn read_exif_color_space_from_jpeg(jpeg: &[u8]) -> Option<u16> {
    let mut cursor = std::io::Cursor::new(jpeg);
    let exif = exif::Reader::new().read_from_container(&mut cursor).ok()?;
    let field = exif.get_field(exif::Tag::ColorSpace, exif::In::PRIMARY)?;
    field.value.get_uint(0).and_then(|v| u16::try_from(v).ok())
}

#[test]
fn mustache_brown_conrady_interior_extremum_keeps_all_boundary_uvs_in_unit_square() {
    let aspect = 1.5_f32;
    let k1 = 1.15_f32;
    let k2 = -1.10_f32;
    let scale = lens_optics::compute_brown_conrady_inscribed_scale(aspect, k1, k2);
    assert!(
        scale < 0.99,
        "mustache lens interior extremum must shrink inscribed scale below 1.0, got {scale}"
    );
    for step in 0..=100_u16 {
        let t = f32::from(step) / 100.0;
        for uv in [[0.0, t], [1.0, t], [t, 0.0], [t, 1.0]] {
            let warped = lens_optics::apply_brown_conrady_uv_inscribed(uv, aspect, k1, k2, true);
            assert!(
                (0.0..=1.0).contains(&warped[0]) && (0.0..=1.0).contains(&warped[1]),
                "boundary uv {uv:?} escaped [0,1]^2 -> {warped:?}"
            );
        }
    }
}

#[test]
fn c1_zone_curve_and_soft_knee_yrg_cusp_and_rec2020_loca_gating() {
    let m = 0.50_f32;
    let eps = 1.0e-4_f32;
    for (toe, shoulder, gamma) in [(0.5, 0.5, 1.0), (0.8, -0.4, 1.3), (-0.6, 0.7, 0.85)] {
        let ym = apply_hd_zone_curve_scalar(m, gamma, toe, shoulder, m);
        let y_left = apply_hd_zone_curve_scalar(m - eps, gamma, toe, shoulder, m);
        let y_right = apply_hd_zone_curve_scalar(m + eps, gamma, toe, shoulder, m);
        let s_left = (ym - y_left) / eps;
        let s_right = (y_right - ym) / eps;
        assert!(
            (s_left - s_right).abs() <= 0.04,
            "H&D Zone curve must be C^1 at midpoint m={m} (toe={toe}, sh={shoulder}, g={gamma}): left={s_left:.4}, right={s_right:.4}"
        );
        let mut prev = -1.0_f32;
        for i in 0..=256_u16 {
            let x = f32::from(i) / 256.0;
            let y = apply_hd_zone_curve_scalar(x, gamma, toe, shoulder, m);
            assert!(y >= prev - 1.0e-6, "non-monotonic at x={x}: {y} < {prev}");
            prev = y;
        }
    }

    // Soft-knee Yrg cusp: untouched below knee, strictly monotonic & C^1 across knee, never > boundary.
    assert!((yrg_soft_knee_ray_scale(1.0 / (YRG_CUSP_KNEE_START - 0.05)) - 1.0).abs() <= 1.0e-7);
    let r_a = 1.05_f32;
    let r_b = 1.60_f32;
    let mapped_a = r_a * yrg_soft_knee_ray_scale(1.0 / r_a);
    let mapped_b = r_b * yrg_soft_knee_ray_scale(1.0 / r_b);
    assert!(mapped_a < mapped_b && mapped_b < 1.0);
    let o_a = gamut_map_linear_rec2020_yrg([0.05, 0.80, 0.12], OutputColorSpace::Srgb);
    let o_b = gamut_map_linear_rec2020_yrg([0.02, 0.92, 0.08], OutputColorSpace::Srgb);
    assert!(o_a.iter().all(|&c| (0.0..=1.0).contains(&c)));
    assert!(o_b.iter().all(|&c| (0.0..=1.0).contains(&c)));

    // Rec.2020 negative-channel wide-gamut color must not trigger false axial LoCA defringing.
    let neg_rec2020 = [0.75_f32, -0.08, 0.72];
    let bright_ring = [[0.95_f32, 0.95, 0.95]; 12];
    let out = lens_optics::apply_axial_defringe_12tap_simd(neg_rec2020, &bright_ring, 1.0);
    assert_eq!(out.map(f32::to_bits), neg_rec2020.map(f32::to_bits));
}

#[test]
fn halation_post_exposure_threshold_and_high_mp_l5_l6_octaves() {
    let mut rec_plus = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        halation_amount: 0.9,
        exposure_compensation: 2.0,
        ..FilmRecipe::default()
    };
    let cfg_plus = MultiscalePyramidConfig::from_recipe(&rec_plus, (64, 64), None, None, true);
    rec_plus.exposure_compensation = -2.0;
    let cfg_minus = MultiscalePyramidConfig::from_recipe(&rec_plus, (64, 64), None, None, true);

    // Pre-exposure 0.35 sits below 0.55 at 0 EV, rises to 1.40 at +2 EV, and drops to 0.0875 at -2 EV.
    let mut plane = vec![[0.05_f32, 0.05, 0.05]; 64 * 64];
    for y in 28..36 {
        for x in 28..36 {
            plane[y * 64 + x] = [0.35, 0.35, 0.35];
        }
    }
    let out_plus = apply_multiscale_pyramid_cpu(&plane, 64, 64, &cfg_plus);
    let out_minus = apply_multiscale_pyramid_cpu(&plane, 64, 64, &cfg_minus);
    let neighbor_idx = 26 * 64 + 32;
    assert!(
        out_plus[neighbor_idx][0] > out_minus[neighbor_idx][0] + 0.01,
        "+2 EV post-exposure halation must bloom around 0.35 pre-exposure source: plus={:?}, minus={:?}",
        out_plus[neighbor_idx],
        out_minus[neighbor_idx]
    );

    // 24 MP+ (6000x4000) unlocks 7 octaves (L0..L6) and routes halation mass into L5/L6.
    let cfg_24mp = MultiscalePyramidConfig::from_recipe(&rec_plus, (6000, 4000), None, None, true);
    let octs = cfg_24mp.active_octave_count(6000, 4000);
    assert_eq!(octs, 7, "24 MP capture must unlock L0..L6 (7 octaves)");
    let step_l5 = cfg_24mp.scaled_expand_step_weights(octs, 5);
    assert!(
        step_l5.hal_bounce_w > 0.0 || step_l5.top_hal_seed_w > 0.0,
        "24 MP halation must populate L5/L6 octaves: {step_l5:?}"
    );
}

fn sample_hdr_test_rgb() -> RgbBuffer {
    let mut pixels = vec![120_u8; 48 * 32 * 3];
    for y in 10..22 {
        for x in 14..34 {
            let off = (y * 48 + x) * 3;
            pixels[off..off + 3].copy_from_slice(&[255, 250, 240]);
        }
    }
    RgbBuffer {
        width: 48,
        height: 32,
        pixels,
    }
}

#[test]
fn exif_p3_color_space_and_unified_xmp_namespace_with_legacy_alias() {
    let p3_recipe = FilmRecipe {
        color_space: OutputColorSpace::DisplayP3,
        hdr_headroom: 1.5,
        ..FilmRecipe::default()
    };
    let srgb_recipe = FilmRecipe::default();
    let exif = PhotoExifMetadata::default();
    let img = sample_hdr_test_rgb();

    let p3_jpeg = encode_finished_photo(
        &img,
        PhotoDeliveryFormat::Jpeg,
        92,
        &PhotoEmbedMetadata {
            exif: &exif,
            capture_time: None,
            recipe: &p3_recipe,
            stock_id: Some(FilmStockId::Chrome64),
            user_caption: None,
        },
    )
    .expect("encode P3 Ultra HDR JPEG");
    let srgb_jpeg = encode_finished_photo(
        &img,
        PhotoDeliveryFormat::Jpeg,
        92,
        &PhotoEmbedMetadata {
            exif: &exif,
            capture_time: None,
            recipe: &srgb_recipe,
            stock_id: Some(FilmStockId::Standard),
            user_caption: None,
        },
    )
    .expect("encode sRGB JPEG");

    assert_eq!(
        read_exif_color_space_from_jpeg(&p3_jpeg),
        Some(EXIF_COLOR_SPACE_UNCALIBRATED)
    );
    assert_eq!(
        read_exif_color_space_from_jpeg(&srgb_jpeg),
        Some(EXIF_COLOR_SPACE_SRGB)
    );

    let xmp_new = build_recipe_xmp_packet(&p3_recipe, Some(FilmStockId::Chrome64)).unwrap();
    assert!(xmp_new.contains(FILMIC_XMP_NAMESPACE));
    let xmp_legacy = xmp_new.replace(FILMIC_XMP_NAMESPACE, FILMIC_XMP_LEGACY_NAMESPACE);
    let legacy_jpeg = img_codecs::splice_jpeg_metadata(
        &srgb_jpeg,
        &img_codecs::PhotoMetadataPayloads {
            xmp_packet: Some(xmp_legacy.as_bytes()),
            ..img_codecs::PhotoMetadataPayloads::default()
        },
    )
    .expect("splice legacy XMP into JPEG");
    assert_eq!(
        extract_recipe_from_photo_xmp(&legacy_jpeg)
            .expect("legacy XMP namespace must remain readable")
            .color_space,
        OutputColorSpace::DisplayP3
    );
}

#[test]
fn ultrahdr_restamp_reimport_and_framed_zero_ev_border_mpf_roundtrip() {
    let mut p3_recipe = FilmRecipe {
        color_space: OutputColorSpace::DisplayP3,
        hdr_headroom: 1.5,
        ..FilmRecipe::default()
    };
    let exif = PhotoExifMetadata::default();
    let img = sample_hdr_test_rgb();
    let p3_jpeg = encode_finished_photo(
        &img,
        PhotoDeliveryFormat::Jpeg,
        92,
        &PhotoEmbedMetadata {
            exif: &exif,
            capture_time: None,
            recipe: &p3_recipe,
            stock_id: Some(FilmStockId::Chrome64),
            user_caption: None,
        },
    )
    .expect("encode P3 Ultra HDR JPEG");
    assert!(jpeg_has_iso21496_gain_map(&p3_jpeg));

    p3_recipe.description = "Restamped caption".to_string();
    let restamped = re_stamp_encoded_photo_bytes(
        &p3_jpeg,
        &exif,
        None,
        &p3_recipe,
        Some(FilmStockId::Chrome64),
        Some("Restamped"),
    )
    .expect("restamp Ultra HDR JPEG");
    assert!(jpeg_has_iso21496_gain_map(&restamped));
    assert!(extract_jpeg_gain_map(&restamped).is_some());
    assert_eq!(
        read_exif_color_space_from_jpeg(&restamped),
        Some(EXIF_COLOR_SPACE_UNCALIBRATED)
    );

    let (hdr_lin, _, is_wide_or_hdr) =
        decode_encoded_image_to_wide_gamut_rec2020_stored(&restamped)
            .expect("decode Ultra HDR JPEG");
    assert!(is_wide_or_hdr);
    let max_lin = hdr_lin
        .iter()
        .flat_map(|p| p.iter().copied())
        .fold(0.0_f32, f32::max);
    assert!(
        max_lin > 1.2,
        "Ultra HDR JPEG import must reconstruct > 1.0 specular headroom, got {max_lin}"
    );
    let redev = develop_imported_photo_bytes(&restamped, &p3_recipe, None, OutputGeometry::Stored)
        .expect("redevelop Ultra HDR JPEG");
    assert!(redev.has_scene_gain_map());

    let framed = render_framed_photo(
        p3_jpeg,
        PhotoFrameSpec {
            style: PhotoFrameStyle::GalleryWhite,
            film_simulation: "Chrome 64".to_string(),
            stock_code: "CH-64".to_string(),
            focal_length_mm: 35.0,
            aperture_f_number: 2.0,
            shutter_speed_s: 1.0 / 250.0,
            iso: 100,
            show_caption_label: false,
            caption_label: String::new(),
            show_film_simulation: true,
            show_exposure_metadata: true,
        },
        p3_recipe,
        Some(FilmStockId::Chrome64),
        PhotoDeliveryFormat::Jpeg,
        92,
    )
    .expect("render framed HDR JPEG");
    let extracted = extract_jpeg_gain_map(&framed).expect("framed JPEG keeps valid MPF gain map");
    let gm_img = image::load_from_memory(extracted.secondary_jpeg)
        .expect("decode framed gain-map JPEG")
        .to_luma8();
    assert!(
        gm_img.get_pixel(0, 0)[0] <= 2,
        "GalleryWhite border must stay 0.0 EV, got {}",
        gm_img.get_pixel(0, 0)[0]
    );
}

fn write_synthetic_test_dng(path: &std::path::Path) {
    let width = 32_u32;
    let height = 24_u32;
    let raw_samples: Vec<u16> = vec![14_000_u16; (width * height) as usize];
    let raw_le: Vec<u8> = raw_samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut cursor = std::io::Cursor::new(Vec::new());
    export_dng_with_options(
        &mut cursor,
        &raw_le,
        filmic_engine::capture::transform::PixelSize { width, height },
        &DngExportOptions {
            cfa: BayerCfa::Rggb,
            ..DngExportOptions::default()
        },
    )
    .expect("write synthetic DNG");
    fs::write(path, cursor.into_inner()).expect("save synthetic DNG");
}

#[test]
fn cli_16bit_exports_grading_flags_json_and_scoped_lut() {
    let dir = TempDir::new().expect("tempdir");
    let dng1 = dir.path().join("shot.dng");
    write_synthetic_test_dng(&dng1);

    let lut_path = dir.path().join("warm.cube");
    fs::write(
        &lut_path,
        "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n",
    )
    .expect("write lut");

    let png16 = dir.path().join("out16.png");
    let tiff16 = dir.path().join("out16.tif");
    let jxl16 = dir.path().join("out16.jxl");
    assert!(get_active_custom_lut().is_none());
    run_from_args([
        "filmic",
        "develop",
        dng1.to_str().unwrap(),
        "-o",
        png16.to_str().unwrap(),
        "--exposure",
        "0.5",
        "--contrast",
        "1.1",
        "--saturation",
        "1.05",
        "--temp",
        "5800",
        "--tint",
        "4",
        "--grain",
        "0.1",
        "--halation",
        "0.2",
        "--hdr-headroom",
        "0.5",
        "--gamut",
        "display-p3",
        "--bit-depth",
        "16",
        "--lut",
        lut_path.to_str().unwrap(),
        "--json",
    ])
    .expect("cli develop 16-bit PNG");
    assert!(
        get_active_custom_lut().is_none(),
        "CLI develop must not mutate process-global ACTIVE_CUSTOM_LUT"
    );
    let png_decoded = img_codecs::decode_png_to_linear_rec2020(&fs::read(&png16).unwrap())
        .expect("decode 16-bit PNG");
    assert_eq!(png_decoded.bit_depth, 16);

    run_from_args([
        "filmic",
        "develop",
        dng1.to_str().unwrap(),
        "-o",
        tiff16.to_str().unwrap(),
        "--bit-depth",
        "16",
    ])
    .expect("cli develop 16-bit TIFF");
    let tiff_decoded = img_codecs::decode_tiff_to_linear_rec2020(&fs::read(&tiff16).unwrap())
        .expect("decode 16-bit TIFF");
    assert_eq!(tiff_decoded.bit_depth, 16);

    run_from_args([
        "filmic",
        "develop",
        dng1.to_str().unwrap(),
        "-o",
        jxl16.to_str().unwrap(),
        "--bit-depth",
        "16",
    ])
    .expect("cli develop 16-bit JXL");
    assert!(img_codecs::is_jxl(&fs::read(&jxl16).unwrap()));
}

#[test]
fn cli_batch_jxl_webp_burst_and_completions() {
    let dir = TempDir::new().expect("tempdir");
    let dng1 = dir.path().join("burst_1.dng");
    let dng2 = dir.path().join("burst_2.dng");
    write_synthetic_test_dng(&dng1);
    write_synthetic_test_dng(&dng2);

    let jxl_in = dir.path().join("sample.jxl");
    let webp_in = dir.path().join("sample.webp");
    run_from_args([
        "filmic",
        "develop",
        dng1.to_str().unwrap(),
        "-o",
        jxl_in.to_str().unwrap(),
    ])
    .expect("cli develop JXL");
    run_from_args([
        "filmic",
        "develop",
        dng1.to_str().unwrap(),
        "-o",
        webp_in.to_str().unwrap(),
    ])
    .expect("cli develop WebP");

    let batch_in = dir.path().join("batch_in");
    fs::create_dir_all(&batch_in).unwrap();
    fs::copy(&jxl_in, batch_in.join("a.jxl")).unwrap();
    fs::copy(&webp_in, batch_in.join("b.webp")).unwrap();
    let discovered =
        discover_input_files(std::slice::from_ref(&batch_in)).expect("discover jxl/webp");
    assert_eq!(discovered.len(), 2);

    let batch_out = dir.path().join("batch_jxl");
    let summary = execute_batch_with_options(
        &BatchConfig {
            input_paths: vec![batch_in],
            output_dir: batch_out.clone(),
            recipe: FilmRecipe::default(),
            quality: 90,
            overwrite: true,
            threads: Some(2),
        },
        BatchOutputFormat::Jxl,
        None,
        None::<&fn(&filmic_engine::pipeline::batch::BatchItemReport, usize, usize)>,
    )
    .expect("batch JXL export");
    assert_eq!(summary.succeeded, 2);
    assert!(img_codecs::is_jxl(
        &fs::read(batch_out.join("a.jxl")).unwrap()
    ));

    let burst_out = dir.path().join("burst_merged.jpg");
    let burst_dng = dir.path().join("burst_merged.dng");
    run_from_args([
        "filmic",
        "burst",
        dng1.to_str().unwrap(),
        dng2.to_str().unwrap(),
        "-o",
        burst_out.to_str().unwrap(),
        "--output-dng",
        burst_dng.to_str().unwrap(),
        "--json",
    ])
    .expect("cli burst merge+develop");
    assert!(burst_out.exists() && fs::metadata(&burst_out).unwrap().len() > 256);
    assert!(burst_dng.exists() && fs::metadata(&burst_dng).unwrap().len() > 256);

    let parsed = Cli::try_parse_from(["filmic", "completions", "bash"]).expect("parse completions");
    assert!(matches!(parsed.command, Some(Commands::Completions { .. })));
    run_from_args(["filmic", "completions", "zsh"]).expect("run completions zsh");
}
