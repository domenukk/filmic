//! Direct zero-`rawloader` single-IFD 16-bit LE Bayer DNG decoder (`Compression = 1/8/32946`,
//! `Predictor = 1/2`), delegating tag scanning to [`tags`].

mod tags;

use dng_io::{RawCfa as CFA, RawImage, RawImageData, RawOrientation as Orientation};
use flate2::Decompress;
use tags::{
    COMPRESSION_DEFLATE, COMPRESSION_NONE, COMPRESSION_OLD_DEFLATE, FastIfd0Tags, INLINE_BYTES,
    LeEntry, MAX_DIMENSION, MAX_MOSAIC_SAMPLES, MAX_RAWLOADER_CM_LEN, PHOTOMETRIC_CFA,
    PLANAR_CONTIGUOUS, PREDICTOR_HORIZONTAL, PREDICTOR_NONE, RGB_LEN, SAMPLE_BITS_16,
    SAMPLE_FORMAT_UINT, SINGLE_COMPONENT, TYPE_BYTE, TYPE_UNDEFINED, U16_BYTES, parse_cfa_name,
    parse_single_le_ifd0, read_mat3_exif, read_vec3_exif, try_u32_into,
};

use super::deflate_dng::{collect_compressed_strips, inflate_strip, inflate_strip_exact};
use crate::{
    capture::error::{CaptureError, CaptureErrorKind},
    constants::CFA_CHANNELS,
    pipeline::dng_opcode::{
        DngCalibrationInput, DngColorCalibration, DngGainMapOpcode, DngOpcodeLists, ILLUMINANT_D50,
        ILLUMINANT_D50_MARKER, ILLUMINANT_D65_MARKER, PRECOMPUTED_CAM_TO_SRGB_MARKER,
        RAWLOADER_DEFAULT_XYZ_TO_CAM, parse_dng_opcode_slice, solve_dng_color_calibration,
    },
};

#[inline]
fn undo_predictor2_u16_rows_seq(samples: &mut [u16], width: usize) {
    if width <= 1 {
        return;
    }
    for row in samples.chunks_exact_mut(width) {
        let mut acc = row[0];
        for slot in &mut row[1..] {
            acc = acc.wrapping_add(*slot);
            *slot = acc;
        }
    }
}

fn undo_predictor2_u16_parallel(samples: &mut [u16], width: usize) {
    if width <= 1 {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        samples
            .par_chunks_exact_mut(width)
            .for_each(|row| undo_predictor2_u16_rows_seq(row, width));
    }
    #[cfg(target_arch = "wasm32")]
    {
        undo_predictor2_u16_rows_seq(samples, width);
    }
}

#[cfg(not(target_endian = "little"))]
fn swap_le_words_in_place(samples: &mut [u16]) {
    for s in samples {
        *s = u16::from_le(*s);
    }
}

fn decode_uncompressed_strips_direct(
    strips: &[&[u8]],
    width: usize,
    height: usize,
    undo_pred2: bool,
) -> Option<Vec<u16>> {
    let pixel_count = width.checked_mul(height)?;
    let expected_bytes = pixel_count.checked_mul(U16_BYTES)?;
    let total_strip_bytes: usize = strips.iter().map(|s| s.len()).sum();
    if total_strip_bytes != expected_bytes {
        return None;
    }
    let mut samples = vec![0_u16; pixel_count];
    {
        let dst_bytes: &mut [u8] = bytemuck::cast_slice_mut(&mut samples);
        let mut pos = 0_usize;
        for &strip in strips {
            dst_bytes[pos..pos + strip.len()].copy_from_slice(strip);
            pos += strip.len();
        }
    }
    #[cfg(not(target_endian = "little"))]
    swap_le_words_in_place(&mut samples);
    if undo_pred2 {
        undo_predictor2_u16_parallel(&mut samples, width);
    }
    Some(samples)
}

fn decode_deflate_strips_direct(
    strips: &[&[u8]],
    width: usize,
    height: usize,
    rows_per_strip: Option<u32>,
    undo_pred2: bool,
) -> Result<Vec<u16>, CaptureError> {
    let pixel_count = width * height;
    let expected_bytes = pixel_count * U16_BYTES;
    let mut samples = vec![0_u16; pixel_count];

    let uniform_strip_samples = rows_per_strip
        .and_then(try_u32_into::<usize>)
        .filter(|&rps| rps > 0 && strips.len() > 1)
        .and_then(|rps| rps.checked_mul(width))
        .filter(|&chunk_samples| pixel_count.div_ceil(chunk_samples) == strips.len());

    if let Some(chunk_samples) = uniform_strip_samples {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use rayon::prelude::*;
            samples
                .par_chunks_mut(chunk_samples)
                .zip(strips.par_iter().copied())
                .try_for_each_init(
                    || Decompress::new(true),
                    |decomp, (dst_chunk, compressed)| -> Result<(), CaptureError> {
                        let dst_bytes: &mut [u8] = bytemuck::cast_slice_mut(dst_chunk);
                        inflate_strip_exact(decomp, compressed, dst_bytes)?;
                        #[cfg(not(target_endian = "little"))]
                        swap_le_words_in_place(dst_chunk);
                        if undo_pred2 {
                            undo_predictor2_u16_rows_seq(dst_chunk, width);
                        }
                        Ok(())
                    },
                )?;
            return Ok(samples);
        }
        #[cfg(target_arch = "wasm32")]
        {
            let mut decomp = Decompress::new(true);
            for (dst_chunk, &compressed) in samples.chunks_mut(chunk_samples).zip(strips.iter()) {
                let dst_bytes: &mut [u8] = bytemuck::cast_slice_mut(dst_chunk);
                inflate_strip_exact(&mut decomp, compressed, dst_bytes)?;
                if undo_pred2 {
                    undo_predictor2_u16_rows_seq(dst_chunk, width);
                }
            }
            return Ok(samples);
        }
    }

    // Single-strip or non-uniform strip fallback: inflate into one contiguous buffer, then undo
    // horizontal prediction across rows in parallel.
    let mut raw_bytes = Vec::with_capacity(expected_bytes + 1);
    let mut decomp = Decompress::new(true);
    for &compressed in strips {
        let remaining = expected_bytes.saturating_sub(raw_bytes.len());
        inflate_strip(&mut decomp, compressed, &mut raw_bytes, remaining)?;
    }
    if raw_bytes.len() != expected_bytes {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            format!(
                "DNG Deflate uncompressed byte length {} does not match expected {expected_bytes} for {width}x{height}",
                raw_bytes.len()
            ),
        ));
    }
    bytemuck::cast_slice_mut::<u16, u8>(&mut samples).copy_from_slice(&raw_bytes);
    drop(raw_bytes);
    #[cfg(not(target_endian = "little"))]
    swap_le_words_in_place(&mut samples);
    if undo_pred2 {
        undo_predictor2_u16_parallel(&mut samples, width);
    }
    Ok(samples)
}

fn parse_4phase_levels_f32(entry: &LeEntry, bytes: &[u8]) -> Option<[f32; CFA_CHANNELS]> {
    if entry.count == 0 {
        return None;
    }
    if entry.count == 1 {
        let v0 = entry.f32_exif_at(bytes, 0)?;
        return (v0.is_finite() && v0 >= 0.0).then_some([v0; CFA_CHANNELS]);
    }
    if entry.count < CFA_CHANNELS {
        let v0 = entry.f32_exif_at(bytes, 0)?;
        let v1 = entry.f32_exif_at(bytes, 1).unwrap_or(v0);
        return (v0.is_finite() && v0 >= 0.0 && v1.is_finite() && v1 >= 0.0)
            .then_some([v0, v1, v0, v1]);
    }
    let mut out = [0.0_f32; CFA_CHANNELS];
    for (i, slot) in out.iter_mut().enumerate() {
        let v = entry.f32_exif_at(bytes, i)?;
        if !v.is_finite() || v < 0.0 {
            return None;
        }
        *slot = v;
    }
    Some(out)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "matching rawloader DngDecoder::get_blacklevels f32 -> u16 conversion while preserving exact f32 in black_levels_f32"
)]
fn quantize_levels_u16(levels: [f32; CFA_CHANNELS]) -> [u16; CFA_CHANNELS] {
    levels.map(|v| v.clamp(0.0, 65_535.0) as u16)
}

fn build_ifd0_calibration_input(
    tags: &FastIfd0Tags,
    bytes: &[u8],
    fallback_wb_coeffs: [f32; CFA_CHANNELS],
) -> DngCalibrationInput {
    let mat = |opt: Option<LeEntry>| opt.and_then(|e| read_mat3_exif(&e, bytes));
    let vec3 = |opt: Option<LeEntry>| opt.and_then(|e| read_vec3_exif(&e, bytes));
    DngCalibrationInput {
        calib_illum_1: tags.calib_illum_1,
        calib_illum_2: tags.calib_illum_2,
        color_matrix_1: mat(tags.color_matrix_1),
        color_matrix_2: mat(tags.color_matrix_2),
        forward_matrix_1: mat(tags.forward_matrix_1),
        forward_matrix_2: mat(tags.forward_matrix_2),
        camera_calib_1: mat(tags.camera_calib_1),
        camera_calib_2: mat(tags.camera_calib_2),
        analog_balance: vec3(tags.analog_balance),
        as_shot_neutral: vec3(tags.as_shot_neutral),
        as_shot_white_xy: tags
            .as_shot_white_xy
            .and_then(|xy| Some([xy.f32_exif_at(bytes, 0)?, xy.f32_exif_at(bytes, 1)?])),
        baseline_exposure_ev: tags
            .baseline_exposure
            .filter(|e| e.count == 1)
            .and_then(|e| e.f32_exif_at(bytes, 0)),
        fallback_wb_coeffs,
    }
}

fn enrich_calibration_from_ifd0(
    tags: &FastIfd0Tags,
    bytes: &[u8],
    image: &mut RawImage,
) -> DngColorCalibration {
    let input = build_ifd0_calibration_input(tags, bytes, image.wb_coeffs);
    let mut solved = solve_dng_color_calibration(&input);
    if let Some(code) = tags.orientation
        && let Ok(orient) = dng_io::DngOrientation::from_tag_value(code)
    {
        solved.source_orientation = orient;
    }
    image.xyz_to_cam[3][0] = solved.baseline_exposure_ev;

    let wb_usable = image.wb_coeffs[..RGB_LEN]
        .iter()
        .all(|c| c.is_finite() && *c > 0.0);
    if !wb_usable && (input.as_shot_neutral.is_some() || input.as_shot_white_xy.is_some()) {
        image.wb_coeffs = [
            solved.wb_gains[0],
            solved.wb_gains[1],
            solved.wb_gains[2],
            f32::NAN,
        ];
    }

    if solved.has_camera_matrix {
        image.xyz_to_cam[0] = solved.cam_to_srgb_d65[0];
        image.xyz_to_cam[1] = solved.cam_to_srgb_d65[1];
        image.xyz_to_cam[2] = solved.cam_to_srgb_d65[2];
        image.xyz_to_cam[3][2] = PRECOMPUTED_CAM_TO_SRGB_MARKER;
    } else if let Some(illum) = tags.calib_illum_1.or(tags.calib_illum_2) {
        image.xyz_to_cam[3][2] = if illum == ILLUMINANT_D50 {
            ILLUMINANT_D50_MARKER
        } else {
            ILLUMINANT_D65_MARKER
        };
    }
    solved
}

fn extract_ifd0_opcode_lists(tags: &FastIfd0Tags, bytes: &[u8]) -> DngOpcodeLists {
    let mut lists = DngOpcodeLists::default();
    for (stage, opt) in [
        (1, tags.opcode_list_1),
        (2, tags.opcode_list_2),
        (3, tags.opcode_list_3),
    ] {
        if let Some(slice) = opt
            .filter(|e| {
                matches!(e.field_type, TYPE_BYTE | TYPE_UNDEFINED) && e.count > INLINE_BYTES
            })
            .and_then(|e| e.value_slice(bytes))
        {
            lists.extend_stage(stage, parse_dng_opcode_slice(slice));
        }
    }
    lists
}

struct InitialRawloaderCalib {
    wb_coeffs: [f32; CFA_CHANNELS],
    xyz_to_cam: [[f32; 3]; 4],
    crops: [usize; CFA_CHANNELS],
}

fn build_initial_rawloader_fields(
    tags: &FastIfd0Tags,
    bytes: &[u8],
    width: usize,
    height: usize,
) -> Option<InitialRawloaderCalib> {
    let wb_coeffs = if let Some(asn) = tags.as_shot_neutral {
        if asn.count < RGB_LEN {
            return None;
        }
        [
            1.0 / asn.f32_rawloader_at(bytes, 0)?,
            1.0 / asn.f32_rawloader_at(bytes, 1)?,
            1.0 / asn.f32_rawloader_at(bytes, 2)?,
            f32::NAN,
        ]
    } else {
        [f32::NAN; CFA_CHANNELS]
    };
    let xyz_to_cam = if let Some(cm_entry) = tags.color_matrix_2.or(tags.color_matrix_1) {
        if cm_entry.count > MAX_RAWLOADER_CM_LEN {
            return None;
        }
        let mut mat = [[0.0_f32; RGB_LEN]; CFA_CHANNELS];
        for i in 0..cm_entry.count {
            mat[i / RGB_LEN][i % RGB_LEN] = cm_entry.f32_rawloader_at(bytes, i)?;
        }
        mat
    } else {
        let [r0, r1, r2] = RAWLOADER_DEFAULT_XYZ_TO_CAM;
        [r0, r1, r2, [0.0, 0.0, 0.0]]
    };
    let crops = if let Some(aa) = tags.active_area {
        let vals = aa.read_u32_vec(bytes)?;
        let [t32, l32, b32, r32, ..] = vals.as_slice() else {
            return None;
        };
        let (top, left): (usize, usize) = (try_u32_into(*t32)?, try_u32_into(*l32)?);
        let (bottom, right): (usize, usize) = (try_u32_into(*b32)?, try_u32_into(*r32)?);
        if right > width || bottom > height || left >= right || top >= bottom {
            return None;
        }
        [top, width - right, height - bottom, left]
    } else {
        [0; CFA_CHANNELS]
    };
    Some(InitialRawloaderCalib {
        wb_coeffs,
        xyz_to_cam,
        crops,
    })
}

struct ValidatedFastGeometry {
    width: usize,
    height: usize,
    cfa_name: &'static str,
    whitelevels_f32: [f32; CFA_CHANNELS],
    blacklevels_f32: [f32; CFA_CHANNELS],
}

fn validate_fast_geometry_and_levels(
    tags: &FastIfd0Tags,
    bytes: &[u8],
) -> Option<ValidatedFastGeometry> {
    if tags.subfile_type.unwrap_or(0) != 0
        || tags.photometric != Some(PHOTOMETRIC_CFA)
        || tags.samples_per_pixel.unwrap_or(SINGLE_COMPONENT) != SINGLE_COMPONENT
        || tags.planar_config.unwrap_or(PLANAR_CONTIGUOUS) != PLANAR_CONTIGUOUS
        || tags.sample_format.unwrap_or(SAMPLE_FORMAT_UINT) != SAMPLE_FORMAT_UINT
    {
        return None;
    }
    let bps_vals = tags.bits_per_sample?.read_u32_vec(bytes)?;
    if bps_vals.is_empty() || bps_vals.iter().any(|&b| b != SAMPLE_BITS_16) {
        return None;
    }
    let (width, height): (usize, usize) = (try_u32_into(tags.width?)?, try_u32_into(tags.height?)?);
    if width == 0
        || height == 0
        || width > MAX_DIMENSION
        || height > MAX_DIMENSION
        || width.checked_mul(height)? > MAX_MOSAIC_SAMPLES
    {
        return None;
    }
    if let Some(rep) = tags.cfa_repeat_dim
        && rep.read_u32_vec(bytes)?.as_slice() != [2, 2]
    {
        return None;
    }
    let cfa_pat_entry = tags.cfa_pattern.filter(|e| e.count == CFA_CHANNELS)?;
    let v = cfa_pat_entry.read_u32_vec(bytes)?;
    let cfa_pat_u8 = [
        try_u32_into(v[0])?,
        try_u32_into(v[1])?,
        try_u32_into(v[2])?,
        try_u32_into(v[3])?,
    ];
    let cfa_name = parse_cfa_name(&cfa_pat_u8)?;
    let whitelevels_f32 = parse_4phase_levels_f32(&tags.white_level?, bytes)?;
    (!whitelevels_f32.iter().any(|&w| w > 65_535.5)).then_some(())?;
    let blacklevels_f32 = parse_4phase_levels_f32(&tags.black_level?, bytes)?;
    Some(ValidatedFastGeometry {
        width,
        height,
        cfa_name,
        whitelevels_f32,
        blacklevels_f32,
    })
}

pub(super) struct FastDecodedFilmicDng {
    pub(super) image: RawImage,
    pub(super) opcodes: DngOpcodeLists,
    pub(super) black_levels_f32: [f32; CFA_CHANNELS],
    pub(super) white_levels_f32: [f32; CFA_CHANNELS],
    pub(super) color_calib: DngColorCalibration,
}

/// Attempts the direct zero-copy / parallel-inflate Filmic DNG fast-path returning full 4-phase
/// rational `f32` black/white levels, separated `OpcodeList1/2/3`, and solved `DngColorCalibration`.
pub(super) fn try_decode_fast_filmic_dng_full(
    bytes: &[u8],
) -> Option<Result<FastDecodedFilmicDng, CaptureError>> {
    let tags = parse_single_le_ifd0(bytes)?;
    let geom = validate_fast_geometry_and_levels(&tags, bytes)?;
    let make = tags.make?.trimmed_utf8_str(bytes)?.to_owned();
    let model = tags.model?.trimmed_utf8_str(bytes)?.to_owned();
    let orientation = tags
        .orientation
        .map_or(Orientation::Unknown, Orientation::from_u16);
    let init_calib = build_initial_rawloader_fields(&tags, bytes, geom.width, geom.height)?;

    let compression = tags.compression?;
    let predictor = tags.predictor.unwrap_or(PREDICTOR_NONE);
    let undo_pred2 = match (compression, predictor) {
        (COMPRESSION_NONE | COMPRESSION_DEFLATE | COMPRESSION_OLD_DEFLATE, PREDICTOR_NONE) => false,
        (COMPRESSION_DEFLATE | COMPRESSION_OLD_DEFLATE, PREDICTOR_HORIZONTAL) => true,
        _ => return None,
    };

    let offsets = tags.strip_offsets?.read_u32_vec(bytes)?;
    let byte_counts = tags.strip_byte_counts?.read_u32_vec(bytes)?;
    if offsets.is_empty() || offsets.len() != byte_counts.len() {
        return None;
    }

    let strips = match collect_compressed_strips(bytes, &offsets, &byte_counts) {
        Ok(s) => s,
        Err(err) => {
            return if compression == COMPRESSION_NONE {
                None
            } else {
                Some(Err(err))
            };
        }
    };

    let samples = if compression == COMPRESSION_NONE {
        decode_uncompressed_strips_direct(&strips, geom.width, geom.height, undo_pred2)?
    } else {
        match decode_deflate_strips_direct(
            &strips,
            geom.width,
            geom.height,
            tags.rows_per_strip,
            undo_pred2,
        ) {
            Ok(s) => s,
            Err(err) => return Some(Err(err)),
        }
    };

    let mut image = RawImage {
        clean_make: make.clone(),
        clean_model: model.clone(),
        make,
        model,
        width: geom.width,
        height: geom.height,
        cpp: 1,
        wb_coeffs: init_calib.wb_coeffs,
        whitelevels: quantize_levels_u16(geom.whitelevels_f32),
        blacklevels: quantize_levels_u16(geom.blacklevels_f32),
        xyz_to_cam: init_calib.xyz_to_cam,
        cfa: CFA::new(geom.cfa_name),
        crops: init_calib.crops,
        blackareas: Vec::new(),
        orientation,
        data: RawImageData::Integer(samples),
    };
    let color_calib = enrich_calibration_from_ifd0(&tags, bytes, &mut image);
    let opcodes = extract_ifd0_opcode_lists(&tags, bytes);
    Some(Ok(FastDecodedFilmicDng {
        image,
        opcodes,
        black_levels_f32: geom.blacklevels_f32,
        white_levels_f32: geom.whitelevels_f32,
        color_calib,
    }))
}

pub(super) fn try_decode_fast_filmic_dng_image_and_gain_maps(
    bytes: &[u8],
) -> Option<Result<(RawImage, Vec<DngGainMapOpcode>), CaptureError>> {
    try_decode_fast_filmic_dng_full(bytes).map(|res| {
        res.map(|mut full| {
            if !full.opcodes.opcode_list_1.is_empty()
                && let RawImageData::Integer(ref mut samples) = full.image.data
            {
                crate::pipeline::dng_opcode::apply_opcode_list1_pre_black_cfa(
                    &full.opcodes.opcode_list_1,
                    full.image.width,
                    full.image.height,
                    samples,
                );
            }
            (full.image, full.opcodes.opcode_list_2)
        })
    })
}
