//! Single-file CLI `filmic develop` orchestration across 8-bit, genuine 16-bit, and HDR float
//! containers with EXIF, unified XMP, ICC profile, and ISO/TS 21496-1 gain-map preservation.

use std::{borrow::Cow, fs, path::Path};

use super::{
    InputImage,
    auto_solvers::{
        apply_cli_auto_solvers, apply_deferred_glass_filter_for_input, merge_preserved_photo_layers,
    },
    decode::load_input_from_bytes,
    process_gpu_rgb_with_gain_map,
};
use crate::{
    capture::{
        develop::encode_finished_photo_with_gain_map,
        exif_xmp::{
            PhotoEmbedMetadata, extract_capture_timestamp_from_photo, extract_source_photo_exif,
        },
    },
    cli::{
        args::{
            BatchOutputFormatArg, EmulsionOverrideArgs, MAX_QUALITY, MIN_QUALITY,
            OutputBitDepthArg, infer_hdr_format_from_extension,
        },
        burst_ops::{CliDevelopJsonReport, encode_cli_photo_bytes_16bit},
        dng_ops::load_custom_lut,
        emulsion::{
            CliRawDevelopOverrides, DeferredCliOverrides, apply_emulsion_overrides,
            apply_emulsion_overrides_deferred, resolve_cli_raw_develop_overrides_with_base,
        },
        hdr_io::{process_gpu_rgb16_with_gain_map, render_hdr_float_bytes},
        preset_ops::resolve_recipe,
    },
    color_science::{filmic_hdr::FilmicIsoGainMap, photo_encoder::PhotoDeliveryFormat},
    constants::{BYTES_PER_KIB, Stopwatch},
    pipeline::RgbBuffer,
    presets::with_scoped_custom_lut,
    recipe::FilmRecipe,
};

const DECIMAL_BASE: usize = 10;
const PNG_EXTENSION_LOWER: &str = "png";
const JXL_EXTENSION_LOWER: &str = "jxl";

fn wants_16bit_or_tiff_output(output_path: &Path, bit_depth: OutputBitDepthArg) -> bool {
    bit_depth == OutputBitDepthArg::Bits16
        || output_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("tif") || e.eq_ignore_ascii_case("tiff"))
}

fn is_png_output_path(output_path: &Path) -> bool {
    output_path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(PNG_EXTENSION_LOWER))
}

fn is_jxl_output_path(output_path: &Path) -> bool {
    output_path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(JXL_EXTENSION_LOWER))
}

fn delivery_format_for_output_path(output_path: &Path) -> Option<PhotoDeliveryFormat> {
    output_path
        .extension()
        .and_then(|ext| ext.to_str())
        .and_then(PhotoDeliveryFormat::from_file_extension)
}

fn encode_photo_with_source_metadata(
    rgb: &RgbBuffer,
    format: PhotoDeliveryFormat,
    source_bytes: &[u8],
    recipe: &FilmRecipe,
    quality: u8,
    gain_map: Option<&FilmicIsoGainMap>,
) -> Result<Vec<u8>, String> {
    let exif = extract_source_photo_exif(source_bytes, recipe);
    let user_caption = crate::capture::exif_xmp::extract_user_caption_from_photo_xmp(source_bytes);
    let metadata = PhotoEmbedMetadata {
        exif: &exif,
        capture_time: extract_capture_timestamp_from_photo(source_bytes),
        recipe,
        stock_id: recipe.film_stock,
        user_caption: user_caption.as_deref(),
    };
    let format_label = match format {
        PhotoDeliveryFormat::Jpeg => "JPEG",
        PhotoDeliveryFormat::Webp => "WebP",
        PhotoDeliveryFormat::Jxl => "JPEG XL",
    };
    encode_finished_photo_with_gain_map(rgb, format, quality, &metadata, gain_map).map_err(|e| {
        format!(
            "{format_label} encoding failed: {}",
            crate::cli::sanitize_error(e)
        )
    })
}

fn encode_rgb8_png_with_source_metadata(
    buf: &RgbBuffer,
    source_bytes: &[u8],
    recipe: &FilmRecipe,
) -> Result<Vec<u8>, String> {
    let exif = extract_source_photo_exif(source_bytes, recipe);
    let user_caption = crate::capture::exif_xmp::extract_user_caption_from_photo_xmp(source_bytes);
    let metadata = PhotoEmbedMetadata {
        exif: &exif,
        capture_time: extract_capture_timestamp_from_photo(source_bytes),
        recipe,
        stock_id: recipe.film_stock,
        user_caption: user_caption.as_deref(),
    };
    let blobs = metadata.to_blobs().map_err(|e| {
        format!(
            "PNG EXIF/XMP serialization failed: {}",
            crate::cli::sanitize_error(e)
        )
    })?;
    let icc_profile = recipe.color_space.icc_profile_bytes();
    let img = img_codecs::Rgb8Image {
        pixels: &buf.pixels,
        width: buf.width,
        height: buf.height,
    };
    let payload = img_codecs::PhotoMetadataPayloads {
        exif_tiff: Some(&blobs.exif_tiff),
        xmp_packet: Some(blobs.xmp_packet.as_bytes()),
        icc_profile: Some(icc_profile),
    };
    img_codecs::encode_rgb8_png(img, recipe.color_space.into_codec(), &payload)
        .map_err(|e| format!("PNG encoding failed: {}", crate::cli::sanitize_error(e)))
}

/// Executes single image develop pipeline and writes the output JPEG or PNG file.
///
/// # Errors
///
/// Returns an error message if quality is out of range, input loading fails,
/// GPU processing fails, or writing the output file fails.
pub fn execute_develop(
    input_path: &Path,
    output_path: &Path,
    preset_opt: Option<&str>,
    recipe_path_opt: Option<&Path>,
    emulsion_args: &EmulsionOverrideArgs,
    quality: u8,
) -> Result<(), String> {
    execute_develop_with_lut(
        input_path,
        output_path,
        preset_opt,
        recipe_path_opt,
        None,
        emulsion_args,
        quality,
    )
}

/// Arguments for [`execute_develop_with_options`].
#[derive(Debug, Clone, Copy)]
pub struct SingleDevelopRequest<'a> {
    pub input_path: &'a Path,
    pub output_path: &'a Path,
    pub preset_opt: Option<&'a str>,
    pub recipe_path_opt: Option<&'a Path>,
    pub lut_path_opt: Option<&'a Path>,
    pub emulsion_args: &'a EmulsionOverrideArgs,
    pub quality: u8,
    pub as_json: bool,
}

/// Executes single image develop pipeline with an optional custom `.cube` 3D LUT.
///
/// # Errors
///
/// Returns an error message if quality is out of range, input or LUT loading fails,
/// GPU processing fails, EXIF/XMP embedding fails, or writing the output file fails.
pub fn execute_develop_with_lut(
    input_path: &Path,
    output_path: &Path,
    preset_opt: Option<&str>,
    recipe_path_opt: Option<&Path>,
    lut_path_opt: Option<&Path>,
    emulsion_args: &EmulsionOverrideArgs,
    quality: u8,
) -> Result<(), String> {
    execute_develop_with_options(&SingleDevelopRequest {
        input_path,
        output_path,
        preset_opt,
        recipe_path_opt,
        lut_path_opt,
        emulsion_args,
        quality,
        as_json: false,
    })
}

fn encode_single_develop_output_8bit(
    final_rgb: &RgbBuffer,
    gain_map: Option<&FilmicIsoGainMap>,
    output_path: &Path,
    source_bytes: &[u8],
    recipe: &FilmRecipe,
    quality: u8,
) -> Result<Vec<u8>, String> {
    if is_png_output_path(output_path) {
        encode_rgb8_png_with_source_metadata(final_rgb, source_bytes, recipe)
    } else if let Some(fmt @ (PhotoDeliveryFormat::Webp | PhotoDeliveryFormat::Jxl)) =
        delivery_format_for_output_path(output_path)
    {
        encode_photo_with_source_metadata(final_rgb, fmt, source_bytes, recipe, quality, gain_map)
    } else {
        encode_photo_with_source_metadata(
            final_rgb,
            PhotoDeliveryFormat::Jpeg,
            source_bytes,
            recipe,
            quality,
            gain_map,
        )
    }
}

fn validate_single_develop_request(req: &SingleDevelopRequest<'_>) -> Result<(), String> {
    if !(MIN_QUALITY..=MAX_QUALITY).contains(&req.quality) {
        return Err(format!(
            "Quality must be between {MIN_QUALITY} and {MAX_QUALITY}, got {}",
            req.quality
        ));
    }
    if req.preset_opt.is_some() && req.recipe_path_opt.is_some() {
        return Err(crate::cli::args::ERR_PRESET_RECIPE_MUTUALLY_EXCLUSIVE.to_string());
    }
    apply_emulsion_overrides(&mut FilmRecipe::default(), req.emulsion_args)?;
    if req.recipe_path_opt.is_none() && !req.input_path.exists() {
        return Err(format!(
            "Failed to read '{}': No such file or directory",
            req.input_path.display()
        ));
    }
    Ok(())
}

/// Develops a single input file according to `req`, inferring HDR float formats from output
/// extension (`.exr`, `.pfm`, `.hdr`).
///
/// # Errors
///
/// Returns a descriptive error string when inputs are invalid, reading fails,
/// GPU processing fails, EXIF/XMP embedding fails, or writing the output file fails.
pub fn execute_develop_with_options(req: &SingleDevelopRequest<'_>) -> Result<(), String> {
    execute_develop_with_format(req, infer_hdr_format_from_extension(req.output_path))
}

fn resolve_effective_path_for_format(
    output_path: &Path,
    explicit_format: Option<BatchOutputFormatArg>,
) -> Cow<'_, Path> {
    match explicit_format {
        Some(fmt) => Cow::Owned(output_path.with_extension(fmt.file_extension())),
        None => Cow::Borrowed(output_path),
    }
}

struct DevelopEncodeContext<'a> {
    output_path: &'a Path,
    source_bytes: &'a [u8],
    recipe: &'a FilmRecipe,
    emulsion_args: &'a EmulsionOverrideArgs,
    raw_overrides: CliRawDevelopOverrides,
    explicit_format: Option<BatchOutputFormatArg>,
    quality: u8,
}

fn render_single_develop_output_bytes(
    input: InputImage,
    ctx: &DevelopEncodeContext<'_>,
) -> Result<(Vec<u8>, u8, u32, u32, bool), String> {
    let bit_depth = match ctx.explicit_format {
        Some(
            BatchOutputFormatArg::Png16
            | BatchOutputFormatArg::Tiff16
            | BatchOutputFormatArg::Jxl16,
        ) => OutputBitDepthArg::Bits16,
        _ => ctx
            .emulsion_args
            .bit_depth
            .unwrap_or(OutputBitDepthArg::Bits8),
    };
    let effective_hdr = ctx.explicit_format.filter(|f| f.is_hdr_float());
    let encode_path = resolve_effective_path_for_format(ctx.output_path, ctx.explicit_format);
    if let Some(hdr_fmt) = effective_hdr {
        let (bytes, bits, w, h) = render_hdr_float_bytes(
            input,
            ctx.source_bytes,
            ctx.recipe,
            ctx.raw_overrides,
            hdr_fmt,
            ctx.quality,
            ctx.emulsion_args.strip_metadata,
        )?;
        Ok((bytes, bits, w, h, true))
    } else if wants_16bit_or_tiff_output(&encode_path, bit_depth) {
        let want_gm = is_jxl_output_path(&encode_path);
        let (final_rgb16, gain_map) =
            process_gpu_rgb16_with_gain_map(input, ctx.recipe, ctx.raw_overrides, want_gm)?;
        let exif = extract_source_photo_exif(ctx.source_bytes, ctx.recipe);
        let user_caption =
            crate::capture::exif_xmp::extract_user_caption_from_photo_xmp(ctx.source_bytes);
        let metadata = PhotoEmbedMetadata {
            exif: &exif,
            capture_time: extract_capture_timestamp_from_photo(ctx.source_bytes),
            recipe: ctx.recipe,
            stock_id: ctx.recipe.film_stock,
            user_caption: user_caption.as_deref(),
        };
        let bytes = encode_cli_photo_bytes_16bit(
            &final_rgb16,
            &encode_path,
            ctx.quality,
            &metadata,
            gain_map.as_ref(),
            None,
        )?;
        Ok((bytes, 16_u8, final_rgb16.width, final_rgb16.height, false))
    } else {
        let (final_rgb, scene_gm) =
            process_gpu_rgb_with_gain_map(input, ctx.recipe, ctx.raw_overrides)?;
        let bytes = encode_single_develop_output_8bit(
            &final_rgb,
            scene_gm.as_ref(),
            &encode_path,
            ctx.source_bytes,
            ctx.recipe,
            ctx.quality,
        )?;
        Ok((bytes, 8_u8, final_rgb.width, final_rgb.height, false))
    }
}

/// Develops a single input file according to `req` with an optional explicit [`BatchOutputFormatArg`]
/// override (supporting `.exr`, `.pfm`, `.hdr`, `f32` TIFF, `f16`/`f32` JXL, 16-bit PNG/TIFF/JXL,
/// and 8-bit JPEG/WebP/JXL/PNG).
///
/// # Errors
///
/// Returns a descriptive error string when inputs are invalid, reading fails,
/// GPU processing fails, encoding fails, or writing the output file fails.
pub fn execute_develop_with_format(
    req: &SingleDevelopRequest<'_>,
    explicit_format: Option<BatchOutputFormatArg>,
) -> Result<(), String> {
    let (_width, _height) = execute_develop_with_format_and_dims(req, explicit_format)?;
    Ok(())
}

/// Develops a single input file according to `req` with an optional explicit [`BatchOutputFormatArg`]
/// override and returns the exact rendered `(width, height)` in pixels.
///
/// # Errors
///
/// Returns a descriptive error string when inputs are invalid, `--demosaic` / `--hilite-*` is
/// passed for a non-RAW input, reading/decoding fails, grading fails, or writing fails.
pub fn execute_develop_with_format_and_dims(
    req: &SingleDevelopRequest<'_>,
    explicit_format: Option<BatchOutputFormatArg>,
) -> Result<(u32, u32), String> {
    validate_single_develop_request(req)?;
    let SingleDevelopRequest {
        input_path,
        output_path,
        preset_opt,
        recipe_path_opt,
        lut_path_opt,
        emulsion_args,
        quality,
        as_json,
    } = *req;
    let stopwatch = Stopwatch::start();
    let mut recipe = resolve_recipe(preset_opt, recipe_path_opt)?;
    let _validated_raw = resolve_cli_raw_develop_overrides_with_base(
        &emulsion_args.raw_develop,
        recipe.resolved_hlrecon_config(),
    )?;
    let DeferredCliOverrides {
        glass_filter,
        optical_mist,
    } = apply_emulsion_overrides_deferred(&mut recipe, emulsion_args)?;
    if let Some((mist_profile, mist_strength)) = optical_mist {
        recipe = recipe.with_optical_mist(mist_profile, mist_strength);
    }
    let source_bytes = fs::read(input_path).map_err(|e| {
        format!(
            "Failed to read '{}': {}",
            input_path.display(),
            crate::cli::sanitize_error(e)
        )
    })?;
    merge_preserved_photo_layers(input_path, &source_bytes, emulsion_args, &mut recipe)?;
    let raw_overrides = resolve_cli_raw_develop_overrides_with_base(
        &emulsion_args.raw_develop,
        recipe.resolved_hlrecon_config(),
    )?;
    let custom_lut = load_custom_lut(lut_path_opt)?;
    let input = load_input_from_bytes(&source_bytes, input_path)?;
    if !matches!(input, InputImage::Dng { .. }) {
        raw_overrides.reject_if_active(&format!("non-RAW input '{}'", input_path.display()))?;
    }
    apply_cli_auto_solvers(&input, emulsion_args, &mut recipe)?;
    let effective_recipe = apply_deferred_glass_filter_for_input(&recipe, &input, glass_filter);
    let encode_ctx = DevelopEncodeContext {
        output_path,
        source_bytes: &source_bytes,
        recipe: &effective_recipe,
        emulsion_args,
        raw_overrides,
        explicit_format,
        quality,
    };
    let (raw_output_bytes, effective_bits, out_width, out_height, is_hdr_float) =
        with_scoped_custom_lut(custom_lut.as_ref(), || {
            render_single_develop_output_bytes(input, &encode_ctx)
        })?;
    let output_bytes = if emulsion_args.strip_metadata && !is_hdr_float {
        img_meta::scrub_media_metadata_for_share(&raw_output_bytes)
            .map_err(|e| format!("Metadata scrubbing failed: {e}"))?
    } else {
        raw_output_bytes
    };
    write_developed_output_bytes(output_path, &output_bytes)?;
    if as_json {
        emit_single_develop_json_report(
            input_path,
            output_path,
            (out_width, out_height),
            output_bytes.len(),
            effective_bits,
            recipe.color_space.canonical_label(),
            stopwatch.elapsed_ms(),
        )?;
    }
    Ok((out_width, out_height))
}

fn emit_single_develop_json_report(
    input_path: &Path,
    output_path: &Path,
    (width, height): (u32, u32),
    bytes_written: usize,
    bit_depth: u8,
    color_space: &str,
    elapsed_ms: f32,
) -> Result<(), String> {
    let report = CliDevelopJsonReport {
        input: input_path.to_path_buf(),
        output: output_path.to_path_buf(),
        width,
        height,
        bytes_written,
        bit_depth,
        color_space: color_space.to_string(),
        elapsed_ms,
    };
    let json = serde_json::to_string_pretty(&report)
        .map_err(|e| format!("JSON serialization failed: {e}"))?;
    println!("{json}");
    Ok(())
}

fn write_developed_output_bytes(output_path: &Path, output_bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
    {
        fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Failed to create output directory '{}': {}",
                parent.display(),
                crate::cli::sanitize_error(e)
            )
        })?;
    }

    fs::write(output_path, output_bytes).map_err(|e| {
        format!(
            "Failed to write '{}': {}",
            output_path.display(),
            crate::cli::sanitize_error(e)
        )
    })?;

    let len_bytes = output_bytes.len();
    let whole_kb = len_bytes / BYTES_PER_KIB;
    let frac_kb = (len_bytes % BYTES_PER_KIB) * DECIMAL_BASE / BYTES_PER_KIB;
    eprintln!(
        "✓ Wrote {} ({whole_kb}.{frac_kb} KB)",
        output_path.display()
    );
    Ok(())
}
