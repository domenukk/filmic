//! Input loading, format detection, auto-solvers, and single-file GPU development execution.

mod auto_solvers;
mod decode;
mod single_develop;
#[cfg(test)]
mod tests;

pub(crate) use auto_solvers::apply_deferred_glass_filter_for_input;
pub use decode::load_input;
pub(crate) use decode::load_input_from_bytes;
pub use single_develop::{
    SingleDevelopRequest, execute_develop, execute_develop_with_format,
    execute_develop_with_format_and_dims, execute_develop_with_lut, execute_develop_with_options,
};

pub use crate::cli::hdr_io::process_gpu_rgb_f32;
use crate::{
    capture::{
        develop::{OutputGeometry, RawDevelopOptions, develop_raw_or_fallback_with_options},
        transform::TiffOrientation,
    },
    cli::{emulsion::CliRawDevelopOverrides, hdr_io::process_gpu_rgb16_with_gain_map},
    color_science::filmic_hdr::{
        FILMIC_HDR_HEADROOM_EPSILON, FilmicIsoGainMap, build_filmic_scene_linear_gain_map,
        sanitize_filmic_hdr_headroom,
    },
    constants::RGB_CHANNELS,
    pipeline::{
        self, Rgb16Buffer, RgbBuffer,
        grading::{
            grade_display_rec2020_plane_owned_with_noise_or_fallback,
            grade_scene_rec2020_plane_owned_with_noise_or_fallback,
        },
    },
    presets::resolve_active_lut,
    recipe::FilmRecipe,
};

/// Decoded or raw input image representation.
#[derive(Debug)]
pub enum InputImage {
    /// Raw DNG/Bayer data aligned to RGGB plus the post-demosaic transform back to upright.
    Dng {
        file_bytes: Vec<u8>,
        width: u32,
        height: u32,
        post_orientation: TiffOrientation,
    },
    /// Already-decoded upright RGB pixels from a JPEG, PNG, or fallback raster.
    Rgb {
        rgb_pixels: Vec<u8>,
        width: u32,
        height: u32,
    },
    /// Upright wide-gamut `Display Rec.2020 (D65)` float plane decoded from an embedded `Display P3`
    /// ICC container without clamping to `[0, 1]` sRGB.
    WideGamutRec2020 {
        display_rec2020: Vec<[f32; RGB_CHANNELS]>,
        width: u32,
        height: u32,
    },
    /// Upright scene-linear `Linear Rec.2020 (D65)` float plane decoded from `OpenEXR`, PFM,
    /// Radiance HDR, 32-bit float TIFF, or HDR PQ/Linear JPEG XL.
    SceneLinearRec2020 {
        linear_rec2020: Vec<[f32; RGB_CHANNELS]>,
        width: u32,
        height: u32,
    },
}

/// Processes an input image using the GPU compute pipeline and returns optimized-Huffman JPEG bytes.
///
/// # Errors
///
/// Returns an error message if GPU allocation, shader compute, or JPEG compression fails.
pub fn process_gpu(input: InputImage, recipe: &FilmRecipe, quality: u8) -> Result<Vec<u8>, String> {
    let graded = process_gpu_rgb(input, recipe)?;
    pipeline::encode_jpeg(&graded, quality)
        .map_err(|e| format!("JPEG encoding failed: {}", crate::cli::sanitize_error(e)))
}

/// Processes an input image using the scene-referred RAW/DNG or RGB compute pipeline and returns
/// lossless [`RgbBuffer`] pixels.
///
/// # Errors
///
/// Returns an error message if RAW decoding, GPU allocation, or shader compute fails.
pub fn process_gpu_rgb(input: InputImage, recipe: &FilmRecipe) -> Result<RgbBuffer, String> {
    process_gpu_rgb_with_raw_overrides(input, recipe, CliRawDevelopOverrides::default())
}

/// Processes an input image into lossless [`RgbBuffer`] pixels, honoring explicit CLI
/// `--demosaic` / `--hilite-*` overrides on Bayer DNG/RAW inputs.
///
/// # Errors
///
/// Returns an error message if RAW decoding, GPU allocation, or shader compute fails.
pub fn process_gpu_rgb_with_raw_overrides(
    input: InputImage,
    recipe: &FilmRecipe,
    raw_overrides: CliRawDevelopOverrides,
) -> Result<RgbBuffer, String> {
    let (rgb, _gain_map) = process_gpu_rgb_with_gain_map(input, recipe, raw_overrides)?;
    Ok(rgb)
}

/// Processes an input image into lossless [`RgbBuffer`] pixels AND preserves any pre-tonemap
/// scene-linear ISO/TS 21496-1 [`FilmicIsoGainMap`] synthesized for RAW or HDR inputs.
///
/// # Errors
///
/// Returns an error message if RAW decoding, GPU allocation, or shader compute fails.
fn process_dng_rgb_with_gain_map(
    file_bytes: &[u8],
    recipe: &FilmRecipe,
    raw_overrides: CliRawDevelopOverrides,
) -> Result<(RgbBuffer, Option<FilmicIsoGainMap>), String> {
    let mut export_recipe = recipe.without_range_isolation_preview();
    if let Some(hl_cfg) = raw_overrides.hlrecon {
        export_recipe.highlight_reconstruct =
            crate::recipe::HighlightReconstructConfig::from_raw_develop(hl_cfg);
    }
    let stock_id = export_recipe.film_stock;
    let raw_opts = RawDevelopOptions::with_demosaic(raw_overrides.demosaic);
    eprintln!("Processing RAW/DNG via scene-referred pipeline...");
    let developed = develop_raw_or_fallback_with_options(
        file_bytes,
        &export_recipe,
        stock_id,
        OutputGeometry::Stored,
        raw_opts,
    )
    .map_err(|e| format!("RAW development failed: {}", crate::cli::sanitize_error(e)))?;
    Ok((developed.graded, developed.scene_gain_map))
}

pub(crate) fn process_gpu_rgb_with_gain_map(
    input: InputImage,
    recipe: &FilmRecipe,
    raw_overrides: CliRawDevelopOverrides,
) -> Result<(RgbBuffer, Option<FilmicIsoGainMap>), String> {
    let want_scene_gm =
        sanitize_filmic_hdr_headroom(recipe.hdr_headroom) >= FILMIC_HDR_HEADROOM_EPSILON;
    match input {
        InputImage::Dng { file_bytes, .. } => {
            process_dng_rgb_with_gain_map(&file_bytes, recipe, raw_overrides)
        }
        InputImage::SceneLinearRec2020 {
            linear_rec2020,
            width,
            height,
        } => {
            eprintln!("Processing scene-linear Rec.2020 HDR float plane...");
            let export_recipe = recipe.without_range_isolation_preview().for_raw_input();
            let scene_copy = want_scene_gm.then(|| linear_rec2020.clone());
            let stock_id = export_recipe.film_stock;
            let lut = resolve_active_lut(stock_id).map(|l| l.floats);
            let (pixels, _backend) = grade_scene_rec2020_plane_owned_with_noise_or_fallback(
                linear_rec2020,
                width,
                height,
                &export_recipe,
                lut.as_deref().map(Vec::as_slice),
                stock_id,
                None,
            );
            let gain_map = scene_copy.and_then(|scene| {
                build_filmic_scene_linear_gain_map(
                    &scene,
                    &pixels,
                    width,
                    height,
                    export_recipe.exposure_compensation,
                    export_recipe.color_space,
                    export_recipe.hdr_headroom,
                )
            });
            Ok((
                RgbBuffer {
                    width,
                    height,
                    pixels,
                },
                gain_map,
            ))
        }
        InputImage::WideGamutRec2020 {
            display_rec2020,
            width,
            height,
        } => {
            eprintln!("Processing Display P3 wide-gamut Rec.2020 plane...");
            let export_recipe = recipe.without_range_isolation_preview();
            let stock_id = export_recipe.film_stock;
            let lut = resolve_active_lut(stock_id).map(|l| l.floats);
            let (pixels, _backend) = grade_display_rec2020_plane_owned_with_noise_or_fallback(
                display_rec2020,
                width,
                height,
                &export_recipe,
                lut.as_deref().map(Vec::as_slice),
                stock_id,
                None,
            );
            Ok((
                RgbBuffer {
                    width,
                    height,
                    pixels,
                },
                None,
            ))
        }
        InputImage::Rgb {
            rgb_pixels,
            width,
            height,
        } => {
            eprintln!("Processing RGB input (GPU-first with CPU reference fallback)...");
            let rgb_recipe = recipe.for_rgb_input();
            let rgb = pipeline::process_external_raw_bytes_to_rgb(
                &rgb_pixels,
                &rgb_recipe,
                width,
                height,
            )
            .map_err(|e| format!("RGB processing failed: {}", crate::cli::sanitize_error(e)))?;
            Ok((rgb, None))
        }
    }
}

/// Processes an input image end-to-end in unquantized 32-bit floating-point space (including
/// 3-way `OKab` color balance wheels and targeted `OKLCH` color slices) and quantizes directly
/// into a genuine 16-bit [`Rgb16Buffer`] with zero intermediate 8-bit rounding.
///
/// # Errors
///
/// Returns an error message if RAW decoding fails or output dimensions overflow.
pub fn process_gpu_rgb16(input: InputImage, recipe: &FilmRecipe) -> Result<Rgb16Buffer, String> {
    let (rgb16, _gm) =
        process_gpu_rgb16_with_gain_map(input, recipe, CliRawDevelopOverrides::default(), false)?;
    Ok(rgb16)
}
