//! Floating-point HDR image I/O (`.exr`, `.pfm`, `.hdr`, `f32` TIFF, `f16`/`f32` JXL) and
//! configurable CLI RAW demosaicing (`--demosaic`) & highlight reconstruction (`--hilite-*`).

use img_codecs::{
    ExrChromaticities, ExrCompressionMode, ExrSampleFormat, JxlHdrEncoding, JxlMetadata,
    PfmColorType, PhotoMetadataPayloads,
};
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use wide::f32x8;

use crate::{
    capture::{
        develop::{
            RawDevelopOptions, RawPreviewPlaneDomain, decode_raw_preview_plane_with_options,
        },
        exif_xmp::{
            PhotoEmbedMetadata, extract_capture_timestamp_from_photo, extract_source_photo_exif,
        },
    },
    cli::{
        args::BatchOutputFormatArg, emulsion::CliRawDevelopOverrides, io::InputImage,
        sanitize_error,
    },
    color_science::{
        OutputColorSpace,
        filmic_hdr::{
            FILMIC_HDR_HEADROOM_EPSILON, FilmicIsoGainMap, build_filmic_display_gain_map,
            build_filmic_scene_linear_gain_map, sanitize_filmic_hdr_headroom,
        },
        iec_61966_2_1_eotf,
    },
    constants::{
        RGB_CHANNELS, SRGB_EOTF_CUT, SRGB_EOTF_GAMMA, SRGB_EOTF_LINEAR_SLOPE, SRGB_EOTF_OFFSET,
        SRGB_EOTF_SCALE,
    },
    cpu_reference::{
        cpu_grade_display_rec2020_plane_to_rgb_f32, cpu_grade_float_plane_to_rgb_f32,
        cpu_grade_rgb_to_rgb_f32, cpu_grade_scene_rec2020_plane_to_rgb_f32,
    },
    pipeline::Rgb16Buffer,
    recipe::{FilmRecipe, HighlightReconstructConfig},
};

const PFM_HEADER_MIN_BYTES: usize = 3;
const RADIANCE_MAGIC_LONG: &[u8] = b"#?RADIANCE";
const RADIANCE_MAGIC_SHORT: &[u8] = b"#?RGBE";
const CHRM_MATCH_EPS: f32 = 2.0e-3;
const OUTPUT_BIT_DEPTH_16: u8 = 16;
const OUTPUT_BIT_DEPTH_32: u8 = 32;

/// Decoded floating-point scene-linear `Linear Rec.2020 (D65)` image payload from `.exr`, `.pfm`,
/// or `.hdr`.
#[derive(Debug, Clone)]
pub struct DecodedHdrFloatInput {
    pub linear_rec2020: Vec<[f32; RGB_CHANNELS]>,
    pub width: u32,
    pub height: u32,
    pub format_label: &'static str,
}

/// Returns `true` when `bytes` begins with a Netpbm Portable `FloatMap` (`PF` or `Pf`) header.
#[must_use]
pub fn is_pfm_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= PFM_HEADER_MIN_BYTES
        && bytes[0] == b'P'
        && matches!(bytes[1], b'F' | b'f')
        && bytes[2].is_ascii_whitespace()
}

/// Returns `true` when `bytes` begins with a Radiance RGBE (`.hdr`) signature.
#[must_use]
pub fn is_radiance_hdr_bytes(bytes: &[u8]) -> bool {
    bytes.starts_with(RADIANCE_MAGIC_LONG) || bytes.starts_with(RADIANCE_MAGIC_SHORT)
}

fn chrm_matches(a: ExrChromaticities, b: ExrChromaticities) -> bool {
    (a.red[0] - b.red[0]).abs() <= CHRM_MATCH_EPS
        && (a.red[1] - b.red[1]).abs() <= CHRM_MATCH_EPS
        && (a.green[0] - b.green[0]).abs() <= CHRM_MATCH_EPS
        && (a.green[1] - b.green[1]).abs() <= CHRM_MATCH_EPS
        && (a.blue[0] - b.blue[0]).abs() <= CHRM_MATCH_EPS
        && (a.blue[1] - b.blue[1]).abs() <= CHRM_MATCH_EPS
}

#[inline]
fn mul_mat3_row_major(
    m: &[[f32; RGB_CHANNELS]; RGB_CHANNELS],
    rgb: [f32; RGB_CHANNELS],
) -> [f32; RGB_CHANNELS] {
    [
        m[0][0] * rgb[0] + m[0][1] * rgb[1] + m[0][2] * rgb[2],
        m[1][0] * rgb[0] + m[1][1] * rgb[1] + m[1][2] * rgb[2],
        m[2][0] * rgb[0] + m[2][1] * rgb[1] + m[2][2] * rgb[2],
    ]
}

fn convert_exr_pixels_to_linear_rec2020(
    pixels: &mut [[f32; RGB_CHANNELS]],
    chromaticities: Option<ExrChromaticities>,
) {
    let Some(chrm) = chromaticities else {
        return;
    };
    let matrix = if chrm_matches(chrm, ExrChromaticities::SRGB_REC709_D65) {
        Some(&img_codecs::SRGB_TO_REC2020)
    } else if chrm_matches(chrm, ExrChromaticities::DISPLAY_P3_D65) {
        Some(&img_codecs::DISPLAY_P3_TO_REC2020)
    } else if chrm_matches(chrm, ExrChromaticities::ACES_AP1_D60) {
        Some(&yuv_log::AP1_TO_REC2020_MATRIX)
    } else {
        None
    };
    if let Some(mat) = matrix {
        for px in pixels {
            *px = mul_mat3_row_major(mat, *px);
        }
    }
}

/// Attempts to decode `bytes` if it is an `OpenEXR` (`.exr`), Portable `FloatMap` (`.pfm`), or
/// Radiance RGBE (`.hdr`) container, returning `Ok(None)` for other container types.
///
/// # Errors
///
/// Returns a descriptive error string when a recognized float header fails decoding.
pub fn try_decode_hdr_float_input(bytes: &[u8]) -> Result<Option<DecodedHdrFloatInput>, String> {
    if img_codecs::is_exr(bytes) {
        let mut decoded = img_codecs::decode_exr_to_linear_rgb(bytes)
            .map_err(|err| format!("Failed to decode OpenEXR input: {}", sanitize_error(err)))?;
        convert_exr_pixels_to_linear_rec2020(
            &mut decoded.pixels_linear_rgb,
            decoded.chromaticities,
        );
        return Ok(Some(DecodedHdrFloatInput {
            linear_rec2020: decoded.pixels_linear_rgb,
            width: decoded.width,
            height: decoded.height,
            format_label: "OpenEXR",
        }));
    }
    if is_pfm_bytes(bytes) {
        let decoded = img_codecs::decode_pfm(bytes)
            .map_err(|err| format!("Failed to decode PFM input: {}", sanitize_error(err)))?;
        let linear_rec2020 = match decoded.color_type {
            PfmColorType::Rgb => decoded.pixels,
            PfmColorType::Grayscale => decoded
                .pixels
                .into_iter()
                .map(|px| [px[0], px[0], px[0]])
                .collect(),
        };
        return Ok(Some(DecodedHdrFloatInput {
            linear_rec2020,
            width: decoded.width,
            height: decoded.height,
            format_label: "PFM",
        }));
    }
    if is_radiance_hdr_bytes(bytes) {
        let decoded = img_codecs::decode_radiance_hdr(bytes).map_err(|err| {
            format!(
                "Failed to decode Radiance HDR input: {}",
                sanitize_error(err)
            )
        })?;
        return Ok(Some(DecodedHdrFloatInput {
            linear_rec2020: decoded.pixels,
            width: decoded.width,
            height: decoded.height,
            format_label: "Radiance HDR",
        }));
    }
    Ok(None)
}

const SIMD_LANES: usize = 8;
#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_HDR_PIXELS: usize = 16_384;
#[cfg(not(target_arch = "wasm32"))]
const PARALLEL_HDR_CHUNK_PIXELS: usize = 4_096;
const EOTF_SAFE_LOG_FLOOR: f32 = 1.0e-7;

#[inline]
fn iec_eotf_extended_scalar(enc: f32) -> f32 {
    if !enc.is_finite() || enc <= 0.0 {
        return 0.0;
    }
    if enc <= 1.0 {
        iec_61966_2_1_eotf(enc)
    } else {
        ((enc + SRGB_EOTF_OFFSET) / SRGB_EOTF_SCALE).powf(SRGB_EOTF_GAMMA)
    }
}

#[inline]
fn iec_eotf_extended_simd(enc: f32x8) -> f32x8 {
    let pos = enc.max(f32x8::ZERO);
    let cut = f32x8::splat(SRGB_EOTF_CUT);
    let linear_branch = pos * f32x8::splat(1.0 / SRGB_EOTF_LINEAR_SLOPE);
    let base = ((pos + f32x8::splat(SRGB_EOTF_OFFSET)) * f32x8::splat(1.0 / SRGB_EOTF_SCALE))
        .max(f32x8::splat(EOTF_SAFE_LOG_FLOOR));
    let gamma_branch = (base.ln() * f32x8::splat(SRGB_EOTF_GAMMA)).exp();
    pos.simd_le(cut).select(linear_branch, gamma_branch)
}

fn convert_display_f32_chunk_to_linear_rec2020_simd(
    src: &[[f32; RGB_CHANNELS]],
    dst: &mut [[f32; RGB_CHANNELS]],
    mat: &[[f32; RGB_CHANNELS]; RGB_CHANNELS],
) {
    let (s_blocks, s_rem) = src.as_chunks::<SIMD_LANES>();
    let (d_blocks, d_rem) = dst.as_chunks_mut::<SIMD_LANES>();
    let m00 = f32x8::splat(mat[0][0]);
    let m01 = f32x8::splat(mat[0][1]);
    let m02 = f32x8::splat(mat[0][2]);
    let m10 = f32x8::splat(mat[1][0]);
    let m11 = f32x8::splat(mat[1][1]);
    let m12 = f32x8::splat(mat[1][2]);
    let m20 = f32x8::splat(mat[2][0]);
    let m21 = f32x8::splat(mat[2][1]);
    let m22 = f32x8::splat(mat[2][2]);

    for (sb, db) in s_blocks.iter().zip(d_blocks.iter_mut()) {
        let vr = iec_eotf_extended_simd(f32x8::from(
            sb.map(|p| if p[0].is_finite() { p[0].max(0.0) } else { 0.0 }),
        ));
        let vg = iec_eotf_extended_simd(f32x8::from(
            sb.map(|p| if p[1].is_finite() { p[1].max(0.0) } else { 0.0 }),
        ));
        let vb = iec_eotf_extended_simd(f32x8::from(
            sb.map(|p| if p[2].is_finite() { p[2].max(0.0) } else { 0.0 }),
        ));
        let or = (m00 * vr + m01 * vg + m02 * vb).max(f32x8::ZERO).to_array();
        let og = (m10 * vr + m11 * vg + m12 * vb).max(f32x8::ZERO).to_array();
        let ob = (m20 * vr + m21 * vg + m22 * vb).max(f32x8::ZERO).to_array();
        for lane in 0..SIMD_LANES {
            db[lane] = [or[lane], og[lane], ob[lane]];
        }
    }
    for (&px, out_px) in s_rem.iter().zip(d_rem.iter_mut()) {
        let lin = [
            iec_eotf_extended_scalar(px[0]),
            iec_eotf_extended_scalar(px[1]),
            iec_eotf_extended_scalar(px[2]),
        ];
        let rec2020 = mul_mat3_row_major(mat, lin);
        *out_px = [
            rec2020[0].max(0.0),
            rec2020[1].max(0.0),
            rec2020[2].max(0.0),
        ];
    }
}

/// Converts display-encoded floating-point RGB pixels (including extended HDR values `> 1.0`) in
/// `color_space` (`sRGB` or `Display P3`) to unbounded linear `Linear Rec.2020 (D65)` radiance
/// triples via `wide::f32x8` SIMD + Rayon.
#[must_use]
pub fn display_f32_plane_to_linear_rec2020(
    plane: &[[f32; RGB_CHANNELS]],
    color_space: OutputColorSpace,
) -> Vec<[f32; RGB_CHANNELS]> {
    let mat = match color_space {
        OutputColorSpace::Srgb => &img_codecs::SRGB_TO_REC2020,
        OutputColorSpace::DisplayP3 => &img_codecs::DISPLAY_P3_TO_REC2020,
    };
    let mut out = vec![[0.0_f32; RGB_CHANNELS]; plane.len()];
    #[cfg(not(target_arch = "wasm32"))]
    if plane.len() >= MIN_PARALLEL_HDR_PIXELS {
        plane
            .par_chunks(PARALLEL_HDR_CHUNK_PIXELS)
            .zip(out.par_chunks_mut(PARALLEL_HDR_CHUNK_PIXELS))
            .for_each(|(s, d)| convert_display_f32_chunk_to_linear_rec2020_simd(s, d, mat));
        return out;
    }
    convert_display_f32_chunk_to_linear_rec2020_simd(plane, &mut out, mat);
    out
}

/// Encodes a `Linear Rec.2020 (D65)` floating-point RGB plane into an HDR container
/// (`.exr`, `.pfm`, `.hdr`, `f32` TIFF, or `f16`/`f32` JXL), returning `(bytes, bit_depth)`.
///
/// # Errors
///
/// Returns an error string when `format` is not an HDR float format or encoding fails.
pub fn encode_hdr_float_output(
    linear_rec2020: &[[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    format: BatchOutputFormatArg,
    quality: u8,
    metadata: Option<&PhotoEmbedMetadata<'_>>,
    strip_metadata: bool,
) -> Result<(Vec<u8>, u8), String> {
    let blobs = match (strip_metadata, metadata) {
        (false, Some(meta)) => Some(meta.to_blobs().map_err(|e| {
            format!(
                "EXIF/XMP metadata serialization failed: {}",
                sanitize_error(e)
            )
        })?),
        _ => None,
    };
    match format {
        BatchOutputFormatArg::Exr => {
            let bytes = img_codecs::encode_linear_rgb_exr(
                linear_rec2020,
                width,
                height,
                ExrSampleFormat::Half16,
                ExrCompressionMode::Piz,
                Some(ExrChromaticities::REC2020_D65),
            )
            .map_err(|e| format!("OpenEXR (f16) encoding failed: {}", sanitize_error(e)))?;
            Ok((bytes, OUTPUT_BIT_DEPTH_16))
        }
        BatchOutputFormatArg::ExrF32 => {
            let bytes = img_codecs::encode_linear_rgb_exr(
                linear_rec2020,
                width,
                height,
                ExrSampleFormat::Float32,
                ExrCompressionMode::Piz,
                Some(ExrChromaticities::REC2020_D65),
            )
            .map_err(|e| format!("OpenEXR (f32) encoding failed: {}", sanitize_error(e)))?;
            Ok((bytes, OUTPUT_BIT_DEPTH_32))
        }
        BatchOutputFormatArg::Pfm => {
            let bytes = img_codecs::encode_pfm_rgb(linear_rec2020, width, height)
                .map_err(|e| format!("PFM encoding failed: {}", sanitize_error(e)))?;
            Ok((bytes, OUTPUT_BIT_DEPTH_32))
        }
        BatchOutputFormatArg::Hdr => {
            let bytes = img_codecs::encode_radiance_hdr(linear_rec2020, width, height)
                .map_err(|e| format!("Radiance HDR encoding failed: {}", sanitize_error(e)))?;
            Ok((bytes, OUTPUT_BIT_DEPTH_32))
        }
        BatchOutputFormatArg::TiffF32 => {
            let meta_payload = PhotoMetadataPayloads {
                exif_tiff: blobs.as_ref().map(|b| b.exif_tiff.as_slice()),
                xmp_packet: blobs.as_ref().map(|b| b.xmp_packet.as_bytes()),
                icc_profile: None,
            };
            let bytes = img_codecs::encode_linear_rec2020_tiff_f32(
                linear_rec2020,
                width,
                height,
                &meta_payload,
            )
            .map_err(|e| format!("32-bit float TIFF encoding failed: {}", sanitize_error(e)))?;
            Ok((bytes, OUTPUT_BIT_DEPTH_32))
        }
        BatchOutputFormatArg::JxlF16 => {
            let jxl_meta = JxlMetadata {
                icc_profile: None,
                exif_tiff: blobs.as_ref().map(|b| b.exif_tiff.as_slice()),
                xmp: blobs.as_ref().map(|b| b.xmp_packet.as_bytes()),
                ..JxlMetadata::default()
            };
            let bytes = img_codecs::encode_linear_rec2020_jxl_hdr(
                linear_rec2020,
                width,
                height,
                quality,
                JxlHdrEncoding::PqF16,
                jxl_meta,
            )
            .map_err(|e| format!("HDR PQ f16 JXL encoding failed: {}", sanitize_error(e)))?;
            Ok((bytes, OUTPUT_BIT_DEPTH_16))
        }
        BatchOutputFormatArg::JxlF32 => {
            let jxl_meta = JxlMetadata {
                icc_profile: None,
                exif_tiff: blobs.as_ref().map(|b| b.exif_tiff.as_slice()),
                xmp: blobs.as_ref().map(|b| b.xmp_packet.as_bytes()),
                ..JxlMetadata::default()
            };
            let bytes = img_codecs::encode_linear_rec2020_jxl_hdr(
                linear_rec2020,
                width,
                height,
                quality,
                JxlHdrEncoding::LinearF32Lossless,
                jxl_meta,
            )
            .map_err(|e| format!("HDR Linear f32 JXL encoding failed: {}", sanitize_error(e)))?;
            Ok((bytes, OUTPUT_BIT_DEPTH_32))
        }
        other => Err(format!(
            "Internal error: {other:?} is not an HDR float output format"
        )),
    }
}

/// Processes an [`InputImage`] end-to-end into an unquantized 32-bit floating-point graded plane
/// `(pixels, width, height)` in `recipe.color_space`, honoring optional `--demosaic` / `--hilite-*`
/// overrides across the full scene-linear Stage-3 / profile-table pipeline.
///
/// # Errors
///
/// Returns an error string if RAW decoding or `--demosaic` validation fails.
pub fn process_gpu_rgb_f32(
    input: InputImage,
    recipe: &FilmRecipe,
    raw_overrides: CliRawDevelopOverrides,
) -> Result<(Vec<[f32; RGB_CHANNELS]>, u32, u32), String> {
    let mut export_recipe = recipe.without_range_isolation_preview();
    if let Some(hl_cfg) = raw_overrides.hlrecon {
        export_recipe.highlight_reconstruct = HighlightReconstructConfig::from_raw_develop(hl_cfg);
    }
    let stock_id = export_recipe.film_stock;
    let raw_opts = RawDevelopOptions::with_demosaic(raw_overrides.demosaic);
    match input {
        InputImage::Dng { file_bytes, .. } => {
            let decoded = decode_raw_preview_plane_with_options(
                &file_bytes,
                &export_recipe,
                u32::MAX,
                raw_opts,
            )
            .map_err(|e| format!("RAW float decode failed: {}", sanitize_error(e)))?;
            let effective = if decoded.pre_ca_applied {
                FilmRecipe {
                    chromatic_aberration_amount: 0.0,
                    ..export_recipe
                }
            } else {
                export_recipe
            };
            let plane_f32 = match decoded.domain {
                RawPreviewPlaneDomain::SceneLinearRec2020 => {
                    cpu_grade_scene_rec2020_plane_to_rgb_f32(
                        decoded.plane,
                        decoded.size.width,
                        decoded.size.height,
                        &effective,
                        stock_id,
                        decoded.dng_noise,
                    )
                }
                RawPreviewPlaneDomain::DisplaySrgb => cpu_grade_float_plane_to_rgb_f32(
                    decoded.plane,
                    decoded.size.width,
                    decoded.size.height,
                    &effective,
                    stock_id,
                    decoded.dng_noise,
                ),
            };
            Ok((plane_f32, decoded.size.width, decoded.size.height))
        }
        InputImage::SceneLinearRec2020 {
            linear_rec2020,
            width,
            height,
        } => {
            let raw_recipe = export_recipe.for_raw_input();
            let plane_f32 = cpu_grade_scene_rec2020_plane_to_rgb_f32(
                linear_rec2020,
                width,
                height,
                &raw_recipe,
                stock_id,
                None,
            );
            Ok((plane_f32, width, height))
        }
        InputImage::WideGamutRec2020 {
            display_rec2020,
            width,
            height,
        } => {
            let plane_f32 = cpu_grade_display_rec2020_plane_to_rgb_f32(
                display_rec2020,
                width,
                height,
                &export_recipe,
                stock_id,
                None,
            );
            Ok((plane_f32, width, height))
        }
        InputImage::Rgb {
            rgb_pixels,
            width,
            height,
        } => {
            let rgb_recipe = export_recipe.for_rgb_input();
            let plane_f32 =
                cpu_grade_rgb_to_rgb_f32(&rgb_pixels, width, height, &rgb_recipe, stock_id);
            Ok((plane_f32, width, height))
        }
    }
}

/// Quantizes a `[0.0, 1.0]` `f32` SDR display plane to packed `RGB8` and synthesizes an optional
/// ISO/TS 21496-1 [`FilmicIsoGainMap`] (grounded in `scene_rec2020` when present, else display
/// shoulder headroom) whenever `recipe.hdr_headroom > 0.0`.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] rounded f32 channel fits losslessly in u8"
)]
pub fn synthesize_gain_map_for_f32_sdr_base(
    scene_rec2020: Option<&[[f32; RGB_CHANNELS]]>,
    sdr_f32: &[[f32; RGB_CHANNELS]],
    (width, height): (u32, u32),
    recipe: &FilmRecipe,
) -> Option<FilmicIsoGainMap> {
    if sanitize_filmic_hdr_headroom(recipe.hdr_headroom) < FILMIC_HDR_HEADROOM_EPSILON
        || width == 0
        || height == 0
    {
        return None;
    }
    let px_count = (width as usize).checked_mul(height as usize)?;
    if sdr_f32.len() < px_count {
        return None;
    }
    let to_u8 = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut sdr_u8 = vec![0_u8; px_count.saturating_mul(RGB_CHANNELS)];
    for (src, dst) in sdr_f32[..px_count]
        .iter()
        .zip(sdr_u8.as_chunks_mut::<RGB_CHANNELS>().0)
    {
        dst[0] = to_u8(src[0]);
        dst[1] = to_u8(src[1]);
        dst[2] = to_u8(src[2]);
    }
    if let Some(scene) = scene_rec2020
        && scene.len() >= px_count
    {
        return build_filmic_scene_linear_gain_map(
            &scene[..px_count],
            &sdr_u8,
            width,
            height,
            recipe.exposure_compensation,
            recipe.color_space,
            recipe.hdr_headroom,
        );
    }
    build_filmic_display_gain_map(
        &sdr_u8,
        width,
        height,
        recipe.color_space,
        recipe.hdr_headroom,
    )
}

/// Processes an [`InputImage`] into a genuine 16-bit SDR [`Rgb16Buffer`] (zero 8-bit truncation,
/// preserving smooth highlight roll-off without clipping) plus an optional pre-tonemap
/// ISO/TS 21496-1 [`FilmicIsoGainMap`] when `want_gain_map && recipe.hdr_headroom > 0.0`.
///
/// # Errors
///
/// Returns an error string when RAW decoding or 16-bit quantization fails.
pub fn process_gpu_rgb16_with_gain_map(
    input: InputImage,
    recipe: &FilmRecipe,
    raw_overrides: CliRawDevelopOverrides,
    want_gain_map: bool,
) -> Result<(Rgb16Buffer, Option<FilmicIsoGainMap>), String> {
    let need_gm = want_gain_map
        && sanitize_filmic_hdr_headroom(recipe.hdr_headroom) >= FILMIC_HDR_HEADROOM_EPSILON;
    let mut sdr_recipe = FilmRecipe {
        hdr_headroom: 0.0,
        ..recipe.without_range_isolation_preview()
    };
    if let Some(hl_cfg) = raw_overrides.hlrecon {
        sdr_recipe.highlight_reconstruct = HighlightReconstructConfig::from_raw_develop(hl_cfg);
    }
    let stock_id = sdr_recipe.film_stock;
    let raw_opts = RawDevelopOptions::with_demosaic(raw_overrides.demosaic);
    let (plane_f32, width, height, scene_gm_plane) = match input {
        InputImage::Dng { file_bytes, .. } => {
            let decoded =
                decode_raw_preview_plane_with_options(&file_bytes, &sdr_recipe, u32::MAX, raw_opts)
                    .map_err(|e| format!("RAW float decode failed: {}", sanitize_error(e)))?;
            let effective = if decoded.pre_ca_applied {
                FilmRecipe {
                    chromatic_aberration_amount: 0.0,
                    ..sdr_recipe
                }
            } else {
                sdr_recipe
            };
            let (w, h) = (decoded.size.width, decoded.size.height);
            match decoded.domain {
                RawPreviewPlaneDomain::SceneLinearRec2020 => {
                    let scene_copy = need_gm.then(|| decoded.plane.clone());
                    let graded = cpu_grade_scene_rec2020_plane_to_rgb_f32(
                        decoded.plane,
                        w,
                        h,
                        &effective,
                        stock_id,
                        decoded.dng_noise,
                    );
                    (graded, w, h, scene_copy)
                }
                RawPreviewPlaneDomain::DisplaySrgb => {
                    let graded = cpu_grade_float_plane_to_rgb_f32(
                        decoded.plane,
                        w,
                        h,
                        &effective,
                        stock_id,
                        decoded.dng_noise,
                    );
                    (graded, w, h, None)
                }
            }
        }
        InputImage::SceneLinearRec2020 {
            linear_rec2020,
            width,
            height,
        } => {
            let scene_copy = need_gm.then(|| linear_rec2020.clone());
            let raw_recipe = sdr_recipe.for_raw_input();
            let graded = cpu_grade_scene_rec2020_plane_to_rgb_f32(
                linear_rec2020,
                width,
                height,
                &raw_recipe,
                stock_id,
                None,
            );
            (graded, width, height, scene_copy)
        }
        other => {
            let (graded, w, h) = process_gpu_rgb_f32(other, &sdr_recipe, raw_overrides)?;
            (graded, w, h, None)
        }
    };
    let gain_map = if need_gm {
        synthesize_gain_map_for_f32_sdr_base(
            scene_gm_plane.as_deref(),
            &plane_f32,
            (width, height),
            recipe,
        )
    } else {
        None
    };
    let rgb16 =
        Rgb16Buffer::from_rgb_f32_plane(width, height, &plane_f32).map_err(|e| e.to_string())?;
    Ok((rgb16, gain_map))
}

/// Grades `input` into a `Linear Rec.2020 (D65)` floating-point plane and encodes the requested
/// HDR float container, returning `(encoded_bytes, bit_depth, width, height)`.
///
/// # Errors
///
/// Returns a descriptive error string when decoding, grading, or HDR container encoding fails.
pub fn render_hdr_float_bytes(
    input: InputImage,
    source_bytes: &[u8],
    recipe: &FilmRecipe,
    raw_overrides: CliRawDevelopOverrides,
    format: BatchOutputFormatArg,
    quality: u8,
    strip_metadata: bool,
) -> Result<(Vec<u8>, u8, u32, u32), String> {
    let (graded_f32, width, height) = process_gpu_rgb_f32(input, recipe, raw_overrides)?;
    let linear_rec2020 = display_f32_plane_to_linear_rec2020(&graded_f32, recipe.color_space);
    let exif = extract_source_photo_exif(source_bytes, recipe);
    let user_caption = crate::capture::exif_xmp::extract_user_caption_from_photo_xmp(source_bytes);
    let metadata = PhotoEmbedMetadata {
        exif: &exif,
        capture_time: extract_capture_timestamp_from_photo(source_bytes),
        recipe,
        stock_id: recipe.film_stock,
        user_caption: user_caption.as_deref(),
    };
    let (bytes, bits) = encode_hdr_float_output(
        &linear_rec2020,
        width,
        height,
        format,
        quality,
        Some(&metadata),
        strip_metadata,
    )?;
    Ok((bytes, bits, width, height))
}

/// Decodes and develops a floating-point HDR container (`.exr`, `.pfm`, `.hdr`) into an 8-bit
/// [`crate::pipeline::RgbBuffer`] ready for photo border framing, returning `Ok(None)` for
/// non-HDR-float containers.
///
/// # Errors
///
/// Returns an error if `--demosaic` / `--hilite-*` overrides are active on this non-RAW input or
/// if HDR decoding fails.
pub fn develop_hdr_float_for_framing(
    file_bytes: &[u8],
    recipe: &FilmRecipe,
    stock_id: Option<crate::presets::FilmStockId>,
    glass_filter: Option<crate::color_science::SpectralGlassFilter>,
    raw_overrides: CliRawDevelopOverrides,
) -> Result<Option<(crate::pipeline::RgbBuffer, FilmRecipe)>, String> {
    let Some(hdr) = try_decode_hdr_float_input(file_bytes)? else {
        return Ok(None);
    };
    raw_overrides.reject_if_active(&format!("{} float input", hdr.format_label))?;
    let mut eff_recipe = recipe.without_range_isolation_preview().for_raw_input();
    if let Some(flt) = glass_filter {
        if flt == crate::color_science::SpectralGlassFilter::DidymiumSodiumNotch {
            eff_recipe.spectral_glass_filter = flt;
        } else {
            eff_recipe.spectral_glass_filter = crate::color_science::SpectralGlassFilter::None;
            flt.apply_to_recipe_matrix(&mut eff_recipe);
        }
    }
    let lut = crate::presets::resolve_active_lut(stock_id).map(|l| l.floats);
    let (pixels, _backend) =
        crate::pipeline::grading::grade_scene_rec2020_plane_owned_with_noise_or_fallback(
            hdr.linear_rec2020,
            hdr.width,
            hdr.height,
            &eff_recipe,
            lut.as_deref().map(Vec::as_slice),
            stock_id,
            None,
        );
    Ok(Some((
        crate::pipeline::RgbBuffer {
            width: hdr.width,
            height: hdr.height,
            pixels,
        },
        eff_recipe,
    )))
}
