//! Layout geometry, KS-1870 sprocket perforation rasterization, and parallel image blitting
//! for [`PhotoFrameStyle`] templates.

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use super::{
    CAPTION_SEPARATOR, PhotoFrameSpec, PhotoFrameStyle,
    glyphs::{
        TextDrawStyle, blend_pixel, draw_filmic_cursive_f_mark, draw_sdf_text,
        measure_sdf_text_width, smoothstep01,
    },
};
use crate::{
    capture::error::{CaptureError, CaptureErrorKind},
    color_science::{OutputColorSpace, filmic_hdr::GainMapInnerRect},
    constants::RGB_CHANNELS,
    pipeline::RgbBuffer,
};

#[inline]
fn palette_rgb(srgb: [u8; RGB_CHANNELS], space: OutputColorSpace) -> [u8; RGB_CHANNELS] {
    match space {
        OutputColorSpace::Srgb => srgb,
        OutputColorSpace::DisplayP3 => img_codecs::convert_srgb_u8_to_display_p3_u8(srgb),
    }
}

const GALLERY_BG_RGB: [u8; RGB_CHANNELS] = [250, 248, 243];
const GALLERY_HAIRLINE_RGB: [u8; RGB_CHANNELS] = [222, 219, 211];
const GALLERY_TITLE_RGB: [u8; RGB_CHANNELS] = [24, 24, 27];
const GALLERY_SUBTITLE_RGB: [u8; RGB_CHANNELS] = [108, 110, 116];

const OBSIDIAN_BG_RGB: [u8; RGB_CHANNELS] = [14, 14, 16];
const OBSIDIAN_HAIRLINE_RGB: [u8; RGB_CHANNELS] = [38, 42, 50];
const OBSIDIAN_TITLE_RGB: [u8; RGB_CHANNELS] = [232, 230, 223];
const OBSIDIAN_SUBTITLE_RGB: [u8; RGB_CHANNELS] = [154, 157, 158];
const BRASS_ACCENT_RGB: [u8; RGB_CHANNELS] = [212, 155, 53];

const REBATE_BG_RGB: [u8; RGB_CHANNELS] = [8, 8, 10];
/// Warm neutral unbleached film rebate perforation tone (`#EAE8E1`).
const REBATE_SPROCKET_RGB: [u8; RGB_CHANNELS] = [234, 232, 225];
/// Unified 35mm latent-edge amber-orange (`#E4882A`) shared across all rebate imprints,
/// the `(ƒ)` medallion disc, and the `FILMIC` wordmark so the orange never splits two-tone.
const REBATE_AMBER_IMPRINT_RGB: [u8; RGB_CHANNELS] = [228, 136, 42];
const FILMIC_BADGE_WHITE_RGB: [u8; RGB_CHANNELS] = [248, 246, 241];
const FILMIC_BADGE_MONO_DISC_RGB: [u8; RGB_CHANNELS] = [226, 224, 218];
const FILMIC_BADGE_MONO_GLYPH_RGB: [u8; RGB_CHANNELS] = [12, 12, 14];

const GALLERY_FILMIC_MARK_RADIUS_EM: f32 = 0.64;
const GALLERY_FILMIC_MARK_RIGHT_INSET_R: f32 = 0.64;
const GALLERY_FILMIC_MARK_SPAN_R: f32 = 1.26;
const GALLERY_FILMIC_MARK_GAP_EM: f32 = 0.68;
const GALLERY_FILMIC_MARK_MIN_AVAIL_EM: f32 = 6.0;
const GALLERY_FILMIC_MARK_OPACITY: f32 = 0.80;

const GALLERY_SIDE_PAD_FRAC: f32 = 0.045;
const GALLERY_BOTTOM_PAD_FRAC: f32 = 0.115;
const INSTANT_SIDE_PAD_FRAC: f32 = 0.055;
const INSTANT_BOTTOM_PAD_FRAC: f32 = 0.195;
const REBATE_SIDE_PAD_FRAC: f32 = 0.042;
const REBATE_VERTICAL_PAD_FRAC: f32 = 0.105;
const MIN_BORDER_PX: u32 = 8;

const HAIRLINE_THICKNESS_FRAC: f32 = 0.0012;
const MIN_HAIRLINE_PX: f32 = 1.0;
const HAIRLINE_OPACITY: f32 = 0.85;

const GALLERY_TITLE_CAP_FRAC: f32 = 0.25;
const GALLERY_SUB_CAP_FRAC: f32 = 0.19;
const GALLERY_DOT_RADIUS_FRAC: f32 = 0.18;
const GALLERY_DOT_GAP_EM: f32 = 0.45;
const GALLERY_MIN_TITLE_CAP_PX: f32 = 7.0;
const GALLERY_MIN_SUB_CAP_PX: f32 = 6.0;
const GALLERY_MIN_DOT_RADIUS_PX: f32 = 1.6;
const GALLERY_TITLE_TRACKING: f32 = 0.14;
const GALLERY_SUB_TRACKING: f32 = 0.11;
const GALLERY_ROW_GAP_EM: f32 = 1.4;
const STACKED_LINE_SCALE: f32 = 0.88;
const STACKED_LINE_GAP_EM: f32 = 0.42;

const INSTANT_TITLE_CAP_FRAC: f32 = 0.19;
const INSTANT_SUB_CAP_FRAC: f32 = 0.125;
const INSTANT_MIN_TITLE_CAP_PX: f32 = 8.0;
const INSTANT_MIN_SUB_CAP_PX: f32 = 6.0;
const INSTANT_TITLE_TRACKING: f32 = 0.16;
const INSTANT_SUB_TRACKING: f32 = 0.12;
const INSTANT_MAX_TEXT_WIDTH_FRAC: f32 = 0.94;
const INSTANT_LINE_GAP_TITLE_EM: f32 = 0.52;
const INSTANT_LINE_GAP_SUB_EM: f32 = 0.60;
const OPTICAL_CHIN_CENTER_BIAS: f32 = 0.49;

/// KS-1870 perforation geometry (~8.5 holes across the 36mm image gate, `1.98 / 2.79 ≈ 0.70` aspect).
const REBATE_HOLE_HEIGHT_FRAC: f32 = 0.34;
const REBATE_MIN_HOLE_HEIGHT_PX: f32 = 3.5;
const REBATE_HOLE_ASPECT: f32 = 0.70;
const REBATE_HOLES_PER_IMAGE_WIDTH: f32 = 8.5;
const REBATE_MIN_PITCH_HOLE_MULT: f32 = 1.65;
const REBATE_EDGE_PAD_HOLE_MULT: f32 = 0.45;
const REBATE_TOP_SPROCKET_Y_FRAC: f32 = 0.11;
const REBATE_BOTTOM_SPROCKET_Y_FRAC: f32 = 0.55;
const REBATE_CAP_FRAC: f32 = 0.20;
const REBATE_MIN_CAP_PX: f32 = 4.5;
const REBATE_TOP_TEXT_Y_FRAC: f32 = 0.64;
const REBATE_BOTTOM_TEXT_Y_FRAC: f32 = 0.16;
const REBATE_BOTTOM_CAP_SCALE: f32 = 0.94;
const REBATE_CODE_CAP_SCALE: f32 = 0.90;
const REBATE_TRACKING: f32 = 0.14;
const REBATE_CODE_MIN_GAP_EM: f32 = 1.8;

const MIN_FITTED_CAP_PX: f32 = 2.2;

#[derive(Debug, Clone, Copy)]
pub(super) struct FrameMargins {
    pub(super) top: u32,
    pub(super) bottom: u32,
    pub(super) left: u32,
    pub(super) right: u32,
    pub(super) bg_rgb: [u8; RGB_CHANNELS],
    pub(super) hairline_rgb: Option<[u8; RGB_CHANNELS]>,
}

// SAFETY-OF-CAST: Clamped border pixel margins fit within u32.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "image dimensions fit in f32 for margin fractions and clamp to non-negative u32"
)]
pub(super) fn compute_margins(
    style: PhotoFrameStyle,
    width: u32,
    height: u32,
    space: OutputColorSpace,
) -> FrameMargins {
    let short_edge = width.min(height) as f32;
    let scaled_px = |frac: f32| ((short_edge * frac).round() as u32).max(MIN_BORDER_PX);
    match style {
        PhotoFrameStyle::None => FrameMargins {
            top: 0,
            bottom: 0,
            left: 0,
            right: 0,
            bg_rgb: palette_rgb(GALLERY_BG_RGB, space),
            hairline_rgb: None,
        },
        PhotoFrameStyle::GalleryWhite => {
            let side = scaled_px(GALLERY_SIDE_PAD_FRAC);
            let bottom = scaled_px(GALLERY_BOTTOM_PAD_FRAC).max(side + MIN_BORDER_PX);
            FrameMargins {
                top: side,
                bottom,
                left: side,
                right: side,
                bg_rgb: palette_rgb(GALLERY_BG_RGB, space),
                hairline_rgb: Some(palette_rgb(GALLERY_HAIRLINE_RGB, space)),
            }
        }
        PhotoFrameStyle::ObsidianMatte => {
            let side = scaled_px(GALLERY_SIDE_PAD_FRAC);
            let bottom = scaled_px(GALLERY_BOTTOM_PAD_FRAC).max(side + MIN_BORDER_PX);
            FrameMargins {
                top: side,
                bottom,
                left: side,
                right: side,
                bg_rgb: palette_rgb(OBSIDIAN_BG_RGB, space),
                hairline_rgb: Some(palette_rgb(OBSIDIAN_HAIRLINE_RGB, space)),
            }
        }
        PhotoFrameStyle::InstantCaption => {
            let side = scaled_px(INSTANT_SIDE_PAD_FRAC);
            let bottom = scaled_px(INSTANT_BOTTOM_PAD_FRAC).max(side * 2);
            FrameMargins {
                top: side,
                bottom,
                left: side,
                right: side,
                bg_rgb: palette_rgb(GALLERY_BG_RGB, space),
                hairline_rgb: Some(palette_rgb(GALLERY_HAIRLINE_RGB, space)),
            }
        }
        PhotoFrameStyle::FilmRebate35mm => {
            let side = scaled_px(REBATE_SIDE_PAD_FRAC);
            let vert = scaled_px(REBATE_VERTICAL_PAD_FRAC).max(MIN_BORDER_PX * 2);
            FrameMargins {
                top: vert,
                bottom: vert,
                left: side,
                right: side,
                bg_rgb: palette_rgb(REBATE_BG_RGB, space),
                hairline_rgb: None,
            }
        }
    }
}

fn blit_photo_and_background(
    image: &RgbBuffer,
    margins: FrameMargins,
) -> Result<RgbBuffer, CaptureError> {
    let out_w = image
        .width
        .checked_add(margins.left)
        .and_then(|w| w.checked_add(margins.right))
        .ok_or_else(|| CaptureError::new(CaptureErrorKind::Develop, "framed width overflow"))?;
    let out_h = image
        .height
        .checked_add(margins.top)
        .and_then(|h| h.checked_add(margins.bottom))
        .ok_or_else(|| CaptureError::new(CaptureErrorKind::Develop, "framed height overflow"))?;
    let total_bytes = (out_w as usize)
        .checked_mul(out_h as usize)
        .and_then(|px| px.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| CaptureError::new(CaptureErrorKind::Develop, "framed buffer overflow"))?;

    let mut pixels = vec![0_u8; total_bytes];
    let out_row_bytes = (out_w as usize) * RGB_CHANNELS;
    let src_row_bytes = (image.width as usize) * RGB_CHANNELS;
    let left_bytes = (margins.left as usize) * RGB_CHANNELS;
    let top_rows = margins.top as usize;
    let img_rows = image.height as usize;

    let fill_row = |(y, dst_row): (usize, &mut [u8])| {
        for chunk in dst_row.as_chunks_mut::<RGB_CHANNELS>().0 {
            *chunk = margins.bg_rgb;
        }
        if y >= top_rows && y < top_rows + img_rows {
            let src_y = y - top_rows;
            let src_start = src_y * src_row_bytes;
            dst_row[left_bytes..left_bytes + src_row_bytes]
                .copy_from_slice(&image.pixels[src_start..src_start + src_row_bytes]);
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    pixels
        .par_chunks_exact_mut(out_row_bytes)
        .enumerate()
        .for_each(fill_row);
    #[cfg(target_arch = "wasm32")]
    pixels
        .chunks_exact_mut(out_row_bytes)
        .enumerate()
        .for_each(fill_row);

    Ok(RgbBuffer {
        width: out_w,
        height: out_h,
        pixels,
    })
}

/// Draws a resolution-proportional inner bevel hairline around the photo window without
/// double-blending the four corner squares.
// SAFETY-OF-CAST: Positive hairline thickness fits in u32.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "clamped positive hairline pixel thickness fits in u32"
)]
fn draw_inner_hairline(
    buf: &mut RgbBuffer,
    margins: FrameMargins,
    img_w: u32,
    img_h: u32,
    rgb: [u8; RGB_CHANNELS],
) {
    let short_edge = img_w.min(img_h) as f32;
    let thickness = ((short_edge * HAIRLINE_THICKNESS_FRAC)
        .round()
        .max(MIN_HAIRLINE_PX)) as u32;

    let x_outer_start = margins.left.saturating_sub(thickness);
    let x_outer_end = (margins.left + img_w + thickness).min(buf.width);
    let y_top_start = margins.top.saturating_sub(thickness);
    let y_top_end = margins.top.min(buf.height);
    let y_bot_start = (margins.top + img_h).min(buf.height);
    let y_bot_end = (margins.top + img_h + thickness).min(buf.height);

    // Top and bottom horizontal spans (including corner squares once).
    for y in y_top_start..y_top_end {
        for x in x_outer_start..x_outer_end {
            blend_pixel(buf, x, y, rgb, HAIRLINE_OPACITY);
        }
    }
    for y in y_bot_start..y_bot_end {
        for x in x_outer_start..x_outer_end {
            blend_pixel(buf, x, y, rgb, HAIRLINE_OPACITY);
        }
    }

    // Left and right vertical spans strictly between top and bottom bands (zero double-blending).
    let x_left_end = margins.left.min(buf.width);
    let x_right_start = (margins.left + img_w).min(buf.width);
    for y in y_top_end..y_bot_start {
        for x in x_outer_start..x_left_end {
            blend_pixel(buf, x, y, rgb, HAIRLINE_OPACITY);
        }
        for x in x_right_start..x_outer_end {
            blend_pixel(buf, x, y, rgb, HAIRLINE_OPACITY);
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "circle coordinates are clamped to buffer bounds"
)]
fn draw_accent_dot(buf: &mut RgbBuffer, cx: f32, cy: f32, radius: f32, rgb: [u8; RGB_CHANNELS]) {
    let outer = radius + 0.5;
    let outer_sq = outer * outer;
    let col_start = (cx - outer - 1.0).floor().clamp(0.0, buf.width as f32) as u32;
    let col_end = (cx + outer + 1.0).ceil().clamp(0.0, buf.width as f32) as u32;
    let row_start = (cy - outer - 1.0).floor().clamp(0.0, buf.height as f32) as u32;
    let row_end = (cy + outer + 1.0).ceil().clamp(0.0, buf.height as f32) as u32;
    for py in row_start..row_end {
        let dy = (py as f32 + 0.5) - cy;
        for px in col_start..col_end {
            let dx = (px as f32 + 0.5) - cx;
            let dist_sq = dx * dx + dy * dy;
            if dist_sq < outer_sq {
                let cov = smoothstep01(outer - dist_sq.sqrt());
                if cov > 0.0 {
                    blend_pixel(buf, px, py, rgb, cov);
                }
            }
        }
    }
}

#[inline]
fn fit_text_cap_to_width(text: &str, desired_cap: f32, tracking: f32, max_w: f32) -> f32 {
    if text.is_empty() || max_w <= 0.0 {
        return desired_cap;
    }
    let measured = measure_sdf_text_width(text, desired_cap, tracking);
    if measured > max_w && measured > 0.0 {
        (desired_cap * (max_w / measured)).max(MIN_FITTED_CAP_PX)
    } else {
        desired_cap
    }
}

#[inline]
fn fit_title_with_dot(title: &str, desired_cap: f32, max_w: f32) -> (f32, f32, f32) {
    if title.is_empty() {
        return (desired_cap, 0.0, 0.0);
    }
    let mut cap = desired_cap;
    let mut dot_r = (cap * GALLERY_DOT_RADIUS_FRAC).max(GALLERY_MIN_DOT_RADIUS_PX);
    let mut dot_adv = dot_r * 2.0 + cap * GALLERY_DOT_GAP_EM;
    let text_w = measure_sdf_text_width(title, cap, GALLERY_TITLE_TRACKING);
    let total_w = dot_adv + text_w;
    if total_w > max_w && total_w > 0.0 {
        cap = (cap * (max_w / total_w)).max(MIN_FITTED_CAP_PX);
        dot_r = (cap * GALLERY_DOT_RADIUS_FRAC).max(GALLERY_MIN_DOT_RADIUS_PX.min(cap * 0.3));
        dot_adv = dot_r * 2.0 + cap * GALLERY_DOT_GAP_EM;
        let rem_w = (max_w - dot_adv).max(1.0);
        cap = fit_text_cap_to_width(title, cap, GALLERY_TITLE_TRACKING, rem_w);
    }
    (cap, dot_r, dot_adv)
}

#[inline]
fn gallery_filmic_mark_metrics(sub_cap: f32, avail_w: f32) -> Option<(f32, f32)> {
    if avail_w < sub_cap * GALLERY_FILMIC_MARK_MIN_AVAIL_EM {
        return None;
    }
    let radius = sub_cap * GALLERY_FILMIC_MARK_RADIUS_EM;
    if radius < 1.6 {
        return None;
    }
    let advance = radius * GALLERY_FILMIC_MARK_SPAN_R + sub_cap * GALLERY_FILMIC_MARK_GAP_EM;
    Some((radius, advance))
}

fn draw_gallery_filmic_f_mark(
    buf: &mut RgbBuffer,
    right_x: f32,
    cap_top_y: f32,
    sub_cap: f32,
    radius: f32,
    subtitle_rgb: [u8; RGB_CHANNELS],
) {
    let cx = right_x - radius * GALLERY_FILMIC_MARK_RIGHT_INSET_R;
    let cy = cap_top_y + sub_cap * 0.50;
    draw_filmic_cursive_f_mark(
        buf,
        cx,
        cy,
        radius,
        subtitle_rgb,
        GALLERY_FILMIC_MARK_OPACITY,
    );
}

#[expect(
    clippy::cast_precision_loss,
    reason = "image dimensions and margin coordinates fit in f32"
)]
fn draw_gallery_or_obsidian_caption(
    buf: &mut RgbBuffer,
    spec: &PhotoFrameSpec,
    margins: FrameMargins,
    img_h: u32,
    title_rgb: [u8; RGB_CHANNELS],
    subtitle_rgb: [u8; RGB_CHANNELS],
    accent_rgb: [u8; RGB_CHANNELS],
) {
    let title = spec.formatted_title();
    let exposure = spec.formatted_exposure_line();
    if title.is_empty() && exposure.is_empty() {
        return;
    }
    let band_top = (margins.top + img_h) as f32;
    let band_h = margins.bottom as f32;
    let left_x = margins.left as f32;
    let right_x = (buf.width.saturating_sub(margins.right)) as f32;
    let avail_w = (right_x - left_x).max(1.0);

    let base_title_cap = (band_h * GALLERY_TITLE_CAP_FRAC).max(GALLERY_MIN_TITLE_CAP_PX);
    let base_sub_cap = (band_h * GALLERY_SUB_CAP_FRAC).max(GALLERY_MIN_SUB_CAP_PX);
    let mark_probe = gallery_filmic_mark_metrics(base_sub_cap, avail_w);
    let exp_fit_w = mark_probe.map_or(avail_w, |(_, adv)| (avail_w - adv).max(1.0));
    let (title_cap, dot_r, dot_advance) = fit_title_with_dot(&title, base_title_cap, avail_w);
    let sub_cap = fit_text_cap_to_width(&exposure, base_sub_cap, GALLERY_SUB_TRACKING, exp_fit_w);
    let mark = gallery_filmic_mark_metrics(sub_cap, avail_w);
    let mark_adv = mark.map_or(0.0, |(_, adv)| adv);

    let title_w = dot_advance + measure_sdf_text_width(&title, title_cap, GALLERY_TITLE_TRACKING);
    let exp_w = measure_sdf_text_width(&exposure, sub_cap, GALLERY_SUB_TRACKING);
    let right_cluster_w = if exposure.is_empty() {
        mark.map_or(0.0, |(r, _)| r * GALLERY_FILMIC_MARK_SPAN_R)
    } else {
        exp_w + mark_adv
    };
    let fits_single_row = title.is_empty()
        || right_cluster_w <= 0.0
        || (title_w + right_cluster_w + title_cap * GALLERY_ROW_GAP_EM <= avail_w);

    if fits_single_row {
        let ref_cap = if title.is_empty() { sub_cap } else { title_cap };
        let baseline_y = band_top + (band_h - ref_cap) * OPTICAL_CHIN_CENTER_BIAS + ref_cap;
        let sub_top_y = baseline_y - sub_cap;
        if !title.is_empty() {
            let title_y = baseline_y - title_cap;
            draw_accent_dot(
                buf,
                left_x + dot_r,
                title_y + title_cap * 0.5,
                dot_r,
                accent_rgb,
            );
            draw_sdf_text(
                buf,
                &title,
                left_x + dot_advance,
                title_y,
                TextDrawStyle {
                    cap_height_px: title_cap,
                    stroke_radius_px: (title_cap * 0.088).max(0.75),
                    tracking_em: GALLERY_TITLE_TRACKING,
                    color: title_rgb,
                    opacity: 0.96,
                },
            );
        }
        if !exposure.is_empty() {
            let exp_x = if title.is_empty() {
                left_x
            } else {
                (right_x - mark_adv - exp_w).max(left_x)
            };
            draw_sdf_text(
                buf,
                &exposure,
                exp_x,
                sub_top_y,
                TextDrawStyle {
                    cap_height_px: sub_cap,
                    stroke_radius_px: (sub_cap * 0.078).max(0.68),
                    tracking_em: GALLERY_SUB_TRACKING,
                    color: subtitle_rgb,
                    opacity: 0.92,
                },
            );
            if let Some((f_radius, adv)) = mark
                && (!title.is_empty() || left_x + exp_w + adv <= right_x)
            {
                draw_gallery_filmic_f_mark(
                    buf,
                    right_x,
                    sub_top_y,
                    sub_cap,
                    f_radius,
                    subtitle_rgb,
                );
            }
        } else if let Some((f_radius, _)) = mark {
            draw_gallery_filmic_f_mark(buf, right_x, sub_top_y, sub_cap, f_radius, subtitle_rgb);
        }
    } else {
        draw_stacked_gallery_caption(
            buf,
            &title,
            &exposure,
            (left_x, band_top, band_h, avail_w),
            (base_title_cap, base_sub_cap),
            [title_rgb, subtitle_rgb, accent_rgb],
        );
    }
}

fn draw_stacked_gallery_caption(
    buf: &mut RgbBuffer,
    title: &str,
    exposure: &str,
    bounds: (f32, f32, f32, f32),
    base_caps: (f32, f32),
    colors: [[u8; RGB_CHANNELS]; 3],
) {
    let [title_rgb, subtitle_rgb, accent_rgb] = colors;
    let (left_x, band_top, band_h, avail_w) = bounds;
    let right_x = left_x + avail_w;
    let (base_title_cap, base_sub_cap) = base_caps;
    let (row1_cap, dot_r, dot_advance) =
        fit_title_with_dot(title, base_title_cap * STACKED_LINE_SCALE, avail_w);
    let stacked_sub_base = base_sub_cap * STACKED_LINE_SCALE;
    let mark_probe = gallery_filmic_mark_metrics(stacked_sub_base, avail_w);
    let exp_fit_w = mark_probe.map_or(avail_w, |(_, adv)| (avail_w - adv).max(1.0));
    let row2_cap =
        fit_text_cap_to_width(exposure, stacked_sub_base, GALLERY_SUB_TRACKING, exp_fit_w);
    let line_gap = row1_cap * STACKED_LINE_GAP_EM;
    let block_h = row1_cap + line_gap + row2_cap;
    let row1_y = band_top + (band_h - block_h).max(0.0) * OPTICAL_CHIN_CENTER_BIAS;
    let row2_y = row1_y + row1_cap + line_gap;

    draw_accent_dot(
        buf,
        left_x + dot_r,
        row1_y + row1_cap * 0.5,
        dot_r,
        accent_rgb,
    );
    draw_sdf_text(
        buf,
        title,
        left_x + dot_advance,
        row1_y,
        TextDrawStyle {
            cap_height_px: row1_cap,
            stroke_radius_px: (row1_cap * 0.085).max(0.72),
            tracking_em: GALLERY_TITLE_TRACKING,
            color: title_rgb,
            opacity: 0.96,
        },
    );
    draw_sdf_text(
        buf,
        exposure,
        left_x,
        row2_y,
        TextDrawStyle {
            cap_height_px: row2_cap,
            stroke_radius_px: (row2_cap * 0.075).max(0.65),
            tracking_em: GALLERY_SUB_TRACKING,
            color: subtitle_rgb,
            opacity: 0.90,
        },
    );
    let exp_w = measure_sdf_text_width(exposure, row2_cap, GALLERY_SUB_TRACKING);
    if let Some((f_radius, adv)) = gallery_filmic_mark_metrics(row2_cap, avail_w)
        && left_x + exp_w + adv <= right_x
    {
        draw_gallery_filmic_f_mark(buf, right_x, row2_y, row2_cap, f_radius, subtitle_rgb);
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "image dimensions and margin coordinates fit in f32"
)]
fn draw_instant_caption(
    buf: &mut RgbBuffer,
    spec: &PhotoFrameSpec,
    margins: FrameMargins,
    img_w: u32,
    img_h: u32,
    space: OutputColorSpace,
) {
    let title_rgb = palette_rgb(GALLERY_TITLE_RGB, space);
    let subtitle_rgb = palette_rgb(GALLERY_SUBTITLE_RGB, space);
    let title = spec.formatted_title();
    let exposure = spec.formatted_exposure_line();
    if title.is_empty() && exposure.is_empty() {
        return;
    }
    let band_top = (margins.top + img_h) as f32;
    let band_h = margins.bottom as f32;
    let center_x = (buf.width as f32) * 0.5;
    let max_text_w = ((img_w as f32) * INSTANT_MAX_TEXT_WIDTH_FRAC).max(1.0);

    let title_cap = fit_text_cap_to_width(
        &title,
        (band_h * INSTANT_TITLE_CAP_FRAC).max(INSTANT_MIN_TITLE_CAP_PX),
        INSTANT_TITLE_TRACKING,
        max_text_w,
    );
    let title_w = measure_sdf_text_width(&title, title_cap, INSTANT_TITLE_TRACKING);

    let sub_cap = fit_text_cap_to_width(
        &exposure,
        (band_h * INSTANT_SUB_CAP_FRAC).max(INSTANT_MIN_SUB_CAP_PX),
        INSTANT_SUB_TRACKING,
        max_text_w,
    );
    let sub_w = measure_sdf_text_width(&exposure, sub_cap, INSTANT_SUB_TRACKING);

    if !title.is_empty() && !exposure.is_empty() {
        let line_gap =
            (title_cap * INSTANT_LINE_GAP_TITLE_EM).max(sub_cap * INSTANT_LINE_GAP_SUB_EM);
        let block_h = title_cap + line_gap + sub_cap;
        let title_y = band_top + (band_h - block_h).max(0.0) * OPTICAL_CHIN_CENTER_BIAS;
        let sub_y = title_y + title_cap + line_gap;
        draw_sdf_text(
            buf,
            &title,
            center_x - title_w * 0.5,
            title_y,
            TextDrawStyle {
                cap_height_px: title_cap,
                stroke_radius_px: (title_cap * 0.088).max(0.75),
                tracking_em: INSTANT_TITLE_TRACKING,
                color: title_rgb,
                opacity: 0.96,
            },
        );
        draw_sdf_text(
            buf,
            &exposure,
            center_x - sub_w * 0.5,
            sub_y,
            TextDrawStyle {
                cap_height_px: sub_cap,
                stroke_radius_px: (sub_cap * 0.076).max(0.68),
                tracking_em: INSTANT_SUB_TRACKING,
                color: subtitle_rgb,
                opacity: 0.88,
            },
        );
    } else if !title.is_empty() {
        draw_sdf_text(
            buf,
            &title,
            center_x - title_w * 0.5,
            band_top + (band_h - title_cap).max(0.0) * OPTICAL_CHIN_CENTER_BIAS,
            TextDrawStyle {
                cap_height_px: title_cap,
                stroke_radius_px: (title_cap * 0.088).max(0.75),
                tracking_em: INSTANT_TITLE_TRACKING,
                color: title_rgb,
                opacity: 0.96,
            },
        );
    } else {
        draw_sdf_text(
            buf,
            &exposure,
            center_x - sub_w * 0.5,
            band_top + (band_h - sub_cap).max(0.0) * OPTICAL_CHIN_CENTER_BIAS,
            TextDrawStyle {
                cap_height_px: sub_cap,
                stroke_radius_px: (sub_cap * 0.076).max(0.68),
                tracking_em: INSTANT_SUB_TRACKING,
                color: subtitle_rgb,
                opacity: 0.88,
            },
        );
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "sprocket perforation coordinates are clamped to buffer bounds"
)]
fn draw_sprocket_row(
    buf: &mut RgbBuffer,
    strip_y: f32,
    hole_w: f32,
    hole_h: f32,
    pitch: f32,
    sprocket_rgb: [u8; RGB_CHANNELS],
) {
    let canvas_w = buf.width as f32;
    let edge_pad = hole_w * REBATE_EDGE_PAD_HOLE_MULT;
    let usable_w = (canvas_w - 2.0 * edge_pad).max(hole_w);
    let hole_count = (((usable_w - hole_w) / pitch).floor().max(0.0) as usize) + 1;
    let total_span = ((hole_count.saturating_sub(1)) as f32) * pitch + hole_w;
    let start_x = ((canvas_w - total_span) * 0.5).max(0.0);
    let radius = (hole_w.min(hole_h) * 0.22).max(0.8);

    for idx in 0..hole_count {
        let x = start_x + (idx as f32) * pitch;
        let col_start = (x - 1.0).floor().clamp(0.0, canvas_w) as u32;
        let col_end = (x + hole_w + 1.0).ceil().clamp(0.0, canvas_w) as u32;
        let row_start = (strip_y - 1.0).floor().clamp(0.0, buf.height as f32) as u32;
        let row_end = (strip_y + hole_h + 1.0)
            .ceil()
            .clamp(0.0, buf.height as f32) as u32;
        let cx = x + hole_w * 0.5;
        let cy = strip_y + hole_h * 0.5;
        let half_w = (hole_w * 0.5 - radius).max(0.0);
        let half_h = (hole_h * 0.5 - radius).max(0.0);

        for py in row_start..row_end {
            let qy = ((py as f32 + 0.5) - cy).abs() - half_h;
            for px in col_start..col_end {
                let qx = ((px as f32 + 0.5) - cx).abs() - half_w;
                let outside = if qx > 0.0 || qy > 0.0 {
                    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt()
                } else {
                    0.0
                };
                let inside = qx.max(qy).min(0.0);
                let sdf = outside + inside - radius;
                if sdf < 0.5 {
                    let cov = smoothstep01(0.5 - sdf);
                    if cov > 0.0 {
                        blend_pixel(buf, px, py, sprocket_rgb, cov * 0.96);
                    }
                }
            }
        }
    }
}

fn build_rebate_imprints(spec: &PhotoFrameSpec) -> (String, String) {
    let title = spec.formatted_title();
    let (frame_marker, bottom_caption) = spec.split_rebate_caption();

    let top_imprint = match (frame_marker, title.is_empty()) {
        (Some(marker), false) => format!("> {marker}   {title}"),
        (Some(marker), true) => format!("> {marker}"),
        (None, false) => format!("> {title}"),
        (None, true) => String::new(),
    };

    let mut bottom_parts: Vec<String> = Vec::with_capacity(5);
    spec.push_optical_exposure_parts(&mut bottom_parts);
    if let Some(cap) = bottom_caption
        && !cap.is_empty()
    {
        bottom_parts.push(cap);
    }
    (top_imprint, bottom_parts.join(CAPTION_SEPARATOR))
}

#[derive(Debug, Clone, Copy)]
struct RebateTopBandLayout {
    left_x: f32,
    right_x: f32,
    top_y: f32,
    top_w: f32,
    top_cap: f32,
    base_cap: f32,
}

fn draw_rebate_top_code_stamp(
    buf: &mut RgbBuffer,
    spec: &PhotoFrameSpec,
    top_imprint_empty: bool,
    layout: RebateTopBandLayout,
    amber_rgb: [u8; 3],
) {
    if !spec.show_film_simulation {
        return;
    }
    let code_stamp = if spec.stock_code.trim().is_empty() {
        "FILMIC"
    } else {
        spec.stock_code.trim()
    };
    let code_upper = code_stamp.to_ascii_uppercase();
    let code_cap = layout.base_cap * REBATE_CODE_CAP_SCALE;
    let code_w = measure_sdf_text_width(&code_upper, code_cap, REBATE_TRACKING);
    let min_gap = if top_imprint_empty {
        0.0
    } else {
        layout.top_cap * REBATE_CODE_MIN_GAP_EM
    };
    if !code_upper.is_empty() && layout.left_x + layout.top_w + min_gap <= layout.right_x - code_w {
        draw_sdf_text(
            buf,
            &code_upper,
            layout.right_x - code_w,
            layout.top_y + (layout.top_cap - code_cap).max(0.0),
            TextDrawStyle {
                cap_height_px: code_cap,
                stroke_radius_px: (code_cap * 0.084).max(0.66),
                tracking_em: REBATE_TRACKING,
                color: amber_rgb,
                opacity: 0.84,
            },
        );
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "rebate dimensions and imprint coordinates fit in f32"
)]
fn draw_film_rebate_35mm(
    buf: &mut RgbBuffer,
    spec: &PhotoFrameSpec,
    margins: FrameMargins,
    img_w: u32,
    img_h: u32,
    space: OutputColorSpace,
) {
    let sprocket_rgb = palette_rgb(REBATE_SPROCKET_RGB, space);
    let amber_rgb = palette_rgb(REBATE_AMBER_IMPRINT_RGB, space);
    let band_h = margins.top as f32;
    let hole_h = (band_h * REBATE_HOLE_HEIGHT_FRAC).max(REBATE_MIN_HOLE_HEIGHT_PX);
    let hole_w = hole_h * REBATE_HOLE_ASPECT;
    let pitch =
        ((img_w as f32) / REBATE_HOLES_PER_IMAGE_WIDTH).max(hole_w * REBATE_MIN_PITCH_HOLE_MULT);

    draw_sprocket_row(
        buf,
        band_h * REBATE_TOP_SPROCKET_Y_FRAC,
        hole_w,
        hole_h,
        pitch,
        sprocket_rgb,
    );
    let bottom_band_top = (margins.top + img_h) as f32;
    draw_sprocket_row(
        buf,
        bottom_band_top + band_h * REBATE_BOTTOM_SPROCKET_Y_FRAC,
        hole_w,
        hole_h,
        pitch,
        sprocket_rgb,
    );

    let base_cap = (band_h * REBATE_CAP_FRAC).max(REBATE_MIN_CAP_PX);
    let left_x = margins.left as f32;
    let right_x = (buf.width.saturating_sub(margins.right)) as f32;
    let avail_w = (right_x - left_x).max(1.0);

    let (top_imprint, bottom_imprint) = build_rebate_imprints(spec);
    let top_cap = fit_text_cap_to_width(&top_imprint, base_cap, REBATE_TRACKING, avail_w);
    let top_w = measure_sdf_text_width(&top_imprint, top_cap, REBATE_TRACKING);
    let top_y = band_h * REBATE_TOP_TEXT_Y_FRAC;

    if !top_imprint.is_empty() {
        draw_sdf_text(
            buf,
            &top_imprint,
            left_x,
            top_y,
            TextDrawStyle {
                cap_height_px: top_cap,
                stroke_radius_px: (top_cap * 0.084).max(0.68),
                tracking_em: REBATE_TRACKING,
                color: amber_rgb,
                opacity: 0.92,
            },
        );
    }

    draw_rebate_top_code_stamp(
        buf,
        spec,
        top_imprint.is_empty(),
        RebateTopBandLayout {
            left_x,
            right_x,
            top_y,
            top_w,
            top_cap,
            base_cap,
        },
        amber_rgb,
    );

    let bottom_y = bottom_band_top + band_h * REBATE_BOTTOM_TEXT_Y_FRAC;
    let mut bottom_left_end_x = left_x;
    if !bottom_imprint.is_empty() {
        let bottom_cap = fit_text_cap_to_width(
            &bottom_imprint,
            base_cap * REBATE_BOTTOM_CAP_SCALE,
            REBATE_TRACKING,
            avail_w,
        );
        let bottom_w = measure_sdf_text_width(&bottom_imprint, bottom_cap, REBATE_TRACKING);
        bottom_left_end_x = left_x + bottom_w + bottom_cap * REBATE_CODE_MIN_GAP_EM;
        draw_sdf_text(
            buf,
            &bottom_imprint,
            left_x,
            bottom_y,
            TextDrawStyle {
                cap_height_px: bottom_cap,
                stroke_radius_px: (bottom_cap * 0.082).max(0.65),
                tracking_em: REBATE_TRACKING,
                color: amber_rgb,
                opacity: 0.88,
            },
        );
    }

    draw_rebate_filmic_mark(
        buf,
        spec,
        right_x,
        bottom_y,
        base_cap * REBATE_CODE_CAP_SCALE,
        bottom_left_end_x,
        space,
    );
}

fn is_monochrome_rebate_spec(spec: &PhotoFrameSpec) -> bool {
    let code = spec.stock_code.trim().to_ascii_uppercase();
    if matches!(code.as_str(), "IS-400" | "BW-100" | "FN-400")
        || code.starts_with("BW-")
        || code.starts_with("MONO")
    {
        return true;
    }
    let sim = spec.film_simulation.to_ascii_lowercase();
    sim.contains("b&w") || sim.contains("iron & silver") || sim.contains("newsprint")
}

fn draw_rebate_filmic_mark(
    buf: &mut RgbBuffer,
    spec: &PhotoFrameSpec,
    right_x: f32,
    text_y: f32,
    cap_px: f32,
    min_left_x: f32,
    space: OutputColorSpace,
) {
    const BRAND_TEXT: &str = "FILMIC";
    if cap_px < MIN_FITTED_CAP_PX {
        return;
    }
    let is_mono = is_monochrome_rebate_spec(spec);
    let (disc_rgb, f_rgb, word_rgb) = if is_mono {
        (
            palette_rgb(FILMIC_BADGE_MONO_DISC_RGB, space),
            palette_rgb(FILMIC_BADGE_MONO_GLYPH_RGB, space),
            palette_rgb(REBATE_SPROCKET_RGB, space),
        )
    } else {
        let amber = palette_rgb(REBATE_AMBER_IMPRINT_RGB, space);
        (amber, palette_rgb(FILMIC_BADGE_WHITE_RGB, space), amber)
    };
    let word_w = measure_sdf_text_width(BRAND_TEXT, cap_px, REBATE_TRACKING);
    let disc_r = (cap_px * 0.66).max(2.6);
    let gap = cap_px * 0.48;
    let total_w = disc_r * 2.0 + gap + word_w;
    let mark_left = right_x - total_w;
    if mark_left < min_left_x {
        return;
    }
    let cx = mark_left + disc_r;
    let cy = text_y + cap_px * 0.50;
    draw_accent_dot(buf, cx, cy, disc_r, disc_rgb);
    draw_filmic_cursive_f_mark(buf, cx, cy, disc_r, f_rgb, 0.98);
    draw_sdf_text(
        buf,
        BRAND_TEXT,
        mark_left + disc_r * 2.0 + gap,
        text_y,
        TextDrawStyle {
            cap_height_px: cap_px,
            stroke_radius_px: (cap_px * 0.084).max(0.62),
            tracking_em: REBATE_TRACKING,
            color: word_rgb,
            opacity: 0.98,
        },
    );
}

/// Renders `spec` around `image` in `sRGB`, returning a new framed [`RgbBuffer`] (or a clone when
/// `style == None`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] for empty dimensions or [`CaptureErrorKind::Develop`] on overflow.
pub fn render_photo_frame(
    image: &RgbBuffer,
    spec: &PhotoFrameSpec,
) -> Result<RgbBuffer, CaptureError> {
    render_photo_frame_for_color_space(image, spec, OutputColorSpace::Srgb).map(|(buf, _)| buf)
}

pub(super) fn draw_frame_ornaments_and_captions(
    framed: &mut RgbBuffer,
    spec: &PhotoFrameSpec,
    margins: FrameMargins,
    (img_w, img_h): (u32, u32),
    color_space: OutputColorSpace,
) {
    if let Some(hairline) = margins.hairline_rgb {
        draw_inner_hairline(framed, margins, img_w, img_h, hairline);
    }
    let brass_rgb = palette_rgb(BRASS_ACCENT_RGB, color_space);
    match spec.style {
        PhotoFrameStyle::None => {}
        PhotoFrameStyle::GalleryWhite => draw_gallery_or_obsidian_caption(
            framed,
            spec,
            margins,
            img_h,
            palette_rgb(GALLERY_TITLE_RGB, color_space),
            palette_rgb(GALLERY_SUBTITLE_RGB, color_space),
            brass_rgb,
        ),
        PhotoFrameStyle::ObsidianMatte => draw_gallery_or_obsidian_caption(
            framed,
            spec,
            margins,
            img_h,
            palette_rgb(OBSIDIAN_TITLE_RGB, color_space),
            palette_rgb(OBSIDIAN_SUBTITLE_RGB, color_space),
            brass_rgb,
        ),
        PhotoFrameStyle::InstantCaption => {
            draw_instant_caption(framed, spec, margins, img_w, img_h, color_space);
        }
        PhotoFrameStyle::FilmRebate35mm => {
            draw_film_rebate_35mm(framed, spec, margins, img_w, img_h, color_space);
        }
    }
}

/// Renders `spec` around `image` converting frame borders, hairlines, and brass/amber accents into
/// `color_space` (`sRGB` or `Display P3`), returning both the framed [`RgbBuffer`] and the exact
/// [`GainMapInnerRect`] of the embedded photo for `0.0 EV` border gain-map masking.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] for empty dimensions or [`CaptureErrorKind::Develop`] on overflow.
pub fn render_photo_frame_for_color_space(
    image: &RgbBuffer,
    spec: &PhotoFrameSpec,
    color_space: OutputColorSpace,
) -> Result<(RgbBuffer, GainMapInnerRect), CaptureError> {
    if image.width == 0 || image.height == 0 {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "cannot render frame around empty image",
        ));
    }
    let expected = (image.width as usize)
        .checked_mul(image.height as usize)
        .and_then(|px| px.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| CaptureError::new(CaptureErrorKind::InvalidInput, "RGB buffer overflow"))?;
    if image.pixels.len() != expected {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "RGB buffer length {} does not match {}x{}",
                image.pixels.len(),
                image.width,
                image.height
            ),
        ));
    }
    if spec.style == PhotoFrameStyle::None {
        return Ok((
            image.clone(),
            GainMapInnerRect {
                x: 0,
                y: 0,
                width: image.width,
                height: image.height,
            },
        ));
    }

    let margins = compute_margins(spec.style, image.width, image.height, color_space);
    let inner_rect = GainMapInnerRect {
        x: margins.left,
        y: margins.top,
        width: image.width,
        height: image.height,
    };
    let mut framed = blit_photo_and_background(image, margins)?;
    draw_frame_ornaments_and_captions(
        &mut framed,
        spec,
        margins,
        (image.width, image.height),
        color_space,
    );
    Ok((framed, inner_rect))
}
