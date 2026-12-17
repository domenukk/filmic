//! Viewfinder preview overlay utilities (False Color IRE, Zebra Stripes, and Dual-Scale Focus Peaking).
//!
//! Provides deterministic CPU reference overlay rasterization matching `preview_overlays.tmpl.wgsl`.
//! Broadcast waveform/RGB parade rendering is owned exclusively by `FrameScopes` + `ScopesHudPanel`
//! (never burning a bottom-20% green contour strip into preview pixels).

use crate::{
    constants::{
        FALSE_COLOR_BOX_FILTER_RADIUS, LUMA_B, LUMA_G, LUMA_R, REC2020_LUMA_B, REC2020_LUMA_G,
        REC2020_LUMA_R, RGB_CHANNELS, U8_MAX_F32, ZEBRA_BOX_FILTER_RADIUS,
    },
    cpu_reference::{evaluate_preclip_gamut_mask_cpu, rec2020_science::WorkingSpaceMode},
    recipe::{ChannelIsolationMode, FilmRecipe},
    scopes::{
        FALSE_COLOR_CRUSH_MAX, FALSE_COLOR_HIGHLIGHT_MIN, FALSE_COLOR_MIDTONE_CENTER,
        FALSE_COLOR_MIDTONE_HALF_WIDTH, FALSE_COLOR_SHADOW_MAX, FALSE_COLOR_SHOULDER_MAX,
        FALSE_COLOR_SKIN_MAX, FALSE_COLOR_SKIN_MIN, ZEBRA_LUMA_THRESHOLD, ZEBRA_STRIPE_PERIOD,
        ZEBRA_TIME_SPEED, apply_focus_peaking_from_clean_source,
    },
};

const IRE_COLOR_CRUSH_PURPLE: [u8; 3] = [110, 30, 180];
const IRE_COLOR_SHADOW_BLUE: [u8; 3] = [20, 90, 220];
const IRE_COLOR_MID_GREEN: [u8; 3] = [30, 190, 70];
const IRE_COLOR_SKIN_AMBER: [u8; 3] = [235, 145, 60];
const IRE_COLOR_SHOULDER_YELLOW: [u8; 3] = [240, 220, 40];
const IRE_COLOR_CLIP_RED: [u8; 3] = [235, 35, 35];
const ZEBRA_STRIPE_COLOR: [u8; 3] = [255, 32, 32];
const ZEBRA_DUTY_CYCLE: f32 = 0.5;
const ZEBRA_STRIPE_COLOR_F32: [f32; 3] = [1.0, 0.125, 0.125];
const FALSE_COLOR_CRUSH_F32: [f32; 3] = [0.431, 0.118, 0.706];
const FALSE_COLOR_SHADOW_F32: [f32; 3] = [0.078, 0.353, 0.863];
const FALSE_COLOR_MIDTONE_F32: [f32; 3] = [0.118, 0.745, 0.275];
const FALSE_COLOR_SKIN_F32: [f32; 3] = [0.922, 0.569, 0.235];
const FALSE_COLOR_SHOULDER_F32: [f32; 3] = [0.941, 0.863, 0.157];
const FALSE_COLOR_HIGHLIGHT_F32: [f32; 3] = [0.922, 0.137, 0.137];

/// Bit shift (`3` -> `8×8 px` cells) for the out-of-gamut checkerboard warning overlay.
pub const GAMUT_WARN_CHECKER_SHIFT: usize = 3;

/// High-contrast magenta tint for even `8×8 px` out-of-gamut checkerboard cells.
pub const GAMUT_WARN_CHECKER_A_RGB: [f32; 3] = [1.0, 0.0, 0.85];

/// High-contrast cyan tint for odd `8×8 px` out-of-gamut checkerboard cells.
pub const GAMUT_WARN_CHECKER_B_RGB: [f32; 3] = [0.0, 0.95, 1.0];

const GAMUT_WARN_CHECKER_A_U8: [u8; 3] = [255, 0, 217];
const GAMUT_WARN_CHECKER_B_U8: [u8; 3] = [0, 242, 255];

/// Evaluates the `8×8 px` high-contrast magenta/cyan checkerboard tint at `global_coords`,
/// matching `evaluate_gamut_warning_checkerboard` in `preview_overlays.tmpl.wgsl` 1:1.
#[inline]
#[must_use]
pub const fn evaluate_gamut_warning_checkerboard_rgb(global_coords: (usize, usize)) -> [f32; 3] {
    let checker = (((global_coords.0 >> GAMUT_WARN_CHECKER_SHIFT)
        ^ (global_coords.1 >> GAMUT_WARN_CHECKER_SHIFT))
        & 1)
        != 0;
    if checker {
        GAMUT_WARN_CHECKER_A_RGB
    } else {
        GAMUT_WARN_CHECKER_B_RGB
    }
}

/// Evaluates [`ChannelIsolationMode`] (`Red`, `Green`, `Blue`, `Luminance`) matching
/// `evaluate_channel_isolation` in `preview_overlays.tmpl.wgsl` 1:1.
#[inline]
#[must_use]
pub fn evaluate_channel_isolation_rgb(
    color: [f32; 3],
    mode: ChannelIsolationMode,
    use_rec2020_luma: bool,
) -> [f32; 3] {
    match mode {
        ChannelIsolationMode::Off => color,
        ChannelIsolationMode::Red => [color[0], color[0], color[0]],
        ChannelIsolationMode::Green => [color[1], color[1], color[1]],
        ChannelIsolationMode::Blue => [color[2], color[2], color[2]],
        ChannelIsolationMode::Luminance => {
            let [wr, wg, wb] = if use_rec2020_luma {
                [REC2020_LUMA_R, REC2020_LUMA_G, REC2020_LUMA_B]
            } else {
                [LUMA_R, LUMA_G, LUMA_B]
            };
            let y = (wr * color[0] + wg * color[1] + wb * color[2]).clamp(0.0, 1.0);
            [y, y, y]
        }
    }
}

#[inline]
fn evaluate_false_color_rgb_f32(color: [f32; 3]) -> [f32; 3] {
    let luma = LUMA_R * color[0] + LUMA_G * color[1] + LUMA_B * color[2];
    if luma < FALSE_COLOR_CRUSH_MAX {
        FALSE_COLOR_CRUSH_F32
    } else if luma < FALSE_COLOR_SHADOW_MAX {
        FALSE_COLOR_SHADOW_F32
    } else if (luma - FALSE_COLOR_MIDTONE_CENTER).abs() < FALSE_COLOR_MIDTONE_HALF_WIDTH {
        FALSE_COLOR_MIDTONE_F32
    } else if (FALSE_COLOR_SKIN_MIN..=FALSE_COLOR_SKIN_MAX).contains(&luma) {
        FALSE_COLOR_SKIN_F32
    } else if luma > FALSE_COLOR_SKIN_MAX && luma <= FALSE_COLOR_SHOULDER_MAX {
        FALSE_COLOR_SHOULDER_F32
    } else if luma > FALSE_COLOR_HIGHLIGHT_MIN {
        FALSE_COLOR_HIGHLIGHT_F32
    } else {
        [luma, luma, luma]
    }
}

/// Evaluates float-space preview overlays (False Color, RGB Channel Isolation, Out-of-Gamut
/// `8×8 px` checkerboard, and Zebra stripes) matching `apply_preview_overlays` in
/// `preview_overlays.tmpl.wgsl` 1:1.
#[inline]
#[must_use]
pub fn apply_preview_overlays_pixel_floats(
    color_in: [f32; 3],
    pre_grain_color: [f32; 3],
    coords: (usize, usize),
    global_coords: (usize, usize),
    out_of_gamut: bool,
    use_rec2020_luma: bool,
    recipe: &FilmRecipe,
) -> [f32; 3] {
    if recipe.overlays.false_color_enabled {
        return evaluate_false_color_rgb_f32(pre_grain_color);
    }
    let mut color = if recipe.channel_isolation_mode.is_active() {
        evaluate_channel_isolation_rgb(color_in, recipe.channel_isolation_mode, use_rec2020_luma)
    } else {
        color_in
    };
    if out_of_gamut {
        color = evaluate_gamut_warning_checkerboard_rgb(global_coords);
    }
    if recipe.overlays.zebra_stripes_enabled {
        let luma =
            LUMA_R * pre_grain_color[0] + LUMA_G * pre_grain_color[1] + LUMA_B * pre_grain_color[2];
        if luma > ZEBRA_LUMA_THRESHOLD {
            let cx = f32::from(u16::try_from(coords.0).unwrap_or(u16::MAX));
            let cy = f32::from(u16::try_from(coords.1).unwrap_or(u16::MAX));
            let stripe = ((cx + cy + recipe.time * ZEBRA_TIME_SPEED) / ZEBRA_STRIPE_PERIOD).fract();
            if stripe > ZEBRA_DUTY_CYCLE {
                color = ZEBRA_STRIPE_COLOR_F32;
            }
        }
    }
    color
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "IRE value scaled to [0.0, 255.0] before casting to u8"
)]
fn evaluate_false_color_pixel(ire: f32) -> [u8; 3] {
    if ire < FALSE_COLOR_CRUSH_MAX {
        IRE_COLOR_CRUSH_PURPLE
    } else if ire < FALSE_COLOR_SHADOW_MAX {
        IRE_COLOR_SHADOW_BLUE
    } else if (ire - FALSE_COLOR_MIDTONE_CENTER).abs() < FALSE_COLOR_MIDTONE_HALF_WIDTH {
        IRE_COLOR_MID_GREEN
    } else if (FALSE_COLOR_SKIN_MIN..=FALSE_COLOR_SKIN_MAX).contains(&ire) {
        IRE_COLOR_SKIN_AMBER
    } else if (FALSE_COLOR_SKIN_MAX..=FALSE_COLOR_SHOULDER_MAX).contains(&ire) {
        IRE_COLOR_SHOULDER_YELLOW
    } else if ire > FALSE_COLOR_HIGHLIGHT_MIN {
        IRE_COLOR_CLIP_RED
    } else {
        let gray = (ire * U8_MAX_F32) as u8;
        [gray, gray, gray]
    }
}

#[inline]
#[expect(
    clippy::cast_precision_loss,
    reason = "pixel coordinates and time converted to f32 for periodic diagonal stripe calculation"
)]
fn evaluate_zebra_pixel(
    smoothed_luma: f32,
    coords: (usize, usize),
    time_sec: f32,
) -> Option<[u8; 3]> {
    if smoothed_luma > ZEBRA_LUMA_THRESHOLD {
        let stripe = ((coords.0 as f32 + coords.1 as f32 + time_sec * ZEBRA_TIME_SPEED)
            / ZEBRA_STRIPE_PERIOD)
            .fract();
        if stripe > ZEBRA_DUTY_CYCLE {
            return Some(ZEBRA_STRIPE_COLOR);
        }
    }
    None
}

#[inline]
fn box_filtered_luma(
    coords: (usize, usize),
    dims: (usize, usize),
    luma_plane: &[f32],
    radius: usize,
) -> f32 {
    let (px, py) = coords;
    let (img_w, img_h) = dims;
    let mut sum = 0.0_f32;
    let mut count = 0.0_f32;
    for sy in py.saturating_sub(radius)..=(py + radius).min(img_h - 1) {
        for sx in px.saturating_sub(radius)..=(px + radius).min(img_w - 1) {
            sum += luma_plane[sy * img_w + sx];
            count += 1.0;
        }
    }
    sum / count
}

#[inline]
fn process_false_color_pixel(
    coords: (usize, usize),
    dims: (usize, usize),
    luma_plane: &[f32],
) -> [u8; 3] {
    evaluate_false_color_pixel(box_filtered_luma(
        coords,
        dims,
        luma_plane,
        FALSE_COLOR_BOX_FILTER_RADIUS,
    ))
}

#[inline]
fn process_zebra_pixel(
    coords: (usize, usize),
    dims: (usize, usize),
    luma_plane: &[f32],
    time_sec: f32,
) -> Option<[u8; 3]> {
    evaluate_zebra_pixel(
        box_filtered_luma(coords, dims, luma_plane, ZEBRA_BOX_FILTER_RADIUS),
        coords,
        time_sec,
    )
}

fn quantize_unit_f32_to_u8(v: f32) -> u8 {
    let scaled = (v.clamp(0.0, 1.0) * U8_MAX_F32).round();
    let mut lo = 0_u8;
    let mut hi = u8::MAX;
    while lo < hi {
        let mid = lo.midpoint(hi);
        if f32::from(mid) + 0.5 <= scaled {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

/// Pre-quantization pixel source for evaluating wide-gamut / out-of-range
/// [`crate::recipe::GamutWarningSpace`] overlays in host preview APIs without polluting clean scope buffers.
#[derive(Debug, Clone, Copy)]
pub enum PreclipGamutSource<'a> {
    /// No pre-quantization source is available (skips out-of-gamut checkerboard stamping).
    None,
    /// Unclipped pre-grade `RGB8` source buffer (e.g., live viewfinder / RGB preview), evaluated
    /// post-exposure/WB/matrix before display clipping.
    Rgb8(&'a [u8]),
    /// Unbounded pre-grade `[f32; 3]` working-space plane (e.g., `SceneLinearRec2020`,
    /// `DisplayRec2020`, or `LegacySrgb` darkroom preview), evaluated post-exposure/WB/matrix
    /// before gamut compression and 8-bit quantization.
    FloatPlane {
        /// Pre-grade `[f32; 3]` pixels aligned to `(width, height)`.
        plane: &'a [[f32; RGB_CHANNELS]],
        /// Working color space of `plane`.
        working_space: WorkingSpaceMode,
    },
}

fn apply_channel_iso_and_gamut_mask_in_place(
    rgb_bytes: &mut [u8],
    dims: (usize, usize),
    gamut_mask: &[bool],
    use_rec2020_luma: bool,
    recipe: &FilmRecipe,
) {
    let (img_w, img_h) = dims;
    let iso_mode = recipe.channel_isolation_mode;
    let has_mask = gamut_mask.len() >= img_w.saturating_mul(img_h);
    for py in 0..img_h {
        let row_px = py * img_w;
        for px in 0..img_w {
            let p_idx = row_px + px;
            let idx = p_idx * RGB_CHANNELS;
            if iso_mode.is_active() {
                let rgb_f = [
                    f32::from(rgb_bytes[idx]) / U8_MAX_F32,
                    f32::from(rgb_bytes[idx + 1]) / U8_MAX_F32,
                    f32::from(rgb_bytes[idx + 2]) / U8_MAX_F32,
                ];
                let iso = evaluate_channel_isolation_rgb(rgb_f, iso_mode, use_rec2020_luma);
                rgb_bytes[idx] = quantize_unit_f32_to_u8(iso[0]);
                rgb_bytes[idx + 1] = quantize_unit_f32_to_u8(iso[1]);
                rgb_bytes[idx + 2] = quantize_unit_f32_to_u8(iso[2]);
            }
            if has_mask && gamut_mask[p_idx] {
                let checker =
                    (((px >> GAMUT_WARN_CHECKER_SHIFT) ^ (py >> GAMUT_WARN_CHECKER_SHIFT)) & 1)
                        != 0;
                let tint = if checker {
                    GAMUT_WARN_CHECKER_A_U8
                } else {
                    GAMUT_WARN_CHECKER_B_U8
                };
                rgb_bytes[idx..idx + RGB_CHANNELS].copy_from_slice(&tint);
            }
        }
    }
}

fn resolve_preclip_gamut_mask_and_luma(
    preclip: PreclipGamutSource<'_>,
    pixel_count: usize,
    recipe: &FilmRecipe,
) -> (Vec<bool>, bool) {
    if recipe.gamut_warning_space.is_active() {
        return match preclip {
            PreclipGamutSource::None => (Vec::new(), recipe.is_raw.is_raw()),
            PreclipGamutSource::Rgb8(src_rgb) => (
                evaluate_preclip_gamut_mask_cpu(Some(src_rgb), None, pixel_count, recipe),
                recipe.is_raw.is_raw(),
            ),
            PreclipGamutSource::FloatPlane {
                plane,
                working_space,
            } => (
                evaluate_preclip_gamut_mask_cpu(
                    None,
                    Some((plane, working_space)),
                    pixel_count,
                    recipe,
                ),
                recipe.is_raw.is_raw() || working_space.is_rec2020(),
            ),
        };
    }
    let rec2020_luma = match preclip {
        PreclipGamutSource::FloatPlane { working_space, .. } => {
            recipe.is_raw.is_raw() || working_space.is_rec2020()
        }
        PreclipGamutSource::None | PreclipGamutSource::Rgb8(_) => recipe.is_raw.is_raw(),
    };
    (Vec::new(), rec2020_luma)
}

/// Applies False Color IRE zones, RGB Channel Isolation, pre-quantization Out-of-Gamut `8×8 px`
/// checkerboard, Zebra highlight stripes, and Dual-Scale Bokeh-Rejecting Sobel Focus Peaking
/// in-place in exact `preview_overlays.tmpl.wgsl` priority order (evaluating False Color and Zebra
/// luma on unmodified pre-channel-isolation pixels).
pub fn apply_preview_overlays_with_preclip_gamut_in_place(
    rgb_bytes: &mut [u8],
    preclip: PreclipGamutSource<'_>,
    clean_peaking_rgb: Option<&[u8]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) {
    if !recipe.has_any_monitoring_overlay() {
        return;
    }
    let img_w = width as usize;
    let img_h = height as usize;
    let pixel_count = img_w.saturating_mul(img_h);
    let expected_bytes = pixel_count.saturating_mul(RGB_CHANNELS);
    if img_w < 3 || img_h < 3 || rgb_bytes.len() < expected_bytes {
        log::warn!(
            "apply_preview_overlays_with_preclip_gamut_in_place: buffer too small or dimension < 3 ({img_w}x{img_h}, {} bytes)",
            rgb_bytes.len()
        );
        return;
    }

    let has_false_color = recipe.overlays.false_color_enabled;
    let has_zebra = recipe.overlays.zebra_stripes_enabled;
    let has_peaking = !has_false_color && recipe.peaking_sensitivity > 0.0;

    // Snapshot unmodified pre-channel-isolation luma BEFORE mutating `rgb_bytes`, matching
    // `preview_overlays.tmpl.wgsl` (`get_luma(pre_grain_color)`) 1:1.
    let luma_plane: Vec<f32> = if has_false_color || has_zebra {
        rgb_bytes
            .as_chunks::<{ RGB_CHANNELS }>()
            .0
            .iter()
            .take(pixel_count)
            .map(|px_rgb| {
                let red = f32::from(px_rgb[0]) / U8_MAX_F32;
                let green = f32::from(px_rgb[1]) / U8_MAX_F32;
                let blue = f32::from(px_rgb[2]) / U8_MAX_F32;
                LUMA_R * red + LUMA_G * green + LUMA_B * blue
            })
            .collect()
    } else {
        Vec::new()
    };

    if has_false_color {
        for py in 0..img_h {
            for px in 0..img_w {
                let idx = (py * img_w + px) * RGB_CHANNELS;
                let fc = process_false_color_pixel((px, py), (img_w, img_h), &luma_plane);
                rgb_bytes[idx..idx + RGB_CHANNELS].copy_from_slice(&fc);
            }
        }
        return;
    }

    let can_use_external_clean =
        clean_peaking_rgb.is_some() && recipe.lens_distortion_amount.abs() <= f32::EPSILON;
    let fallback_peaking_snapshot =
        (has_peaking && !can_use_external_clean).then(|| rgb_bytes[..expected_bytes].to_vec());

    let (gamut_mask, use_rec2020_luma) =
        resolve_preclip_gamut_mask_and_luma(preclip, pixel_count, recipe);
    if recipe.channel_isolation_mode.is_active() || !gamut_mask.is_empty() {
        apply_channel_iso_and_gamut_mask_in_place(
            rgb_bytes,
            (img_w, img_h),
            &gamut_mask,
            use_rec2020_luma,
            recipe,
        );
    }

    if has_zebra {
        for py in 0..img_h {
            for px in 0..img_w {
                if let Some(zebra) =
                    process_zebra_pixel((px, py), (img_w, img_h), &luma_plane, recipe.time)
                {
                    let idx = (py * img_w + px) * RGB_CHANNELS;
                    rgb_bytes[idx..idx + RGB_CHANNELS].copy_from_slice(&zebra);
                }
            }
        }
    }

    if has_peaking {
        let peaking_src = clean_peaking_rgb
            .filter(|_| can_use_external_clean)
            .or(fallback_peaking_snapshot.as_deref());
        if let Some(clean_src) = peaking_src {
            apply_focus_peaking_from_clean_source(
                rgb_bytes,
                clean_src,
                width,
                height,
                recipe.peaking_sensitivity,
                recipe.peaking_color.code(),
            );
        }
    }
}

/// Applies False Color IRE zones, RGB channel isolation, Zebra highlight stripes, and Dual-Scale
/// Bokeh-Rejecting Sobel Focus Peaking in-place on an 8-bit `RGB8` buffer.
pub fn apply_preview_overlays_in_place(
    rgb_bytes: &mut [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) {
    apply_preview_overlays_with_preclip_gamut_in_place(
        rgb_bytes,
        PreclipGamutSource::None,
        None,
        width,
        height,
        recipe,
    );
}
