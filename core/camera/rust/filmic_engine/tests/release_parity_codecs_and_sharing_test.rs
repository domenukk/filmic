//! End-to-end release verification suite covering:
//! 1. JPEG, WebP, RGBA PNG, RGB TIFF, vendor RAW (`.orf`/`.rw2`), and DNG pipeline & P3 framing,
//! 2. Camera live preview vs. captured photo colorimetric & dynamic-grain parity,
//! 3. Grain & Denoise signal verification across RGB/JPEG/WebP & RAW DNG + Film Sim preservation,
//! 4. Compact 0-ULP `filmic://` & clickable `https://.../?recipe=` sharing + `.cube` `AcesCctAp1`.

use std::io::Cursor;

use filmic_engine::{
    api::{
        capture::develop_capture_file,
        decode_recipe_deep_link, deserialize_recipe_from_json, develop_dng_bytes_with_format,
        develop_encoded_image_bytes_with_format, develop_rgb_image, encode_recipe_deep_link,
        encode_recipe_web_share_url,
        framing_and_limits::{PhotoFrameSpec, PhotoFrameStyle, render_framed_photo},
        get_film_stock_presets, get_preset_by_id,
    },
    capture::{
        exif_xmp::{extract_recipe_from_photo_xmp, re_stamp_dng_xmp_bytes},
        finishing::{AspectFrame, CaptureFinishing, FramingSpec, OutputResolution},
        image_ops::decode_encoded_image_raw_rgb8,
        transform::{PixelSize, TiffOrientation},
    },
    color_science::{
        CubeLut3D, LutColorSpace, MultiscalePyramidConfig, PhotoDeliveryFormat,
        export_aces_cct_look_cube_lut,
    },
    gpu_compute_kernels::FilmSimUniforms,
    pipeline::{
        dng::{DngExportOptions, export_dng_with_options},
        dng_opcode::extract_dng_tiff_orientation,
    },
    presets::FilmStockId,
    recipe::FilmRecipe,
    synthetic_scenes::{generate_synthetic_bayer_16bit_le, generate_synthetic_rgb_frame},
};
use image::{ColorType, ImageEncoder, ImageFormat, RgbaImage};

const SCENE_W: u32 = 96;
const SCENE_H: u32 = 72;
const QUALITY_HIGH: u8 = 95;
const TEST_ISO: u32 = 200;
const TEST_SHUTTER_S: f32 = 1.0 / 125.0;
const TEST_FOCUS_M: f32 = 2.0;
const MAX_PREVIEW_CAPTURE_MEAN_DIFF_LSB: f64 = 3.0;
const MAX_STOCK_LINK_CHARS: usize = 96;
const MAX_CUSTOM_LINK_CHARS: usize = 280;

fn count_as_f64(count: usize) -> f64 {
    f64::from(u32::try_from(count.max(1)).expect("test buffer length fits u32"))
}

fn mean_abs_rgb_diff(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len(), "RGB buffer lengths must match");
    let total: u32 = a
        .iter()
        .zip(b.iter())
        .map(|(&x, &y)| u32::from(x.abs_diff(y)))
        .sum();
    f64::from(total) / count_as_f64(a.len())
}

fn spatial_luma_stddev(rgb: &[u8]) -> f64 {
    let (pixels, _) = rgb.as_chunks::<3>();
    let lumas: Vec<f64> = pixels
        .iter()
        .map(|&[r, g, b]| 0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b))
        .collect();
    let denom = count_as_f64(lumas.len());
    let mean = lumas.iter().sum::<f64>() / denom;
    let var = lumas
        .iter()
        .map(|&y| {
            let d = y - mean;
            d * d
        })
        .sum::<f64>()
        / denom;
    var.sqrt()
}

fn chroma_diff_mean(rgb: &[u8]) -> f64 {
    let (pixels, _) = rgb.as_chunks::<3>();
    let sum: f64 = pixels
        .iter()
        .map(|&[r, g, b]| (f64::from(r) - f64::from(g)).abs() + (f64::from(b) - f64::from(g)).abs())
        .sum();
    sum / count_as_f64(pixels.len())
}

fn build_vendor_raw_orientation_header(magic: [u8; 4], orientation_code: u16) -> Vec<u8> {
    let mut buf = Vec::with_capacity(32);
    buf.extend_from_slice(&magic);
    buf.extend_from_slice(&8_u32.to_le_bytes());
    buf.extend_from_slice(&1_u16.to_le_bytes());
    buf.extend_from_slice(&0x0112_u16.to_le_bytes());
    buf.extend_from_slice(&3_u16.to_le_bytes());
    buf.extend_from_slice(&1_u32.to_le_bytes());
    buf.extend_from_slice(&orientation_code.to_le_bytes());
    buf.extend_from_slice(&0_u16.to_le_bytes());
    buf.extend_from_slice(&0_u32.to_le_bytes());
    buf
}

fn center_rgb(pixels: &[u8], width: u32, height: u32) -> [u8; 3] {
    let idx = ((height / 2) * width + (width / 2)) as usize * 3;
    [pixels[idx], pixels[idx + 1], pixels[idx + 2]]
}

#[test]
fn jpeg_webp_png_tiff_and_dng_pipeline_roundtrip() {
    let src_rgb = generate_synthetic_rgb_frame(
        filmic_engine::scopes::SyntheticScenePreset::ColorCheckerStudio,
        SCENE_W,
        SCENE_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        0.0,
    );
    let stock = FilmStockId::NostalgicSun;
    let mut recipe = get_preset_by_id(stock).recipe;
    recipe.denoise_chroma = 0.22;
    recipe.grain_amount = 0.18;

    let seed = develop_rgb_image(
        src_rgb.clone(),
        SCENE_W,
        SCENE_H,
        recipe.clone(),
        Some(stock),
        QUALITY_HIGH,
    )
    .expect("seed RGB develop");

    let dev_webp = develop_encoded_image_bytes_with_format(
        seed.jpeg_bytes.clone(),
        recipe.clone(),
        Some(stock),
        PhotoDeliveryFormat::Webp,
        QUALITY_HIGH,
    )
    .expect("JPEG -> WebP develop");
    assert!(
        dev_webp.jpeg_bytes.starts_with(b"RIFF"),
        "must emit RIFF/WebP"
    );

    let xmp_from_jpeg =
        extract_recipe_from_photo_xmp(&seed.jpeg_bytes).expect("extract XMP from JPEG");
    let xmp_from_webp =
        extract_recipe_from_photo_xmp(&dev_webp.jpeg_bytes).expect("extract XMP from WebP");
    assert_eq!(xmp_from_jpeg.film_stock, Some(FilmStockId::NostalgicSun));
    assert_eq!(xmp_from_webp.film_stock, Some(FilmStockId::NostalgicSun));
    assert!(
        (xmp_from_webp.denoise_chroma - 0.22).abs() < 1e-4,
        "WebP XMP must preserve denoise_chroma"
    );

    let redev_from_webp = develop_encoded_image_bytes_with_format(
        dev_webp.jpeg_bytes,
        get_preset_by_id(FilmStockId::Chrome64).recipe,
        Some(FilmStockId::Chrome64),
        PhotoDeliveryFormat::Jpeg,
        QUALITY_HIGH,
    )
    .expect("WebP -> JPEG re-develop");
    assert!(
        redev_from_webp.jpeg_bytes.starts_with(&[0xFF, 0xD8]),
        "WebP re-develop must produce valid JPEG"
    );

    let mut rgba = RgbaImage::new(16, 16);
    for (x, _, px) in rgba.enumerate_pixels_mut() {
        *px = if x < 8 {
            image::Rgba([250, 12, 240, 0])
        } else {
            image::Rgba([180, 160, 140, 255])
        };
    }
    let mut png_bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png_bytes)
        .write_image(rgba.as_raw(), 16, 16, ColorType::Rgba8.into())
        .expect("encode RGBA PNG");
    let (decoded_png, _) = decode_encoded_image_raw_rgb8(&png_bytes).expect("decode RGBA PNG");
    assert_eq!(&decoded_png.pixels[0..3], &[0, 0, 0]);
    assert_eq!(&decoded_png.pixels[8 * 3..8 * 3 + 3], &[180, 160, 140]);
}

#[test]
fn rgb_tiff_and_16bit_bayer_dng_pipeline_roundtrip() {
    let src_rgb = generate_synthetic_rgb_frame(
        filmic_engine::scopes::SyntheticScenePreset::ColorCheckerStudio,
        SCENE_W,
        SCENE_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        0.0,
    );
    let stock = FilmStockId::NostalgicSun;
    let recipe = get_preset_by_id(stock).recipe;
    let tmp = tempfile::tempdir().expect("tempdir");
    let tiff_path = tmp.path().join("sample_rgb.tiff");
    let out_jpg = tmp.path().join("from_tiff.jpg");
    let mut tiff_cursor = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(
        image::RgbImage::from_raw(SCENE_W, SCENE_H, src_rgb).expect("rgb image"),
    )
    .write_to(&mut tiff_cursor, ImageFormat::Tiff)
    .expect("write RGB TIFF");
    std::fs::write(&tiff_path, tiff_cursor.into_inner()).expect("save TIFF");
    let tiff_dev = develop_capture_file(
        tiff_path.to_string_lossy().into_owned(),
        out_jpg.to_string_lossy().into_owned(),
        recipe.clone(),
        Some(stock),
        CaptureFinishing {
            framing: FramingSpec {
                crop_factor: 1.0,
                aspect: AspectFrame::Native,
            },
            orientation: TiffOrientation::TopLeft,
            output: OutputResolution::Native,
            gps: None,
            preview_exposure_match: None,
        },
        QUALITY_HIGH,
    )
    .expect("RGB TIFF must develop via Encoded fallback");
    assert_eq!(tiff_dev.manifest.width, SCENE_W);
    assert_eq!(tiff_dev.manifest.height, SCENE_H);

    let raw_le = generate_synthetic_bayer_16bit_le(
        filmic_engine::scopes::SyntheticScenePreset::GoldenHourPortrait,
        SCENE_W,
        SCENE_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        0.0,
    );
    let mut dng_cursor = Cursor::new(Vec::new());
    export_dng_with_options(
        &mut dng_cursor,
        &raw_le,
        PixelSize {
            width: SCENE_W,
            height: SCENE_H,
        },
        &DngExportOptions::default(),
    )
    .expect("export 16-bit DNG");
    let dng_dev = develop_dng_bytes_with_format(
        dng_cursor.into_inner(),
        recipe,
        Some(stock),
        PhotoDeliveryFormat::Webp,
        QUALITY_HIGH,
    )
    .expect("develop DNG to WebP");
    assert!(
        dng_dev.jpeg_bytes.starts_with(b"RIFF"),
        "DNG -> WebP must produce RIFF container"
    );
}

#[test]
fn display_p3_framing_and_vendor_raw_orientation_preserve_fidelity() {
    let saturated_coral_rgb: Vec<u8> = [232_u8, 68, 28].repeat((SCENE_W * SCENE_H) as usize);
    let mut p3_recipe = get_preset_by_id(FilmStockId::Vivid400).recipe;
    p3_recipe.color_space = filmic_engine::color_science::OutputColorSpace::DisplayP3;
    p3_recipe.grain_amount = 0.0;
    p3_recipe.vignette_amount = 0.0;
    let p3_photo = develop_rgb_image(
        saturated_coral_rgb,
        SCENE_W,
        SCENE_H,
        p3_recipe.clone(),
        Some(FilmStockId::Vivid400),
        100,
    )
    .expect("develop P3 JPEG");
    let (unframed_p3, p3_tag) =
        decode_encoded_image_raw_rgb8(&p3_photo.jpeg_bytes).expect("decode P3");
    assert!(p3_tag.is_some(), "P3 export must embed Display-P3 ICC");
    let spec = PhotoFrameSpec {
        style: PhotoFrameStyle::GalleryWhite,
        ..PhotoFrameSpec::default()
    };
    let framed_p3 = render_framed_photo(
        p3_photo.jpeg_bytes,
        spec,
        p3_recipe.clone(),
        Some(FilmStockId::Vivid400),
        PhotoDeliveryFormat::Webp,
        100,
    )
    .expect("render framed P3 WebP");
    let (framed_buf, framed_p3_tag) =
        decode_encoded_image_raw_rgb8(&framed_p3).expect("decode framed P3");
    assert!(framed_p3_tag.is_some(), "framed P3 export must keep P3 ICC");
    let unframed_center = center_rgb(&unframed_p3.pixels, unframed_p3.width, unframed_p3.height);
    let framed_center = center_rgb(&framed_buf.pixels, framed_buf.width, framed_buf.height);
    for c in 0..3 {
        assert!(
            unframed_center[c].abs_diff(framed_center[c]) <= 2,
            "Display-P3 framed center channel {c} shifted: {unframed_center:?} vs {framed_center:?}"
        );
    }

    let orf_hdr = build_vendor_raw_orientation_header(*b"IIRO", 6);
    let rw2_hdr = build_vendor_raw_orientation_header([b'I', b'I', 0x55, 0x00], 8);
    assert_eq!(
        extract_dng_tiff_orientation(&orf_hdr),
        TiffOrientation::RightTop
    );
    assert_eq!(
        extract_dng_tiff_orientation(&rw2_hdr),
        TiffOrientation::LeftBottom
    );
    let restamped_orf = re_stamp_dng_xmp_bytes(
        orf_hdr.clone(),
        &p3_recipe,
        Some(FilmStockId::Vivid400),
        None,
        Some("Caption"),
    )
    .expect("vendor RAW re-stamp must not fail");
    assert_eq!(
        restamped_orf, orf_hdr,
        "vendor RAW bytes must stay untouched"
    );
}

#[test]
fn live_preview_matches_captured_photo_and_animates_live_grain_and_scales_pyramid() {
    let scene = generate_synthetic_rgb_frame(
        filmic_engine::scopes::SyntheticScenePreset::GoldenHourPortrait,
        SCENE_W,
        SCENE_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        0.0,
    );
    for preset in get_film_stock_presets() {
        let mut capture_recipe = preset.recipe.for_rgb_input();
        capture_recipe.grain_amount = 0.0;
        let live_recipe = capture_recipe.for_live_preview();

        let preview_rgb = filmic_engine::cpu_reference::cpu_grade_rgb_reference(
            &scene,
            SCENE_W,
            SCENE_H,
            &live_recipe,
            Some(preset.id),
        );
        let photo_rgb = filmic_engine::cpu_reference::cpu_grade_rgb_reference(
            &scene,
            SCENE_W,
            SCENE_H,
            &capture_recipe,
            Some(preset.id),
        );
        let diff = mean_abs_rgb_diff(&preview_rgb, &photo_rgb);
        assert!(
            diff <= MAX_PREVIEW_CAPTURE_MEAN_DIFF_LSB,
            "{} preview vs photo drifted by {diff:.3} LSB",
            preset.name
        );
    }

    let mut p3 = get_preset_by_id(FilmStockId::NostalgicSun).recipe;
    p3.color_space = filmic_engine::color_science::OutputColorSpace::DisplayP3;
    assert_eq!(
        p3.for_live_preview().color_space,
        filmic_engine::color_science::OutputColorSpace::Srgb
    );

    let default_r = FilmRecipe::default();
    let live_ubo = FilmSimUniforms::for_live_preview_surface(&default_r, (1280, 720), None);
    assert_eq!(live_ubo.grain_seed_override & 1, 0);
    assert!(live_ubo.auto_lens_correction_enabled());
    let mut seeded_r = default_r.clone();
    seeded_r.time = 1.25;
    let live_seeded_ubo = FilmSimUniforms::for_live_preview_surface(&seeded_r, (1280, 720), None);
    assert_eq!(live_seeded_ubo.grain_seed_override & 1, 0);

    let hal_recipe = FilmRecipe {
        halation_amount: 0.4,
        clarity: 0.3,
        ..FilmRecipe::default().for_rgb_input()
    };
    let cfg_1080 =
        MultiscalePyramidConfig::from_recipe(&hal_recipe, (1080, 720), None, None, false);
    let cfg_540 = MultiscalePyramidConfig::from_recipe(&hal_recipe, (540, 360), None, None, false);
    let cfg_2160 =
        MultiscalePyramidConfig::from_recipe(&hal_recipe, (2160, 1440), None, None, false);
    assert!(
        cfg_540.scaled_expand_step_weights(5, 0).detail_band_w
            > cfg_1080.scaled_expand_step_weights(5, 0).detail_band_w
            && cfg_2160.scaled_expand_step_weights(5, 2).hal_bounce_w
                > cfg_1080.scaled_expand_step_weights(5, 2).hal_bounce_w,
        "pyramid must scale 540p clarity downward (L1->L0) and 4K halation upward (L1->L2) cleanly"
    );
}

#[test]
fn grain_and_denoise_modulate_signal_monotonically_on_rgb_frames() {
    let flat_midgrey = vec![118_u8; (SCENE_W * SCENE_H * 3) as usize];
    let mut prev_std = -1.0_f64;
    for (amount, rough) in [
        (0.0_f32, 0.25_f32),
        (0.10, 0.30),
        (0.30, 0.55),
        (0.75, 1.10),
    ] {
        let r = FilmRecipe {
            grain_amount: amount,
            grain_roughness: rough,
            time: 0.37,
            ..FilmRecipe::default().for_rgb_input()
        };
        let out = filmic_engine::cpu_reference::cpu_grade_rgb_reference(
            &flat_midgrey,
            SCENE_W,
            SCENE_H,
            &r,
            Some(FilmStockId::Standard),
        );
        let s = spatial_luma_stddev(&out);
        assert!(
            s > prev_std,
            "grain amount={amount} stddev {s:.3} must exceed previous {prev_std:.3}"
        );
        prev_std = s;
    }

    let mut noisy = vec![118_u8; (SCENE_W * SCENE_H * 3) as usize];
    for (idx, px) in noisy.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let hash = (idx.wrapping_mul(1_103_515_245).wrapping_add(12_345) >> 16) & 0x1F;
        let delta = i16::try_from(hash).unwrap_or(0) - 16;
        px[0] = u8::try_from((118_i16 + delta).clamp(0, 255)).unwrap_or(118);
        px[1] = u8::try_from((118_i16 - delta / 2).clamp(0, 255)).unwrap_or(118);
        px[2] = u8::try_from((118_i16 - delta).clamp(0, 255)).unwrap_or(118);
    }
    let nr_off = filmic_engine::cpu_reference::cpu_grade_rgb_reference(
        &noisy,
        SCENE_W,
        SCENE_H,
        &FilmRecipe::default().for_rgb_input(),
        Some(FilmStockId::Standard),
    );
    let nr_on_recipe = FilmRecipe {
        denoise_chroma: 0.65,
        denoise_luma: 0.45,
        ..FilmRecipe::default().for_rgb_input()
    };
    let nr_on = filmic_engine::cpu_reference::cpu_grade_rgb_reference(
        &noisy,
        SCENE_W,
        SCENE_H,
        &nr_on_recipe,
        Some(FilmStockId::Standard),
    );
    assert!(
        chroma_diff_mean(&nr_on) < chroma_diff_mean(&nr_off) * 0.65,
        "Chroma NR must significantly cut sensor color noise"
    );
    assert!(
        spatial_luma_stddev(&nr_on) < spatial_luma_stddev(&nr_off) * 0.80,
        "Luma NR must significantly cut sensor luminance noise"
    );
}

#[test]
fn film_sims_preserve_grain_and_denoise_and_share_via_compact_links_web_urls_and_cube() {
    for preset in get_film_stock_presets() {
        if preset.id == FilmStockId::Standard {
            assert!(
                preset.recipe.grain_amount.abs() <= f32::EPSILON,
                "Standard must have zero default grain"
            );
            assert!(
                preset.recipe.denoise_chroma.abs() <= f32::EPSILON,
                "Standard must have zero default chroma NR"
            );
        } else {
            assert!(
                preset.recipe.grain_amount >= 0.03,
                "{} must carry authentic visible grain",
                preset.name
            );
            assert!(
                preset.recipe.denoise_chroma >= 0.04,
                "{} must tame digital RGB color noise",
                preset.name
            );
        }
        let expected_sim = FilmRecipe {
            iso: FilmRecipe::default().iso,
            defringe_amount: 0.0,
            moire_suppression: 0.0,
            ..preset.recipe.clone()
        };
        assert_eq!(preset.recipe.extract_film_sim(), expected_sim);
        let link = encode_recipe_deep_link(preset.recipe.clone()).expect("encode stock link");
        assert!(
            link.starts_with("filmic://recipe?json="),
            "must start with filmic:// scheme"
        );
        assert!(
            link.len() <= MAX_STOCK_LINK_CHARS,
            "{} link too long ({} chars): {link}",
            preset.name,
            link.len()
        );
        let decoded = decode_recipe_deep_link(link).expect("decode stock link");
        assert_eq!(decoded, preset.recipe);
    }

    let mut custom = get_preset_by_id(FilmStockId::Golden200).recipe;
    custom.name = "Warm Zurich Afternoon".to_string();
    custom.grain_amount = 0.28;
    custom.denoise_chroma = 0.34;
    custom.denoise_luma = 0.12;
    custom.hsl_hue_green = 5.5;
    let web_url = encode_recipe_web_share_url(
        "https://filmic.example/studio?tab=1#top".to_string(),
        custom.clone(),
    )
    .expect("encode web share URL");
    assert!(
        web_url.starts_with("https://filmic.example/studio?recipe="),
        "web share URL must anchor query at ?recipe="
    );
    assert!(
        web_url.len() <= MAX_CUSTOM_LINK_CHARS,
        "custom web share URL should stay compact ({} chars)",
        web_url.len()
    );
    let from_multiline = deserialize_recipe_from_json(format!(
        "Try my Film Sim — Warm Zurich Afternoon!\n{web_url}\nShot on 28mm"
    ))
    .expect("decode multiline web share URL");
    assert_eq!(from_multiline, custom);

    let cube_text =
        export_aces_cct_look_cube_lut(&custom, Some(FilmStockId::Golden200), &custom.name)
            .expect("export .cube");
    assert!(
        cube_text.contains("# FILMIC_LUT_SPACE: AcesCctAp1"),
        ".cube export must stamp AcesCctAp1 color-space tag"
    );
    let parsed_cube = CubeLut3D::parse(&cube_text).expect("re-parse exported .cube");
    assert_eq!(parsed_cube.color_space, LutColorSpace::AcesCctAp1);
}
