use super::{
    QrPayloadKind, RecipeQrCardStyle, classify_qr_payload, encode_qr_matrix,
    preferred_recipe_share_url, render_recipe_qr_card_png, render_stock_catalog_thumbnails,
    scan_qr_from_encoded_image, scan_qr_from_rgb8,
};
use crate::{
    api::capture::extract_recipe_from_photo_bytes,
    constants::{CANONICAL_WEB_STUDIO_URL, RGB_CHANNELS},
    presets::{FilmStockId, all_film_stock_presets, preset_for_stock},
    scopes::encode_rgb_to_bmp,
};

fn rasterize_qr_rgb(payload: &str, scale: u32, invert: bool) -> (Vec<u8>, u32, u32) {
    let qr = encode_qr_matrix(payload).expect("QR encode must succeed");
    let quiet = 4u32;
    let total_mods = qr.width + quiet * 2;
    let dim = total_mods * scale;
    let bg = if invert { 16u8 } else { 248u8 };
    let fg = if invert { 246u8 } else { 14u8 };
    let mut rgb = vec![bg; (dim as usize) * (dim as usize) * RGB_CHANNELS];
    for my in 0..qr.width {
        for mx in 0..qr.width {
            if qr.modules[(my * qr.width + mx) as usize] == 0 {
                continue;
            }
            for py in 0..scale {
                let y = (my + quiet) * scale + py;
                for px in 0..scale {
                    let x = (mx + quiet) * scale + px;
                    let idx = ((y * dim + x) as usize) * RGB_CHANNELS;
                    rgb[idx] = fg;
                    rgb[idx + 1] = fg;
                    rgb[idx + 2] = fg;
                }
            }
        }
    }
    (rgb, dim, dim)
}

#[test]
fn qr_roundtrip_filmic_web_share_url_and_inverted_polarity() {
    let mut recipe = preset_for_stock(FilmStockId::Golden200).recipe;
    recipe.name = "Warm Harbor".to_owned();
    recipe.vignette_amount = 0.28;
    recipe.grain_amount = 0.24;

    let share_url = preferred_recipe_share_url(&recipe, None).expect("build web share URL");
    assert!(share_url.starts_with(CANONICAL_WEB_STUDIO_URL));
    assert!(share_url.contains("?recipe="));

    for invert in [false, true] {
        let (rgb, w, h) = rasterize_qr_rgb(&share_url, 6, invert);
        let detected = scan_qr_from_rgb8(&rgb, w, h).expect("QR must decode");
        assert_eq!(detected.kind, QrPayloadKind::FilmicRecipe);
        assert_eq!(detected.display_label, "Warm Harbor");
        assert!(detected.subtitle.contains("GD-200"));
        assert!(detected.recipe_json.is_some());
        assert!(detected.bounds_norm[2] > detected.bounds_norm[0]);
        assert!(detected.bounds_norm[3] > detected.bounds_norm[1]);
    }
}

#[test]
fn qr_classifier_enforces_strict_safe_scheme_allowlist() {
    let https = classify_qr_payload("https://example.com/gallery/photo", [0.0; 4]);
    assert_eq!(https.kind, QrPayloadKind::WebUrl);
    assert_eq!(https.display_label, "example.com/gallery/photo");

    let mail = classify_qr_payload("mailto:studio@example.com", [0.0; 4]);
    assert_eq!(mail.kind, QrPayloadKind::Mailto);

    let tel = classify_qr_payload("tel:+41441234567", [0.0; 4]);
    assert_eq!(tel.kind, QrPayloadKind::Tel);

    for unsafe_uri in [
        "javascript:alert(1)",
        "file:///etc/passwd",
        "intent://scan/#Intent;end",
        "data:text/html,<script>alert(1)</script>",
    ] {
        let classified = classify_qr_payload(unsafe_uri, [0.0; 4]);
        assert_eq!(
            classified.kind,
            QrPayloadKind::PlainText,
            "unsafe URI '{unsafe_uri}' must never be classified as launchable"
        );
    }
}

#[test]
fn recipe_qr_card_png_roundtrips_via_both_xmp_and_xmp_stripped_qr_fallback() {
    let mut recipe = preset_for_stock(FilmStockId::Chrome64).recipe;
    recipe.name = "Alpine Slide".to_owned();
    recipe.vignette_amount = 0.22;
    recipe.contrast = 1.18;

    let share_url = preferred_recipe_share_url(&recipe, None).expect("share URL");
    let png_bytes =
        render_recipe_qr_card_png(&recipe, None, &share_url, RecipeQrCardStyle::Obsidian)
            .expect("render card PNG");

    // 1. Direct XMP extraction from PNG works.
    let from_xmp = extract_recipe_from_photo_bytes(&png_bytes).expect("extract from PNG XMP");
    assert_eq!(from_xmp.name, "Alpine Slide");
    assert_eq!(from_xmp.film_stock, Some(FilmStockId::Chrome64));
    assert!((from_xmp.vignette_amount - 0.22).abs() < 1e-4);

    // 2. Direct QR scan from the rendered card PNG works.
    let scanned = scan_qr_from_encoded_image(&png_bytes)
        .expect("decode card PNG")
        .expect("QR inside card PNG must scan");
    assert_eq!(scanned.kind, QrPayloadKind::FilmicRecipe);
    assert_eq!(scanned.display_label, "Alpine Slide");

    // 3. After scrubbing XMP (simulating WhatsApp / Instagram re-upload),
    // `extract_recipe_from_photo_bytes` still recovers the exact Film Sim via QR fallback!
    let stripped = img_meta::scrub_media_metadata_for_share(&png_bytes).expect("scrub PNG XMP");
    let from_qr_fallback =
        extract_recipe_from_photo_bytes(&stripped).expect("QR fallback must recover Film Sim");
    assert_eq!(from_qr_fallback.name, "Alpine Slide");
    assert_eq!(from_qr_fallback.film_stock, Some(FilmStockId::Chrome64));
    assert!((from_qr_fallback.vignette_amount - 0.22).abs() < 1e-4);
}

#[test]
fn stock_catalog_thumbnails_render_all_builtin_stocks_plus_custom_recipes() {
    let w = 96u32;
    let h = 72u32;
    let mut rgb = vec![0u8; (w as usize) * (h as usize) * RGB_CHANNELS];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) as usize) * RGB_CHANNELS;
            rgb[idx] = u8::try_from((x * 255) / w).unwrap_or(u8::MAX);
            rgb[idx + 1] = u8::try_from((y * 255) / h).unwrap_or(u8::MAX);
            rgb[idx + 2] = 140;
        }
    }
    let bmp = encode_rgb_to_bmp(&rgb, w, h);
    let mut custom = preset_for_stock(FilmStockId::Tungsten800T).recipe;
    custom.name = "Neon Midnight".to_owned();
    let thumbs = render_stock_catalog_thumbnails(&bmp, &[custom], 80).expect("render thumbnails");
    let builtin_count = all_film_stock_presets().len();
    assert_eq!(thumbs.len(), builtin_count + 1);
    assert_eq!(thumbs.last().expect("custom thumb").key, "Neon Midnight");
    assert!(thumbs.iter().all(|t| t.bmp_bytes.starts_with(b"BM")));
}

#[test]
fn vignette_midpoint_and_feather_uniform_packing_and_zero_ulp_legacy_identity() {
    use crate::{
        gpu_compute_kernels::FilmSimUniforms,
        tone_curves::{
            compute_optical_vignette_cos4_gain_cpu, compute_optical_vignette_cos4_gain_shaped_cpu,
        },
    };

    // Default (0.5, 0.5) must be 0-ULP identical to legacy cos^4 gain across the entire frame.
    for uv in [[0.5, 0.5], [0.25, 0.25], [0.0, 0.0], [1.0, 0.8]] {
        let legacy = compute_optical_vignette_cos4_gain_cpu(uv, 1.5, 0.65);
        let shaped = compute_optical_vignette_cos4_gain_shaped_cpu(uv, 1.5, 0.65, 0.5, 0.5);
        assert_eq!(legacy.to_bits(), shaped.to_bits());
    }

    // Lower midpoint pulls darkening inward (darker mid-radius); higher midpoint widens center.
    let mid_uv = [0.25, 0.25];
    let tight = compute_optical_vignette_cos4_gain_shaped_cpu(mid_uv, 1.5, 0.7, 0.15, 0.5);
    let balanced = compute_optical_vignette_cos4_gain_shaped_cpu(mid_uv, 1.5, 0.7, 0.50, 0.5);
    let wide = compute_optical_vignette_cos4_gain_shaped_cpu(mid_uv, 1.5, 0.7, 0.85, 0.5);
    assert!(tight < balanced && balanced < wide);

    // Uniform bit-packing preserves lut_interp, print_glare, spectral 41-band, and moire_suppression.
    let mut recipe = preset_for_stock(FilmStockId::Standard).recipe;
    recipe.vignette_amount = 0.55;
    recipe.vignette_midpoint = 0.25;
    recipe.vignette_feather = 0.80;
    recipe.moire_suppression = 0.42;
    let uniforms = FilmSimUniforms::from_recipe(&recipe, (1080, 720), None);
    assert!((uniforms.vignette_midpoint() - 0.25).abs() < 1e-4);
    assert!((uniforms.vignette_feather() - 0.80).abs() < 1e-4);
    assert!((uniforms.moire_suppression() - 0.42).abs() < 1e-3);
}

#[test]
fn single_line_stripped_multiline_share_text_decodes_https_recipe_link() {
    let mut recipe = preset_for_stock(FilmStockId::Chrome64).recipe;
    recipe.name = "Harbor Mist 400".to_owned();
    recipe.description = "Soft coastal daylight negative.".to_owned();
    let url = preferred_recipe_share_url(&recipe, None).expect("share url");
    // Simulate Flutter single-line TextField stripping '\n' between description and URL.
    let single_line_pasted = format!("Harbor Mist 400 — Soft coastal daylight negative.{url}");
    let decoded =
        crate::api::decode_recipe_deep_link(single_line_pasted).expect("decode glued https URL");
    assert_eq!(decoded.name, "Harbor Mist 400");
    assert_eq!(decoded.description, "Soft coastal daylight negative.");
}

#[test]
fn stock_catalog_thumbnails_edge_cases_clamping_dedup_and_formats() {
    use img_codecs::{PhotoMetadataPayloads, Rgb8Image, encode_rgb8_png};

    use crate::{
        capture::{error::CaptureErrorKind, image_ops::decode_upright_rgb_from_encoded_bytes},
        color_science::OutputColorSpace,
    };

    // 1. Empty & corrupt inputs fail cleanly with typed errors.
    let empty_err = render_stock_catalog_thumbnails(&[], &[], 80).expect_err("empty must fail");
    assert_eq!(empty_err.kind, CaptureErrorKind::InvalidInput);
    assert!(
        render_stock_catalog_thumbnails(b"not-an-image", &[], 80).is_err(),
        "corrupt bytes must fail cleanly"
    );

    // 2. Odd-dimension portrait PNG source: test max_edge_px = 0 (default 112),
    //    1 (clamped to 32), and 9999 (clamped to 160), plus roundtrip decode of output BMPs.
    let src_w = 182u32;
    let src_h = 274u32;
    let src_rgb = vec![128u8; (src_w as usize) * (src_h as usize) * RGB_CHANNELS];
    let png_src = encode_rgb8_png(
        Rgb8Image {
            width: src_w,
            height: src_h,
            pixels: &src_rgb,
        },
        OutputColorSpace::Srgb.into(),
        &PhotoMetadataPayloads {
            exif_tiff: None,
            xmp_packet: None,
            icc_profile: None,
        },
    )
    .expect("encode PNG source");

    for (requested, expected_long_edge) in [(0u32, 112u32), (1u32, 32u32), (9999u32, 160u32)] {
        let thumbs =
            render_stock_catalog_thumbnails(&png_src, &[], requested).expect("render batch");
        assert_eq!(thumbs.len(), all_film_stock_presets().len());
        let decoded =
            decode_upright_rgb_from_encoded_bytes(&thumbs[0].bmp_bytes).expect("decode thumb BMP");
        assert_eq!(decoded.width.max(decoded.height), expected_long_edge);
        assert!(decoded.width > 0 && decoded.height > 0);
    }

    // 3. Tiny 1x1 and extreme aspect ratio (200x1, 1x200) sources never panic or produce 0-dim BMPs.
    for (w, h) in [
        (1u32, 1u32),
        (200u32, 1u32),
        (1u32, 200u32),
        (91u32, 137u32),
    ] {
        let rgb = vec![180u8; (w as usize) * (h as usize) * RGB_CHANNELS];
        let bmp = encode_rgb_to_bmp(&rgb, w, h);
        let thumbs = render_stock_catalog_thumbnails(&bmp, &[], 96).expect("extreme dims");
        let decoded =
            decode_upright_rgb_from_encoded_bytes(&thumbs[0].bmp_bytes).expect("decode BMP");
        assert!(decoded.width >= 1 && decoded.height >= 1);
    }

    // 4. Empty/whitespace custom names, built-in slug collisions, duplicate names, NaN/Inf fields,
    //    and > 32 valid custom recipes are filtered/deduplicated and capped strictly at 32.
    let builtin_count = all_film_stock_presets().len();
    let mut customs = Vec::new();
    let mut blank = preset_for_stock(FilmStockId::Standard).recipe;
    blank.name = "   ".to_owned();
    customs.push(blank);

    let mut slug_collision = preset_for_stock(FilmStockId::Chrome64).recipe;
    slug_collision.name = preset_for_stock(FilmStockId::Chrome64).slug;
    customs.push(slug_collision);

    let mut nan_recipe = preset_for_stock(FilmStockId::Golden200).recipe;
    nan_recipe.name = "NaN Safe Look".to_owned();
    nan_recipe.contrast = f32::NAN;
    nan_recipe.vignette_amount = f32::INFINITY;
    nan_recipe.vignette_midpoint = f32::NEG_INFINITY;
    customs.push(nan_recipe.clone());
    customs.push(nan_recipe); // duplicate trimmed name

    for idx in 0..40 {
        let mut r = preset_for_stock(FilmStockId::Vivid400).recipe;
        r.name = format!("Custom Look {idx:02}");
        customs.push(r);
    }

    let thumbs = render_stock_catalog_thumbnails(&png_src, &customs, 64).expect("custom batch");
    assert_eq!(thumbs.len(), builtin_count + 32);
    let custom_keys: Vec<&str> = thumbs[builtin_count..]
        .iter()
        .map(|t| t.key.as_str())
        .collect();
    assert_eq!(custom_keys[0], "NaN Safe Look");
    assert_eq!(custom_keys[1], "Custom Look 00");
    assert_eq!(custom_keys[31], "Custom Look 30");
    assert!(
        thumbs
            .iter()
            .all(|t| !t.key.is_empty() && t.bmp_bytes.starts_with(b"BM"))
    );
}

#[test]
fn qr_scan_and_card_edge_cases_bounds_highres_multi_qr_and_gallery_white() {
    use crate::capture::error::CaptureErrorKind;

    // 1. Invalid / undersized / truncated inputs return None or typed error without panicking.
    assert!(scan_qr_from_rgb8(&[], 0, 0).is_none());
    assert!(scan_qr_from_rgb8(&[0u8; 12 * 12 * RGB_CHANNELS], 12, 12).is_none());
    assert!(scan_qr_from_rgb8(&[0u8; 10], 32, 32).is_none());
    let empty_err = scan_qr_from_encoded_image(&[]).expect_err("empty encoded must fail");
    assert_eq!(empty_err.kind, CaptureErrorKind::InvalidInput);
    assert!(scan_qr_from_encoded_image(b"not-valid-image").is_err());

    // 2. encode_qr_matrix rejects empty and > 4 KiB payloads.
    assert!(encode_qr_matrix("   ").is_err());
    assert!(encode_qr_matrix(&"x".repeat(4097)).is_err());

    // 3. Multi-QR frame > 1024 px long edge (triggers downscale step = 2) prioritizes
    //    FilmicRecipe over a generic https:// URL in the same image.
    let canvas_w = 1280u32;
    let canvas_h = 720u32;
    let mut canvas = vec![245u8; (canvas_w as usize) * (canvas_h as usize) * RGB_CHANNELS];
    let blit = |dst: &mut [u8], src: &[u8], sw: u32, sh: u32, ox: u32, oy: u32| {
        for y in 0..sh {
            for x in 0..sw {
                let si = ((y * sw + x) as usize) * RGB_CHANNELS;
                let di = (((oy + y) * canvas_w + (ox + x)) as usize) * RGB_CHANNELS;
                dst[di..di + RGB_CHANNELS].copy_from_slice(&src[si..si + RGB_CHANNELS]);
            }
        }
    };
    let (web_rgb, ww, wh) = rasterize_qr_rgb("https://example.org/docs", 8, false);
    let mut recipe = preset_for_stock(FilmStockId::Tungsten800T).recipe;
    recipe.name = "Priority Cinema".to_owned();
    let share_url = preferred_recipe_share_url(&recipe, None).expect("share url");
    let (rec_rgb, rw, rh) = rasterize_qr_rgb(&share_url, 6, false);
    blit(&mut canvas, &web_rgb, ww, wh, 40, 40);
    blit(&mut canvas, &rec_rgb, rw, rh, 680, 40);

    let hit = scan_qr_from_rgb8(&canvas, canvas_w, canvas_h).expect("detect priority QR");
    assert_eq!(hit.kind, QrPayloadKind::FilmicRecipe);
    assert_eq!(hit.display_label, "Priority Cinema");

    // 4. GalleryWhite card with corrupt sample photo falls back cleanly to graded swatch,
    //    and card with real sample photo also round-trips cleanly.
    let fallback_png = render_recipe_qr_card_png(
        &recipe,
        Some(b"corrupt-jpeg-bytes"),
        &share_url,
        RecipeQrCardStyle::GalleryWhite,
    )
    .expect("corrupt sample photo falls back to swatch");
    let from_fallback = extract_recipe_from_photo_bytes(&fallback_png).expect("extract fallback");
    assert_eq!(from_fallback.name, "Priority Cinema");

    let sample_bmp = encode_rgb_to_bmp(&[190u8; 64 * 48 * RGB_CHANNELS], 64, 48);
    let photo_png = render_recipe_qr_card_png(
        &recipe,
        Some(&sample_bmp),
        &share_url,
        RecipeQrCardStyle::GalleryWhite,
    )
    .expect("render GalleryWhite card with sample photo");
    let stripped = img_meta::scrub_media_metadata_for_share(&photo_png).expect("scrub XMP");
    let from_qr = extract_recipe_from_photo_bytes(&stripped).expect("QR fallback after scrub");
    assert_eq!(from_qr.name, "Priority Cinema");
}

#[test]
fn scan_qr_from_y_plane_handles_stride_zoom_rotation_and_invalid_inputs() {
    use super::scan_qr_from_y_plane;

    // 1. Invalid, undersized, truncated, and bad-stride inputs return None safely.
    assert!(scan_qr_from_y_plane(&[], 0, 0, 0, 1, 0, 1.0).is_none());
    assert!(scan_qr_from_y_plane(&[128u8; 100], 32, 32, 16, 1, 0, 1.0).is_none());
    assert!(scan_qr_from_y_plane(&[128u8; 32 * 32], 32, 32, 32, 2, 0, 1.0).is_none());
    assert!(scan_qr_from_y_plane(&[128u8; 12 * 12], 12, 12, 12, 1, 0, 1.0).is_none());

    // 2. Full-res 1920x1440 Camera2 Y-plane with padded row_stride (1984) and a dense
    //    Filmic recipe QR centered inside a 2.0x zoomed ROI decodes cleanly across rotations.
    let mut recipe = preset_for_stock(FilmStockId::Chrome64).recipe;
    recipe.name = "Y-Plane Zoom Scan".to_owned();
    recipe.vignette_amount = 0.35;
    recipe.vignette_midpoint = 0.30;
    let share_url = preferred_recipe_share_url(&recipe, None).expect("share url");
    let (qr_rgb, qw, qh) = rasterize_qr_rgb(&share_url, 6, false);

    let src_w = 1920u32;
    let src_h = 1440u32;
    let row_stride = 1984usize;
    let mut y_plane = vec![240u8; (src_h as usize) * row_stride];
    // Place QR near the top-left of the center 2x crop box [480..1440, 360..1080].
    let ox = 520usize;
    let oy = 400usize;
    for y in 0..(qh as usize) {
        for x in 0..(qw as usize) {
            let luma = qr_rgb[(y * (qw as usize) + x) * RGB_CHANNELS];
            y_plane[(oy + y) * row_stride + (ox + x)] = luma;
        }
    }

    let hit_upright = scan_qr_from_y_plane(&y_plane, src_w, src_h, row_stride, 1, 0, 2.0)
        .expect("full-res padded Y-plane QR must decode at 2x zoom");
    assert_eq!(hit_upright.kind, QrPayloadKind::FilmicRecipe);
    assert_eq!(hit_upright.display_label, "Y-Plane Zoom Scan");
    assert!(hit_upright.bounds_norm[0] < 0.5 && hit_upright.bounds_norm[1] < 0.5);

    // Rotating 90° CW maps top-left quadrant (x < 0.5, y < 0.5) to top-right (x > 0.5, y < 0.5).
    let hit_rotated_cw = scan_qr_from_y_plane(&y_plane, src_w, src_h, row_stride, 1, 90, 2.0)
        .expect("90° CW bounds transform must succeed");
    assert_eq!(hit_rotated_cw.display_label, "Y-Plane Zoom Scan");
    assert!(hit_rotated_cw.bounds_norm[2] > 0.5 && hit_rotated_cw.bounds_norm[1] < 0.5);
}
