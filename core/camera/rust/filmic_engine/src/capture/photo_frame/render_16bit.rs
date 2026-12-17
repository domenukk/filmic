//! Genuine 16-bit (`Rgb16Buffer`) photo frame composition preserving untouched 16-bit pixel
//! gradation inside the photo window while reusing the exact SDF typography, hairlines, and
//! KS-1870 sprocket geometry from [`super::render`].

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use super::{
    PhotoFrameSpec, PhotoFrameStyle,
    render::{compute_margins, draw_frame_ornaments_and_captions},
};
use crate::{
    capture::error::{CaptureError, CaptureErrorKind},
    color_science::{OutputColorSpace, filmic_hdr::GainMapInnerRect},
    constants::RGB_CHANNELS,
    pipeline::{Rgb16Buffer, RgbBuffer},
};

fn blit_rgb16_into_framed_canvas(
    image: &Rgb16Buffer,
    border_pixels: &[u8],
    out_w: u32,
    (margin_left, margin_top): (u32, u32),
    total_samples: usize,
) -> Vec<u16> {
    let mut samples = vec![0_u16; total_samples];
    let out_row_samples = (out_w as usize) * RGB_CHANNELS;
    let src_row_samples = (image.width as usize) * RGB_CHANNELS;
    let left_samples = (margin_left as usize) * RGB_CHANNELS;
    let top_rows = margin_top as usize;
    let img_rows = image.height as usize;
    let blit_row = |(y, dst_row): (usize, &mut [u16])| {
        let border_row = &border_pixels[y * out_row_samples..(y + 1) * out_row_samples];
        for (dst, &b) in dst_row.iter_mut().zip(border_row.iter()) {
            *dst = (u16::from(b) << 8) | u16::from(b);
        }
        if y >= top_rows && y < top_rows + img_rows {
            let src_start = (y - top_rows) * src_row_samples;
            dst_row[left_samples..left_samples + src_row_samples]
                .copy_from_slice(&image.samples[src_start..src_start + src_row_samples]);
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    samples
        .par_chunks_exact_mut(out_row_samples)
        .enumerate()
        .for_each(blit_row);
    #[cfg(target_arch = "wasm32")]
    samples
        .chunks_exact_mut(out_row_samples)
        .enumerate()
        .for_each(blit_row);
    samples
}

/// Composes `spec` around a genuine 16-bit [`Rgb16Buffer`] in `color_space`, preserving untouched
/// 16-bit sample precision across the entire inner photograph while rendering identical border
/// hairlines, sprockets, and SDF typography in the outer margins.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] on empty/mismatched dimensions or
/// [`CaptureErrorKind::Develop`] on canvas overflow.
pub fn compose_photo_frame_rgb16(
    image: &Rgb16Buffer,
    spec: &PhotoFrameSpec,
    color_space: OutputColorSpace,
) -> Result<(Rgb16Buffer, GainMapInnerRect), CaptureError> {
    if image.width == 0 || image.height == 0 {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "cannot render 16-bit frame around empty image",
        ));
    }
    let expected = (image.width as usize)
        .checked_mul(image.height as usize)
        .and_then(|px| px.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| {
            CaptureError::new(CaptureErrorKind::InvalidInput, "RGB16 buffer overflow")
        })?;
    if image.samples.len() != expected {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "RGB16 buffer length {} does not match {}x{}",
                image.samples.len(),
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
    let total_samples = (out_w as usize)
        .checked_mul(out_h as usize)
        .and_then(|px| px.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| CaptureError::new(CaptureErrorKind::Develop, "framed RGB16 overflow"))?;

    let mut border_pixels = vec![0_u8; total_samples];
    for px in border_pixels.as_chunks_mut::<RGB_CHANNELS>().0 {
        *px = margins.bg_rgb;
    }
    let mut border_canvas = RgbBuffer {
        width: out_w,
        height: out_h,
        pixels: border_pixels,
    };
    draw_frame_ornaments_and_captions(
        &mut border_canvas,
        spec,
        margins,
        (image.width, image.height),
        color_space,
    );
    let samples = blit_rgb16_into_framed_canvas(
        image,
        &border_canvas.pixels,
        out_w,
        (margins.left, margins.top),
        total_samples,
    );

    Ok((
        Rgb16Buffer {
            width: out_w,
            height: out_h,
            samples,
        },
        GainMapInnerRect {
            x: margins.left,
            y: margins.top,
            width: image.width,
            height: image.height,
        },
    ))
}

/// Parameters for genuine 16-bit framed single-file development.
#[cfg(feature = "cli")]
pub(super) struct Framed16BitSingleRequest<'a> {
    pub(super) input_path: &'a std::path::Path,
    pub(super) output_path: &'a std::path::Path,
    pub(super) source_bytes: &'a [u8],
    pub(super) base_recipe: &'a crate::recipe::FilmRecipe,
    pub(super) glass_filter: Option<crate::color_science::SpectralGlassFilter>,
    pub(super) raw_overrides: crate::cli::emulsion::CliRawDevelopOverrides,
    pub(super) explicit_format: Option<crate::cli::args::BatchOutputFormatArg>,
    pub(super) frame_aspect: super::cli_framing::FrameAspectArg,
    pub(super) spec: &'a PhotoFrameSpec,
    pub(super) stock_id: Option<crate::presets::FilmStockId>,
    pub(super) quality: u8,
    pub(super) privacy: crate::cli::burst_ops::MetadataPrivacy,
}

#[cfg(feature = "cli")]
pub(super) fn wants_16bit_framed_output(
    output_path: &std::path::Path,
    explicit_format: Option<crate::cli::args::BatchOutputFormatArg>,
    bit_depth: crate::cli::args::OutputBitDepthArg,
) -> bool {
    use crate::cli::args::{BatchOutputFormatArg, OutputBitDepthArg};
    matches!(
        explicit_format,
        Some(
            BatchOutputFormatArg::Png16
                | BatchOutputFormatArg::Tiff16
                | BatchOutputFormatArg::Jxl16
        )
    ) || bit_depth == OutputBitDepthArg::Bits16
        || (explicit_format.is_none()
            && output_path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("tif") || e.eq_ignore_ascii_case("tiff")))
}

/// Develops `req.source_bytes` directly into a genuine 16-bit [`Rgb16Buffer`], crops & frames via
/// [`compose_photo_frame_rgb16`], and encodes to 16-bit PNG/TIFF/JXL without 8-bit truncation.
#[cfg(feature = "cli")]
pub(super) fn develop_and_frame_single_file_16bit(
    req: &Framed16BitSingleRequest<'_>,
) -> Result<(Vec<u8>, u32, u32), String> {
    let input = crate::cli::io::load_input_from_bytes(req.source_bytes, req.input_path)?;
    if !matches!(input, crate::cli::io::InputImage::Dng { .. }) {
        req.raw_overrides
            .reject_if_active(&format!("non-RAW input '{}'", req.input_path.display()))?;
    }
    let effective_recipe = crate::cli::io::apply_deferred_glass_filter_for_input(
        req.base_recipe,
        &input,
        req.glass_filter,
    );
    let preserve_gm = req.frame_aspect == super::cli_framing::FrameAspectArg::Original;
    let (rgb16, scene_gm) = crate::cli::hdr_io::process_gpu_rgb16_with_gain_map(
        input,
        &effective_recipe,
        req.raw_overrides,
        preserve_gm,
    )?;
    let cropped16 = crate::cli::burst_ops::apply_rgb16_aspect_crop(rgb16, req.frame_aspect)?;
    let (final_rgb16, inner_rect) =
        compose_photo_frame_rgb16(&cropped16, req.spec, effective_recipe.color_space)
            .map_err(|e| format!("16-bit photo frame compose failed: {e}"))?;
    let empty_rgb = RgbBuffer {
        width: final_rgb16.width,
        height: final_rgb16.height,
        pixels: Vec::new(),
    };
    let encoded = crate::cli::burst_ops::encode_framed_photo_output(
        &crate::cli::burst_ops::FramedPhotoEncodeInput {
            framed_rgb: &empty_rgb,
            framed_rgb16: Some(&final_rgb16),
            inner_rect,
            inner_gain_map: scene_gm.as_ref().filter(|_| preserve_gm),
            output_path: req.output_path,
            explicit_format: req.explicit_format,
            source_bytes: req.source_bytes,
            recipe: &effective_recipe,
            stock_id: req.stock_id,
            quality: req.quality,
            bit_depth: crate::cli::args::OutputBitDepthArg::Bits16,
            spec: req.spec,
            privacy: req.privacy,
        },
    )?;
    Ok((encoded, final_rgb16.width, final_rgb16.height))
}
