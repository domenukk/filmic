//! Unit tests for photo frame rendering, SDF typography imprinting, KS-1870 rebates, and 12MP–48MP scaling.

use super::*;
use crate::{constants::RGB_CHANNELS, pipeline::RgbBuffer};

const TEST_CAP_HEIGHT_PX: f32 = 24.0;
const TEST_STROKE_RADIUS_PX: f32 = 1.4;
const TEST_TRACKING_EM: f32 = 0.14;

fn sample_rgb_image(width: u32, height: u32) -> RgbBuffer {
    let mut pixels = vec![0_u8; (width as usize) * (height as usize) * RGB_CHANNELS];
    for (idx, chunk) in pixels
        .as_chunks_mut::<RGB_CHANNELS>()
        .0
        .iter_mut()
        .enumerate()
    {
        let v = 40_u8.saturating_add(u8::try_from(idx % 160).unwrap_or(0));
        *chunk = [v, 90, 140];
    }
    RgbBuffer {
        width,
        height,
        pixels,
    }
}

fn sample_spec(style: PhotoFrameStyle) -> PhotoFrameSpec {
    PhotoFrameSpec {
        style,
        film_simulation: "Chrome 64".to_string(),
        stock_code: "CH-64".to_string(),
        focal_length_mm: 24.0,
        aperture_f_number: 1.8,
        shutter_speed_s: 1.0 / 125.0,
        iso: 64,
        caption_label: "2026-11-05 · 1A".to_string(),
        show_film_simulation: true,
        show_exposure_metadata: true,
        show_caption_label: true,
    }
}

#[test]
fn exposure_line_preserves_lowercase_si_units_while_title_stays_uppercase() {
    let spec = sample_spec(PhotoFrameStyle::GalleryWhite);
    assert_eq!(spec.formatted_title(), "CHROME 64");
    assert_eq!(
        spec.formatted_exposure_line(),
        "24mm · f/1.8 · 1/125s · ISO 64 · 2026-11-05 · 1A"
    );

    let custom_zoom = PhotoFrameSpec {
        caption_label: "tokyo · 50mm · 2x".to_string(),
        show_exposure_metadata: false,
        ..spec
    };
    assert_eq!(custom_zoom.formatted_exposure_line(), "TOKYO · 50mm · 2x");

    // Hundredths aperture precision (`B10`): preserve non-zero hundredths (`f/1.68`, `f/1.05`)
    // instead of blindly rounding `1.68` to `1.7`, while formatting tenths cleanly (`f/2.8`, `f/2.0`, `f/1.8`).
    assert_eq!(format_frame_aperture(1.68), "f/1.68");
    assert_eq!(format_frame_aperture(1.05), "f/1.05");
    assert_eq!(format_frame_aperture(2.80), "f/2.8");
    assert_eq!(format_frame_aperture(2.00), "f/2.0");
    assert_eq!(format_frame_aperture(1.80), "f/1.8");
    let f168_spec = PhotoFrameSpec {
        aperture_f_number: 1.68,
        ..sample_spec(PhotoFrameStyle::GalleryWhite)
    };
    assert_eq!(
        f168_spec.formatted_exposure_line(),
        "24mm · f/1.68 · 1/125s · ISO 64 · 2026-11-05 · 1A"
    );
}

#[test]
fn lowercase_si_glyphs_m_s_f_x_rasterize_cleanly_and_differ_from_caps() {
    for ch in ["m", "s", "f", "x"] {
        let width = glyphs::measure_sdf_text_width(ch, TEST_CAP_HEIGHT_PX, TEST_TRACKING_EM);
        assert!(width > 6.0, "expected positive width for '{ch}'");
        let mut buf = RgbBuffer {
            width: 48,
            height: 48,
            pixels: vec![0_u8; 48 * 48 * RGB_CHANNELS],
        };
        glyphs::draw_sdf_text(
            &mut buf,
            ch,
            8.0,
            8.0,
            glyphs::TextDrawStyle {
                cap_height_px: TEST_CAP_HEIGHT_PX,
                stroke_radius_px: TEST_STROKE_RADIUS_PX,
                tracking_em: TEST_TRACKING_EM,
                color: [255, 255, 255],
                opacity: 1.0,
            },
        );
        let lit_px = buf
            .pixels
            .as_chunks::<RGB_CHANNELS>()
            .0
            .iter()
            .filter(|&&[r, _, _]| r > 32)
            .count();
        assert!(lit_px > 8, "expected visible ink for lowercase '{ch}'");
    }

    // Lowercase 'm' sits at x-height (y >= 0.36 * cap), so cap-top rows must remain unlit.
    let mut lower_m_buf = RgbBuffer {
        width: 48,
        height: 48,
        pixels: vec![0_u8; 48 * 48 * RGB_CHANNELS],
    };
    glyphs::draw_sdf_text(
        &mut lower_m_buf,
        "m",
        8.0,
        8.0,
        glyphs::TextDrawStyle {
            cap_height_px: TEST_CAP_HEIGHT_PX,
            stroke_radius_px: 1.0,
            tracking_em: TEST_TRACKING_EM,
            color: [255, 255, 255],
            opacity: 1.0,
        },
    );
    let top_ascender_slice = &lower_m_buf.pixels[8 * 48 * RGB_CHANNELS..12 * 48 * RGB_CHANNELS];
    assert!(
        top_ascender_slice.iter().all(|&c| c == 0),
        "lowercase 'm' must stay below x-height and leave cap-top ascender band empty"
    );
}

#[test]
fn linear_light_blend_preserves_optical_brightness_on_dark_mats() {
    let mut buf = RgbBuffer {
        width: 4,
        height: 4,
        pixels: vec![0_u8; 4 * 4 * RGB_CHANNELS],
    };
    glyphs::blend_pixel(&mut buf, 1, 1, [255, 255, 255], 0.5);
    let blended = buf.pixels[(4 + 1) * RGB_CHANNELS];
    // 50% linear luminance corresponds to sRGB ~188 (significantly brighter than naive gamma 128).
    assert!(
        (184..=192).contains(&blended),
        "expected linear-light 50% blend near sRGB 188, got {blended}"
    );
}

#[test]
fn rebate_imprints_never_duplicate_caption_and_gate_code_stamp_on_sim_and_overlap() {
    let spec = sample_spec(PhotoFrameStyle::FilmRebate35mm);
    let (top, bottom) = spec.split_rebate_caption();
    assert_eq!(top.as_deref(), Some("1A"));
    assert_eq!(bottom.as_deref(), Some("2026-11-05"));

    // When show_film_simulation is false, top-right stock code stamp must NOT be drawn.
    let src = sample_rgb_image(480, 320);
    let hidden_sim_spec = PhotoFrameSpec {
        show_film_simulation: false,
        caption_label: String::new(),
        show_caption_label: false,
        ..spec
    };
    let hidden_rebate = render_photo_frame(&src, &hidden_sim_spec).unwrap();
    let row_bytes = (hidden_rebate.width as usize) * RGB_CHANNELS;
    // Top text band sits around y = 0.64 * band_h (rows 19..30 for band_h = 34).
    let top_text_band = &hidden_rebate.pixels[19 * row_bytes..31 * row_bytes];
    let amber_top_px = top_text_band
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .filter(|&&[r, g, b]| r > 120 && g > 70 && b < 80)
        .count();
    assert_eq!(
        amber_top_px, 0,
        "expected zero top-edge amber code_stamp pixels when show_film_simulation is false"
    );
}

#[test]
fn high_res_12mp_hairline_scales_without_corner_double_blend_and_rebate_has_8_to_9_holes() {
    // 3000x2000 (6MP, short_edge = 2000 -> hairline = round(2.4) = 2px; 3600x2400 -> round(2.88) = 3px).
    let hi_src = RgbBuffer {
        width: 3000,
        height: 2000,
        pixels: vec![120_u8; 3000 * 2000 * RGB_CHANNELS],
    };
    let gallery = render_photo_frame(
        &hi_src,
        &PhotoFrameSpec {
            style: PhotoFrameStyle::GalleryWhite,
            show_film_simulation: false,
            show_exposure_metadata: false,
            show_caption_label: false,
            ..PhotoFrameSpec::default()
        },
    )
    .unwrap();
    // Margin side = round(2000 * 0.045) = 90, hairline thickness = round(2000 * 0.0012) = 2px at rows/cols 88..90.
    // Verify top-left corner pixel (88, 88) has the exact same RGB as non-corner top edge pixel (500, 88).
    let corner_idx = ((88 * gallery.width + 88) as usize) * RGB_CHANNELS;
    let edge_idx = ((88 * gallery.width + 500) as usize) * RGB_CHANNELS;
    assert_eq!(
        &gallery.pixels[corner_idx..corner_idx + RGB_CHANNELS],
        &gallery.pixels[edge_idx..edge_idx + RGB_CHANNELS],
        "hairline corner must not be double-blended compared to straight edge"
    );
    assert_ne!(
        &gallery.pixels[edge_idx..edge_idx + RGB_CHANNELS],
        &[250, 248, 243],
        "expected 2px scaled hairline at y=88 on 2000px short-edge print"
    );

    // Count KS-1870 sprocket holes across a 35mm rebate scanline and verify warm #EAE8E1 tone + breathing gap.
    let rebate_src = RgbBuffer {
        width: 900,
        height: 600,
        pixels: vec![80_u8; 900 * 600 * RGB_CHANNELS],
    };
    let rebate =
        render_photo_frame(&rebate_src, &sample_spec(PhotoFrameStyle::FilmRebate35mm)).unwrap();
    // band_h = round(600 * 0.105) = 63; sprocket center y ≈ round(63 * 0.28) = 17; breathing gap y = 34 (`0.54 * 63`).
    let w = rebate.width as usize;
    let sprocket_scan = &rebate.pixels[17 * w * RGB_CHANNELS..18 * w * RGB_CHANNELS];
    let mut holes = 0_usize;
    let mut in_hole = false;
    for &[r, g, b] in sprocket_scan.as_chunks::<RGB_CHANNELS>().0 {
        let bright = r > 200 && g > 200 && b > 190;
        if bright && !in_hole {
            holes += 1;
            in_hole = true;
            assert!(r <= 236 && b <= 228, "sprocket tone must be warm #EAE8E1");
        } else if !bright {
            in_hole = false;
        }
    }
    assert!(
        (8..=10).contains(&holes),
        "expected ~8-9 KS-1870 perforations across frame, got {holes}"
    );
    let gap_scan = &rebate.pixels[34 * w * RGB_CHANNELS..35 * w * RGB_CHANNELS];
    assert!(
        gap_scan
            .as_chunks::<RGB_CHANNELS>()
            .0
            .iter()
            .all(|&px| px == [8, 8, 10]),
        "expected clean vertical breathing gap between sprocket row and amber edge-code text"
    );
}

#[test]
fn none_style_returns_identical_dimensions_and_pixels() {
    let src = sample_rgb_image(320, 240);
    let out = render_photo_frame(&src, &sample_spec(PhotoFrameStyle::None)).unwrap();
    assert_eq!(out.width, 320);
    assert_eq!(out.height, 240);
    assert_eq!(out.pixels, src.pixels);
}

#[test]
fn gallery_white_adds_white_border_and_renders_dark_caption_ink() {
    let src = sample_rgb_image(480, 360);
    let out = render_photo_frame(&src, &sample_spec(PhotoFrameStyle::GalleryWhite)).unwrap();
    assert!(out.width > src.width);
    assert!(out.height > src.height);
    assert_eq!(&out.pixels[0..3], &[250, 248, 243]);
    let bottom_start_row = (out.height - 34) as usize;
    let row_bytes = (out.width as usize) * RGB_CHANNELS;
    let bottom_slice = &out.pixels[bottom_start_row * row_bytes..];
    let dark_ink_pixels = bottom_slice
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .filter(|&&[r, g, b]| r < 120 && g < 120 && b < 120)
        .count();
    assert!(
        dark_ink_pixels > 40,
        "expected SDF text ink in GalleryWhite bottom band, got {dark_ink_pixels}"
    );
}

#[test]
fn obsidian_matte_instant_and_film_rebate_styles_render_distinct_borders() {
    let src = sample_rgb_image(400, 300);
    let obsidian = render_photo_frame(&src, &sample_spec(PhotoFrameStyle::ObsidianMatte)).unwrap();
    assert_eq!(&obsidian.pixels[0..3], &[14, 14, 16]);

    let instant = render_photo_frame(&src, &sample_spec(PhotoFrameStyle::InstantCaption)).unwrap();
    assert!(instant.height > obsidian.height);
    assert_eq!(&instant.pixels[0..3], &[250, 248, 243]);

    let rebate = render_photo_frame(&src, &sample_spec(PhotoFrameStyle::FilmRebate35mm)).unwrap();
    assert_eq!(&rebate.pixels[0..3], &[8, 8, 10]);
    let top_rows_bytes = 30 * (rebate.width as usize) * RGB_CHANNELS;
    let top_slice = &rebate.pixels[..top_rows_bytes];
    let sprocket_px = top_slice
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .filter(|&&[r, g, b]| r > 220 && g > 220 && b > 210)
        .count();
    let amber_px = top_slice
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .filter(|&&[r, g, b]| r > 180 && g > 110 && b < 90)
        .count();
    assert!(sprocket_px > 50, "expected 35mm sprocket perforations");
    assert!(amber_px > 20, "expected amber latent edge markings");
}

#[test]
fn slug_roundtrip_and_shutter_formatting() {
    for style in [
        PhotoFrameStyle::None,
        PhotoFrameStyle::GalleryWhite,
        PhotoFrameStyle::ObsidianMatte,
        PhotoFrameStyle::InstantCaption,
        PhotoFrameStyle::FilmRebate35mm,
    ] {
        assert_eq!(PhotoFrameStyle::parse_slug(style.slug()).unwrap(), style);
    }
    assert!(PhotoFrameStyle::parse_slug("bogus-style").is_err());
    assert_eq!(format_frame_shutter_speed(1.0 / 250.0), "1/250s");
    assert_eq!(format_frame_shutter_speed(0.5), "0.5s");
    assert_eq!(format_frame_shutter_speed(2.0), "2s");
}

#[test]
fn sdf_glyph_table_renders_camera_symbols_degree_percent_and_infinity() {
    for symbol in ["°", "%", "∞", ",", "_", "'", "\"", "‘", "’", "“", "”"] {
        let measured_width = glyphs::measure_sdf_text_width(symbol, 16.0, 0.14);
        assert!(
            measured_width > 4.0,
            "expected positive measured width for '{symbol}', got {measured_width}"
        );
        let mut buf = RgbBuffer {
            width: 48,
            height: 32,
            pixels: vec![0_u8; 48 * 32 * RGB_CHANNELS],
        };
        glyphs::draw_sdf_text(
            &mut buf,
            symbol,
            6.0,
            6.0,
            glyphs::TextDrawStyle {
                cap_height_px: 16.0,
                stroke_radius_px: 1.2,
                tracking_em: 0.14,
                color: [255, 255, 255],
                opacity: 1.0,
            },
        );
        let lit_pixels = buf
            .pixels
            .as_chunks::<RGB_CHANNELS>()
            .0
            .iter()
            .filter(|&&[r, g, b]| r > 32 || g > 32 || b > 32)
            .count();
        assert!(
            lit_pixels > 4,
            "expected SDF glyph '{symbol}' to rasterize visible ink pixels, got {lit_pixels}"
        );
    }
}

#[test]
fn sdf_comma_descender_remains_unclipped_at_large_cap_heights() {
    const BUF_W: u32 = 64;
    const BUF_H: u32 = 112;
    const DESCENDER_START_ROW: usize = 95;
    let mut buf = RgbBuffer {
        width: BUF_W,
        height: BUF_H,
        pixels: vec![0_u8; (BUF_W as usize) * (BUF_H as usize) * RGB_CHANNELS],
    };
    glyphs::draw_sdf_text(
        &mut buf,
        ",",
        6.0,
        6.0,
        glyphs::TextDrawStyle {
            cap_height_px: 80.0,
            stroke_radius_px: 1.0,
            tracking_em: 0.14,
            color: [255, 255, 255],
            opacity: 1.0,
        },
    );
    let row_stride = (BUF_W as usize) * RGB_CHANNELS;
    let tail_lit_pixels = buf.pixels[DESCENDER_START_ROW * row_stride..]
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .filter(|&&[r, g, b]| r > 32 || g > 32 || b > 32)
        .count();
    assert!(
        tail_lit_pixels > 0,
        "expected comma descender tip at y=95.6 to rasterize unclipped ink below row {DESCENDER_START_ROW}"
    );
}

#[test]
fn narrow_thumbnail_stacked_and_single_item_gallery_captions_fit_within_margins() {
    let tiny = sample_rgb_image(64, 64);
    for style in [
        PhotoFrameStyle::GalleryWhite,
        PhotoFrameStyle::ObsidianMatte,
    ] {
        let framed = render_photo_frame(&tiny, &sample_spec(style)).unwrap();
        assert!(framed.width > 64 && framed.height > 64);

        // Also verify width fitting when title is hidden (only long exposure line present).
        let exp_only = PhotoFrameSpec {
            show_film_simulation: false,
            ..sample_spec(style)
        };
        let framed_exp_only = render_photo_frame(&tiny, &exp_only).unwrap();
        // Rightmost outer margin pixel in the bottom band must remain untouched background color.
        let bg = if style == PhotoFrameStyle::GalleryWhite {
            [250, 248, 243]
        } else {
            [14, 14, 16]
        };
        let last_col = framed_exp_only.width - 1;
        for y in (framed_exp_only.height - 14)..framed_exp_only.height {
            let idx = ((y * framed_exp_only.width + last_col) as usize) * RGB_CHANNELS;
            assert_eq!(
                &framed_exp_only.pixels[idx..idx + RGB_CHANNELS],
                &bg,
                "exposure-only caption must fit inside right photo window edge without overflowing outer mat"
            );
        }
    }
}

#[test]
fn film_rebate_35mm_renders_orange_or_monochrome_filmic_mark_in_bottom_right() {
    let src = sample_rgb_image(480, 320);

    let mut color_spec = sample_spec(PhotoFrameStyle::FilmRebate35mm);
    color_spec.stock_code = "CD-200".to_owned();
    let color_rebate = render_photo_frame(&src, &color_spec).unwrap();

    let mut mono_spec = sample_spec(PhotoFrameStyle::FilmRebate35mm);
    mono_spec.stock_code = "IS-400".to_owned();
    let mono_rebate = render_photo_frame(&src, &mono_spec).unwrap();

    let count_region_pixels = |img: &RgbBuffer, predicate: fn([u8; 3]) -> bool| -> usize {
        let w = img.width as usize;
        let h = img.height as usize;
        let mut hits = 0usize;
        for y in (h - 28)..h {
            for x in (w * 2 / 3)..w {
                let idx = (y * w + x) * RGB_CHANNELS;
                let px = [img.pixels[idx], img.pixels[idx + 1], img.pixels[idx + 2]];
                if predicate(px) {
                    hits += 1;
                }
            }
        }
        hits
    };

    let orange_hits = count_region_pixels(&color_rebate, |[r, g, b]| {
        r > 190 && (70..=140).contains(&g) && b < 60
    });
    let cursive_f_white_hits =
        count_region_pixels(&color_rebate, |[r, g, b]| r > 210 && g > 190 && b > 170);
    assert!(
        orange_hits >= 10,
        "expected orange (#E85C22) (ƒ) FILMIC medallion in bottom-right color rebate, got {orange_hits}"
    );
    assert!(
        cursive_f_white_hits >= 4,
        "expected crisp white cursive ƒ stroke pixels inside orange medallion, got {cursive_f_white_hits}"
    );

    let mono_orange_hits = count_region_pixels(&mono_rebate, |[r, g, b]| {
        r > 190 && (70..=140).contains(&g) && b < 60
    });
    let mono_silver_hits = count_region_pixels(&mono_rebate, |[r, g, b]| {
        r > 170 && g > 170 && b > 165 && r.abs_diff(b) <= 16
    });
    assert_eq!(
        mono_orange_hits, 0,
        "monochrome stock rebate must not paint orange medallion"
    );
    assert!(
        mono_silver_hits >= 12,
        "expected silver/white monochrome (ƒ) FILMIC mark on IS-400 rebate, got {mono_silver_hits}"
    );

    // GalleryWhite renders a subtle gray cursive ƒ mark at the bottom-right of the caption row.
    let gallery_spec = sample_spec(PhotoFrameStyle::GalleryWhite);
    let gallery_framed = render_photo_frame(&src, &gallery_spec).unwrap();
    let gw = gallery_framed.width as usize;
    let gh = gallery_framed.height as usize;
    let right_margin = 22_usize; // (480 * 0.045).round() = 22
    let right_x = gw - right_margin;
    let mut gray_f_hits = 0usize;
    for y in (gh - 34)..(gh - 6) {
        for x in (right_x - 14)..right_x {
            let idx = (y * gw + x) * RGB_CHANNELS;
            let [r, g, b] = [
                gallery_framed.pixels[idx],
                gallery_framed.pixels[idx + 1],
                gallery_framed.pixels[idx + 2],
            ];
            if r < 235 && r.abs_diff(g) <= 8 && g.abs_diff(b) <= 10 {
                gray_f_hits += 1;
            }
        }
    }
    assert!(
        gray_f_hits >= 6,
        "expected subtle gray cursive ƒ mark at right_x on GalleryWhite, got {gray_f_hits}"
    );
}
