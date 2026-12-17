//! Shareable visual Film Sim Recipe QR Card PNG renderer (`Obsidian` & `GalleryWhite`).
//!
//! Renders a museum-grade `1080×1350` 4:5 portrait card combining an optional sample photo
//! preview (or graded film-stock swatch), SDF vector typography (name, stock code, key creative
//! parameters), a razor-sharp integer-scaled quiet-zone QR code, and an embedded Adobe XMP
//! recipe `iTXt` chunk so recipients can import the Film Sim either by pointing Filmic's live
//! viewfinder at the QR code or importing the card image directly.

use img_codecs::{PhotoMetadataPayloads, Rgb8Image, encode_rgb8_png};
use serde::{Deserialize, Serialize};

use super::{QrMatrix, encode_qr_matrix};
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        exif_xmp::build_recipe_xmp_packet,
        image_ops::decode_upright_rgb_from_encoded_bytes,
        photo_frame::glyphs::{
            TextDrawStyle, draw_filmic_cursive_f_mark, draw_sdf_text, measure_sdf_text_width,
        },
    },
    color_science::OutputColorSpace,
    constants::{PERCENT_SCALE, RGB_CHANNELS},
    pipeline::{RgbBuffer, grading::grade_rgb_cpu_only_into},
    presets::preset_for_stock,
    recipe::{FilmRecipe, sanitize_recipe},
};

const CARD_WIDTH_PX: u32 = 1080;
const CARD_HEIGHT_PX: u32 = 1350;
const CARD_SIDE_MARGIN_PX: u32 = 60;
const CARD_TOP_MARGIN_PX: u32 = 60;
const PHOTO_BOX_WIDTH_PX: u32 = CARD_WIDTH_PX - CARD_SIDE_MARGIN_PX * 2;
const PHOTO_BOX_HEIGHT_PX: u32 = 720;
const PLATE_TOP_Y: u32 = CARD_TOP_MARGIN_PX + PHOTO_BOX_HEIGHT_PX + 48;
const QR_BOX_SIZE_PX: u32 = 340;
const QR_QUIET_ZONE_MODULES: u32 = 4;
const QR_BOX_RIGHT_X: u32 = CARD_WIDTH_PX - CARD_SIDE_MARGIN_PX;
const QR_BOX_LEFT_X: u32 = QR_BOX_RIGHT_X - QR_BOX_SIZE_PX;
const CARD_SIDE_MARGIN_F32: f32 = 60.0;
const PLATE_TOP_F32: f32 = 828.0;
const QR_BOX_LEFT_F32: f32 = 680.0;
const QR_BOX_SIZE_F32: f32 = 340.0;
const FOOTER_Y_F32: f32 = 1192.0;
const TEXT_MAX_WIDTH_PX: f32 = 584.0;
const HAIRLINE_HEIGHT_PX: u32 = 2;
const HAIRLINE_TOP_OFFSET_PX: u32 = 24;

const OBSIDIAN_BG: [u8; RGB_CHANNELS] = [14, 15, 19];
const OBSIDIAN_RULE: [u8; RGB_CHANNELS] = [44, 48, 58];
const OBSIDIAN_TITLE: [u8; RGB_CHANNELS] = [238, 236, 229];
const OBSIDIAN_SUBTITLE: [u8; RGB_CHANNELS] = [156, 160, 168];
const OBSIDIAN_ACCENT: [u8; RGB_CHANNELS] = [212, 155, 53];

const GALLERY_BG: [u8; RGB_CHANNELS] = [250, 248, 243];
const GALLERY_RULE: [u8; RGB_CHANNELS] = [218, 214, 206];
const GALLERY_TITLE: [u8; RGB_CHANNELS] = [22, 23, 27];
const GALLERY_SUBTITLE: [u8; RGB_CHANNELS] = [104, 107, 114];
const GALLERY_ACCENT: [u8; RGB_CHANNELS] = [166, 112, 28];

const QR_LIGHT_BG: [u8; RGB_CHANNELS] = [252, 252, 250];
const QR_DARK_FG: [u8; RGB_CHANNELS] = [12, 13, 16];

const TITLE_CAP_PX: f32 = 34.0;
const TITLE_STROKE_PX: f32 = 1.9;
const TITLE_TRACKING: f32 = 0.10;
const META_CAP_PX: f32 = 19.0;
const META_STROKE_PX: f32 = 1.15;
const META_TRACKING: f32 = 0.12;
const SPEC_CAP_PX: f32 = 17.0;
const SPEC_STROKE_PX: f32 = 1.0;
const SPEC_TRACKING: f32 = 0.09;
const BRAND_CAP_PX: f32 = 16.0;
const BRAND_STROKE_PX: f32 = 1.05;
const BRAND_TRACKING: f32 = 0.18;
const MEDALLION_RADIUS_PX: f32 = 15.0;
const QR_CAPTION_CAP_PX: f32 = 14.0;
const QR_CAPTION_STROKE_PX: f32 = 0.85;
const QR_CAPTION_TRACKING: f32 = 0.14;
const MAX_SPEC_LINES: usize = 5;
const SPEC_LINE_STEP_PX: f32 = 34.0;
const PARAM_ACTIVE_EPS: f32 = 0.005;
const CONTRAST_NEUTRAL: f32 = 1.0;
const SATURATION_NEUTRAL: f32 = 1.0;
const SYNTH_SWATCH_WIDTH: u32 = 240;
const SYNTH_SWATCH_HEIGHT: u32 = 160;
const LABEL_FILMIC_BRAND: &str = "FILMIC";
const LABEL_SCAN_QR: &str = "SCAN WITH FILMIC";

/// Visual palette theme for rendered Film Sim Recipe QR Cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum RecipeQrCardStyle {
    /// Deep darkroom obsidian card with silver-halide typography and warm brass accent.
    #[default]
    Obsidian,
    /// Warm museum-rag white gallery card with ink-black typography and brass accent.
    GalleryWhite,
}

struct CardPalette {
    bg: [u8; RGB_CHANNELS],
    rule: [u8; RGB_CHANNELS],
    title: [u8; RGB_CHANNELS],
    subtitle: [u8; RGB_CHANNELS],
    accent: [u8; RGB_CHANNELS],
}

const fn palette_for_style(style: RecipeQrCardStyle) -> CardPalette {
    match style {
        RecipeQrCardStyle::Obsidian => CardPalette {
            bg: OBSIDIAN_BG,
            rule: OBSIDIAN_RULE,
            title: OBSIDIAN_TITLE,
            subtitle: OBSIDIAN_SUBTITLE,
            accent: OBSIDIAN_ACCENT,
        },
        RecipeQrCardStyle::GalleryWhite => CardPalette {
            bg: GALLERY_BG,
            rule: GALLERY_RULE,
            title: GALLERY_TITLE,
            subtitle: GALLERY_SUBTITLE,
            accent: GALLERY_ACCENT,
        },
    }
}

fn fill_rect(buf: &mut RgbBuffer, x0: u32, y0: u32, w: u32, h: u32, color: [u8; RGB_CHANNELS]) {
    let x1 = x0.saturating_add(w).min(buf.width);
    let y1 = y0.saturating_add(h).min(buf.height);
    let bw = buf.width as usize;
    for y in y0.min(buf.height)..y1 {
        let row = (y as usize) * bw * RGB_CHANNELS;
        for x in x0.min(buf.width)..x1 {
            let idx = row + (x as usize) * RGB_CHANNELS;
            buf.pixels[idx..idx + RGB_CHANNELS].copy_from_slice(&color);
        }
    }
}

// SAFETY-OF-CAST: Bilinear sampling coordinates are clamped inside [0, src_w - 1] × [0, src_h - 1].
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "clamped bilinear coordinates and [0, 255] channel interpolation fit in usize/u8"
)]
fn blit_cover_cropped(
    dst: &mut RgbBuffer,
    src: &RgbBuffer,
    dst_x: u32,
    dst_y: u32,
    dst_w: u32,
    dst_h: u32,
) {
    if src.width == 0 || src.height == 0 || dst_w == 0 || dst_h == 0 {
        return;
    }
    let src_aspect = (src.width as f32) / (src.height as f32);
    let dst_aspect = (dst_w as f32) / (dst_h as f32);
    let (crop_x, crop_y, crop_w, crop_h) = if src_aspect > dst_aspect {
        let cw = (src.height as f32) * dst_aspect;
        (((src.width as f32) - cw) * 0.5, 0.0, cw, src.height as f32)
    } else {
        let ch = (src.width as f32) / dst_aspect;
        (0.0, ((src.height as f32) - ch) * 0.5, src.width as f32, ch)
    };
    let sw = src.width as usize;
    let src_col_max = src.width.saturating_sub(1) as f32;
    let src_row_max = src.height.saturating_sub(1) as f32;
    let dw_stride = dst.width as usize;
    for py in 0..dst_h {
        let v = ((py as f32) + 0.5) / (dst_h as f32);
        let sy = (crop_y + v * crop_h - 0.5).clamp(0.0, src_row_max);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(src.height as usize - 1);
        let fy = sy - (y0 as f32);
        let dst_row = ((dst_y + py) as usize) * dw_stride * RGB_CHANNELS;
        for px in 0..dst_w {
            let u = ((px as f32) + 0.5) / (dst_w as f32);
            let sx = (crop_x + u * crop_w - 0.5).clamp(0.0, src_col_max);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let fx = sx - (x0 as f32);
            let i00 = (y0 * sw + x0) * RGB_CHANNELS;
            let i10 = (y0 * sw + x1) * RGB_CHANNELS;
            let i01 = (y1 * sw + x0) * RGB_CHANNELS;
            let i11 = (y1 * sw + x1) * RGB_CHANNELS;
            let d_idx = dst_row + ((dst_x + px) as usize) * RGB_CHANNELS;
            for ch in 0..RGB_CHANNELS {
                let top = f32::from(src.pixels[i00 + ch]) * (1.0 - fx)
                    + f32::from(src.pixels[i10 + ch]) * fx;
                let bot = f32::from(src.pixels[i01 + ch]) * (1.0 - fx)
                    + f32::from(src.pixels[i11 + ch]) * fx;
                dst.pixels[d_idx + ch] =
                    (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

// SAFETY-OF-CAST: Clamped [0, 255] gradient bytes fit in u8.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "synthetic swatch RGB channels are clamped to [0.0, 255.0]"
)]
fn render_synthetic_graded_swatch(recipe: &FilmRecipe) -> RgbBuffer {
    let total = (SYNTH_SWATCH_WIDTH as usize) * (SYNTH_SWATCH_HEIGHT as usize) * RGB_CHANNELS;
    let mut src = vec![0u8; total];
    for row in 0..SYNTH_SWATCH_HEIGHT {
        let norm_y = (row as f32) / ((SYNTH_SWATCH_HEIGHT - 1) as f32);
        for col in 0..SYNTH_SWATCH_WIDTH {
            let norm_x = (col as f32) / ((SYNTH_SWATCH_WIDTH - 1) as f32);
            // Smooth warm-horizon to cool-sky + sunlit-midtone photographic gradient
            let red = (240.0 * (0.20 + 0.72 * norm_x) * (1.0 - 0.35 * norm_y) + 28.0 * norm_y)
                .clamp(12.0, 245.0);
            let green = (210.0 * (0.24 + 0.58 * norm_x) * (1.0 - 0.22 * norm_y)
                + 46.0 * (1.0 - norm_x))
                .clamp(12.0, 242.0);
            let blue = (225.0 * (0.38 + 0.52 * (1.0 - norm_x)) * (0.45 + 0.55 * (1.0 - norm_y)))
                .clamp(14.0, 244.0);
            let idx = ((row * SYNTH_SWATCH_WIDTH + col) as usize) * RGB_CHANNELS;
            src[idx] = red as u8;
            src[idx + 1] = green as u8;
            src[idx + 2] = blue as u8;
        }
    }
    let mut graded = vec![0u8; total];
    drop(grade_rgb_cpu_only_into(
        &src,
        &mut graded,
        (SYNTH_SWATCH_WIDTH, SYNTH_SWATCH_HEIGHT),
        &recipe.for_live_scope_thumbnail(),
        None,
        recipe.film_stock,
    ));
    RgbBuffer {
        width: SYNTH_SWATCH_WIDTH,
        height: SYNTH_SWATCH_HEIGHT,
        pixels: graded,
    }
}

fn draw_qr_matrix(buf: &mut RgbBuffer, qr: &QrMatrix, box_x: u32, box_y: u32, box_size: u32) {
    fill_rect(buf, box_x, box_y, box_size, box_size, QR_LIGHT_BG);
    let total_modules = qr.width.saturating_add(QR_QUIET_ZONE_MODULES * 2);
    if total_modules == 0 {
        return;
    }
    let module_px = (box_size / total_modules).max(1);
    let drawn_span = module_px * total_modules;
    let offset_x =
        box_x + box_size.saturating_sub(drawn_span) / 2 + QR_QUIET_ZONE_MODULES * module_px;
    let offset_y =
        box_y + box_size.saturating_sub(drawn_span) / 2 + QR_QUIET_ZONE_MODULES * module_px;
    let w = qr.width as usize;
    for my in 0..qr.width {
        for mx in 0..qr.width {
            let idx = (my as usize) * w + (mx as usize);
            if qr.modules.get(idx).copied().unwrap_or(0) != 0 {
                fill_rect(
                    buf,
                    offset_x + mx * module_px,
                    offset_y + my * module_px,
                    module_px,
                    module_px,
                    QR_DARK_FG,
                );
            }
        }
    }
}

fn fit_single_line_text(raw: &str, max_width_px: f32, cap_px: f32, tracking: f32) -> String {
    let cleaned = raw.trim().to_ascii_uppercase();
    if measure_sdf_text_width(&cleaned, cap_px, tracking) <= max_width_px {
        return cleaned;
    }
    let mut chars: Vec<char> = cleaned.chars().collect();
    while chars.len() > 2 {
        chars.pop();
        let candidate: String = chars.iter().collect::<String>() + ".";
        if measure_sdf_text_width(&candidate, cap_px, tracking) <= max_width_px {
            return candidate;
        }
    }
    chars.into_iter().collect()
}

fn build_recipe_spec_lines(recipe: &FilmRecipe) -> Vec<String> {
    let mut lines = Vec::with_capacity(MAX_SPEC_LINES);
    if (recipe.contrast - CONTRAST_NEUTRAL).abs() > PARAM_ACTIVE_EPS
        || (recipe.saturation - SATURATION_NEUTRAL).abs() > PARAM_ACTIVE_EPS
    {
        let con_pct = ((recipe.contrast - CONTRAST_NEUTRAL) * PERCENT_SCALE).round();
        let sat_pct = ((recipe.saturation - SATURATION_NEUTRAL) * PERCENT_SCALE).round();
        lines.push(format!("CONTRAST {con_pct:+.0}% · SAT {sat_pct:+.0}%"));
    }
    if recipe.default_exposure_ev.abs() > PARAM_ACTIVE_EPS || recipe.awb_shift_kelvin.abs() > 1.0 {
        lines.push(format!(
            "EV {:+.1} · WB {:+.0}K",
            recipe.default_exposure_ev, recipe.awb_shift_kelvin
        ));
    }
    if recipe.grain_amount > PARAM_ACTIVE_EPS || recipe.halation_amount > PARAM_ACTIVE_EPS {
        let g = (recipe.grain_amount * PERCENT_SCALE).round();
        let h = (recipe.halation_amount * PERCENT_SCALE).round();
        lines.push(format!("GRAIN {g:.0}% · HALATION {h:.0}%"));
    }
    if recipe.vignette_amount > PARAM_ACTIVE_EPS || recipe.optical_mist_strength > PARAM_ACTIVE_EPS
    {
        let v = (recipe.vignette_amount * PERCENT_SCALE).round();
        let m = (recipe.optical_mist_strength * PERCENT_SCALE).round();
        lines.push(format!("VIGNETTE {v:.0}% · MIST {m:.0}%"));
    }
    if lines.len() < MAX_SPEC_LINES && recipe.clarity.abs() > PARAM_ACTIVE_EPS {
        let c = (recipe.clarity * PERCENT_SCALE).round();
        lines.push(format!("CLARITY {c:+.0}%"));
    }
    if lines.is_empty() {
        lines.push("CALIBRATED FILM EMULSION".to_owned());
    }
    lines.truncate(MAX_SPEC_LINES);
    lines
}

fn draw_recipe_metadata_plate(canvas: &mut RgbBuffer, clean: &FilmRecipe, palette: &CardPalette) {
    let stock_preset = clean.film_stock.map(preset_for_stock);
    let raw_title = if clean.name.trim().is_empty() {
        stock_preset
            .as_ref()
            .map_or("CUSTOM FILM SIM", |p| p.name.as_str())
    } else {
        clean.name.trim()
    };
    let fitted_title =
        fit_single_line_text(raw_title, TEXT_MAX_WIDTH_PX, TITLE_CAP_PX, TITLE_TRACKING);
    let left_x = CARD_SIDE_MARGIN_F32;
    let plate_y = PLATE_TOP_F32;

    draw_sdf_text(
        canvas,
        &fitted_title,
        left_x,
        plate_y + 4.0,
        TextDrawStyle {
            cap_height_px: TITLE_CAP_PX,
            stroke_radius_px: TITLE_STROKE_PX,
            tracking_em: TITLE_TRACKING,
            color: palette.title,
            opacity: 1.0,
        },
    );

    let meta_line = match &stock_preset {
        Some(preset) => format!(
            "{} · ISO {} · {}",
            preset.code,
            preset.iso_native,
            clean.tonemap_mode.label().to_ascii_uppercase()
        ),
        None => format!(
            "CUSTOM · {}",
            clean.tonemap_mode.label().to_ascii_uppercase()
        ),
    };
    let fitted_meta =
        fit_single_line_text(&meta_line, TEXT_MAX_WIDTH_PX, META_CAP_PX, META_TRACKING);
    draw_sdf_text(
        canvas,
        &fitted_meta,
        left_x,
        plate_y + 58.0,
        TextDrawStyle {
            cap_height_px: META_CAP_PX,
            stroke_radius_px: META_STROKE_PX,
            tracking_em: META_TRACKING,
            color: palette.accent,
            opacity: 1.0,
        },
    );

    for (idx, line) in build_recipe_spec_lines(clean).iter().enumerate() {
        let fitted = fit_single_line_text(line, TEXT_MAX_WIDTH_PX, SPEC_CAP_PX, SPEC_TRACKING);
        let row_f32 = f32::from(u8::try_from(idx).unwrap_or(0));
        let y_pos = plate_y + 110.0 + row_f32 * SPEC_LINE_STEP_PX;
        draw_sdf_text(
            canvas,
            &fitted,
            left_x,
            y_pos,
            TextDrawStyle {
                cap_height_px: SPEC_CAP_PX,
                stroke_radius_px: SPEC_STROKE_PX,
                tracking_em: SPEC_TRACKING,
                color: palette.subtitle,
                opacity: 1.0,
            },
        );
    }
}

fn draw_card_footer(canvas: &mut RgbBuffer, palette: &CardPalette) {
    let left_x = CARD_SIDE_MARGIN_F32;
    let footer_y = FOOTER_Y_F32;
    draw_filmic_cursive_f_mark(
        canvas,
        left_x + MEDALLION_RADIUS_PX,
        footer_y + BRAND_CAP_PX * 0.5,
        MEDALLION_RADIUS_PX,
        palette.accent,
        1.0,
    );
    draw_sdf_text(
        canvas,
        LABEL_FILMIC_BRAND,
        left_x + MEDALLION_RADIUS_PX * 2.0 + 14.0,
        footer_y,
        TextDrawStyle {
            cap_height_px: BRAND_CAP_PX,
            stroke_radius_px: BRAND_STROKE_PX,
            tracking_em: BRAND_TRACKING,
            color: palette.title,
            opacity: 0.9,
        },
    );

    let qr_caption_w =
        measure_sdf_text_width(LABEL_SCAN_QR, QR_CAPTION_CAP_PX, QR_CAPTION_TRACKING);
    let qr_caption_x = QR_BOX_LEFT_F32 + (QR_BOX_SIZE_F32 - qr_caption_w) * 0.5;
    draw_sdf_text(
        canvas,
        LABEL_SCAN_QR,
        qr_caption_x,
        footer_y + 2.0,
        TextDrawStyle {
            cap_height_px: QR_CAPTION_CAP_PX,
            stroke_radius_px: QR_CAPTION_STROKE_PX,
            tracking_em: QR_CAPTION_TRACKING,
            color: palette.subtitle,
            opacity: 0.85,
        },
    );
}

/// Renders a shareable `1080×1350` PNG Film Sim Recipe Card containing a sample photo preview
/// (or synthesized graded swatch), SDF typography, scannable QR code encoding `share_url`, and
/// embedded Filmic XMP recipe metadata (`iTXt`).
///
/// # Errors
///
/// Returns [`CaptureError`] if QR encoding, optional sample photo decoding, or PNG encoding fails.
pub fn render_recipe_qr_card_png(
    recipe: &FilmRecipe,
    sample_photo_bytes: Option<&[u8]>,
    share_url: &str,
    style: RecipeQrCardStyle,
) -> Result<Vec<u8>, CaptureError> {
    let clean = sanitize_recipe(recipe.extract_film_sim());
    let qr = encode_qr_matrix(share_url)
        .map_err(|msg| CaptureError::new(CaptureErrorKind::InvalidInput, msg))?;
    let palette = palette_for_style(style);

    let mut canvas = RgbBuffer {
        width: CARD_WIDTH_PX,
        height: CARD_HEIGHT_PX,
        pixels: vec![0u8; (CARD_WIDTH_PX as usize) * (CARD_HEIGHT_PX as usize) * RGB_CHANNELS],
    };
    fill_rect(&mut canvas, 0, 0, CARD_WIDTH_PX, CARD_HEIGHT_PX, palette.bg);

    let sample_rgb = match sample_photo_bytes.filter(|b| !b.is_empty()) {
        Some(bytes) => match decode_upright_rgb_from_encoded_bytes(bytes) {
            Ok(img) => img,
            Err(err) => {
                log::warn!("Recipe QR card sample photo decode fell back to swatch: {err}");
                render_synthetic_graded_swatch(&clean)
            }
        },
        None => render_synthetic_graded_swatch(&clean),
    };
    blit_cover_cropped(
        &mut canvas,
        &sample_rgb,
        CARD_SIDE_MARGIN_PX,
        CARD_TOP_MARGIN_PX,
        PHOTO_BOX_WIDTH_PX,
        PHOTO_BOX_HEIGHT_PX,
    );

    fill_rect(
        &mut canvas,
        CARD_SIDE_MARGIN_PX,
        CARD_TOP_MARGIN_PX + PHOTO_BOX_HEIGHT_PX + HAIRLINE_TOP_OFFSET_PX,
        PHOTO_BOX_WIDTH_PX,
        HAIRLINE_HEIGHT_PX,
        palette.rule,
    );
    draw_qr_matrix(&mut canvas, &qr, QR_BOX_LEFT_X, PLATE_TOP_Y, QR_BOX_SIZE_PX);
    draw_recipe_metadata_plate(&mut canvas, &clean, &palette);
    draw_card_footer(&mut canvas, &palette);

    let xmp_str = build_recipe_xmp_packet(&clean, clean.film_stock)?;
    let metadata = PhotoMetadataPayloads {
        exif_tiff: None,
        xmp_packet: Some(xmp_str.as_bytes()),
        icc_profile: None,
    };
    encode_rgb8_png(
        Rgb8Image {
            width: canvas.width,
            height: canvas.height,
            pixels: &canvas.pixels,
        },
        OutputColorSpace::Srgb.into(),
        &metadata,
    )
    .map_err(|err| CaptureError::new(CaptureErrorKind::Encode, err.to_string()))
}
