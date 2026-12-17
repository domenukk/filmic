//! Panic-free, memory-bounded fuzz harness entrypoints for all Filmic parser crates.

use cube_lut::{CubeLut, CubeLut3D};
use dng_io::{
    BayerCfa, CameraNoiseProfile, ColorReferencePatch, DEFAULT_RBF_RIDGE_LAMBDA, DngNoiseModel,
    DngSize, SensorRawFormat, SpectralRbfCalibration, XTransCfaPattern, apply_trim_bounds_f32,
    apply_trim_bounds_rgb_f32, apply_trim_bounds_u16, apply_warp_rectilinear2_rgb_f32_simd,
    compress_dng_archival_lossless_bytes, decode_dng_linear_raw, decode_dng_mosaic,
    decode_dng_xtrans_mosaic, decode_lossless_jpeg, embed_or_update_dng_xmp_in_place,
    extract_dng_profile_tables, extract_dng_tiff_metadata, extract_dng_xmp_slice,
    extract_explicit_dng_noise_profile_model, guard_out_of_locus_rec2020_in_place_simd,
    is_canon_cr3_container, is_true_adobe_dng, parse_dng_opcode_slice,
    unpack_sensor_raw_to_le_bytes,
};
use gainmap_iso::{
    extract_jpeg_gain_map, inspect_jpeg_mpf, merge_ultrahdr_directory_into_xmp, parse_jhgm_bundle,
};
use img_codecs::{
    classify_icc_profile_bytes, decode_bmp_to_rgb8, decode_exr_to_linear_rgb_with_limits,
    decode_jxl_raw_rgb8, decode_jxl_to_linear_rec2020, decode_pfm, decode_radiance_hdr,
    extract_jpeg_exif_tiff, extract_jpeg_xmp_packet, extract_jxl_exif_tiff,
    extract_jxl_gain_map_box, extract_jxl_xmp_packet, extract_webp_exif_tiff,
    extract_webp_xmp_packet, is_exr,
};
use img_meta::{
    extract_container_exif_tiff, extract_jpeg_comments, inspect_container, inspect_exif,
    inspect_mp4_boxes, recompute_jpeg_mpf_offsets_in_place, scrub_dng_bytes_for_share,
    scrub_isobmff_bytes_for_share, scrub_media_metadata_for_share, scrub_video_bytes_for_share,
    scrub_webm_bytes_for_share,
};
use raw_develop::{HlreconPyramidConfig, cpu_reconstruct_highlights_pyramid};

/// Upper bound on fuzz input byte length so adversarial headers never trigger OOM.
pub const MAX_FUZZ_INPUT_BYTES: usize = 256 * 1024;
const MAX_FUZZ_RAW_PIXELS: u32 = 128;
const MAX_FUZZ_CODEC_DIM: u32 = 512;
const MAX_FUZZ_CODEC_PIXELS: usize = 512 * 512;

/// Exercises `dng-io` TIFF/DNG readers, opcodes, lossless JPEG, and MIPI unpackers.
pub fn fuzz_dng_and_opcodes(data: &[u8]) {
    if data.len() > MAX_FUZZ_INPUT_BYTES {
        return;
    }
    let _is_dng = core::hint::black_box(is_true_adobe_dng(data));
    let _is_cr3 = core::hint::black_box(is_canon_cr3_container(data));
    drop(extract_dng_tiff_metadata(data));
    let profile_tables = extract_dng_profile_tables(data);
    if let Some(ref tc) = profile_tables.tone_curve {
        let _y = core::hint::black_box(tc.eval_scalar(0.5));
        let _rgb = core::hint::black_box(tc.apply_rgb_hue_preserving([0.2, 0.5, 1.4]));
    }
    let _explicit_noise = core::hint::black_box(extract_explicit_dng_noise_profile_model(data));
    let _xmp = core::hint::black_box(extract_dng_xmp_slice(data));
    drop(decode_dng_mosaic(data));
    if let Ok(Some(xt)) = decode_dng_xtrans_mosaic(data) {
        let (w, h) = (xt.size.width as usize, xt.size.height as usize);
        if w <= 128 && h <= 128 {
            let _nm = core::hint::black_box(DngNoiseModel::estimate_from_unprofiled_xtrans_f32(
                &xt.cfa_f32,
                (w, h),
                xt.cfa,
                xt.calibration.wb_gains,
                400,
            ));
            let cfg = HlreconPyramidConfig::xtrans(w, h, xt.cfa, xt.calibration.wb_gains);
            drop(cpu_reconstruct_highlights_pyramid(&cfg, &xt.cfa_f32));
        }
    }
    drop(decode_dng_linear_raw(data));
    let parsed_opcodes = parse_dng_opcode_slice(data);
    if !parsed_opcodes.trim_bounds.is_empty() {
        let raw_plane = vec![1024_u16; 16 * 12];
        let linear_plane = vec![0.25_f32; 16 * 12];
        let color_plane = vec![[0.25_f32, 0.5, 0.75]; 16 * 12];
        for trim in &parsed_opcodes.trim_bounds {
            drop(apply_trim_bounds_u16(&raw_plane, (16, 12), trim));
            drop(apply_trim_bounds_f32(&linear_plane, (16, 12), trim));
            drop(apply_trim_bounds_rgb_f32(&color_plane, (16, 12), trim));
        }
    }
    if !parsed_opcodes.warp_rectilinear2.is_empty() {
        let mut small_rgb = vec![[0.25_f32, 0.5, 0.75]; 16 * 12];
        apply_warp_rectilinear2_rgb_f32_simd(
            &parsed_opcodes.warp_rectilinear2,
            16,
            12,
            &mut small_rgb,
        );
        let _sum = core::hint::black_box(small_rgb[0]);
    }
    if let Ok(text) = core::str::from_utf8(data) {
        drop(CameraNoiseProfile::parse_nprof(text));
    }
    drop(decode_lossless_jpeg(data));
    fuzz_spectral_rbf_and_hlrecon_from_bytes(data);
    if data.len() <= 32 * 1024 {
        drop(compress_dng_archival_lossless_bytes(data));
    }
    if data.len() >= 4 {
        let w = (u32::from(data[0]) % MAX_FUZZ_RAW_PIXELS).max(2) & !1;
        let h = (u32::from(data[1]) % MAX_FUZZ_RAW_PIXELS).max(2) & !1;
        let format = match data[2] % 3 {
            0 => SensorRawFormat::Raw10,
            1 => SensorRawFormat::Raw12,
            _ => SensorRawFormat::Raw16,
        };
        let payload = &data[3..];
        let size = DngSize {
            width: w,
            height: h,
        };
        let stride = usize::try_from(w).unwrap_or(2).saturating_mul(2);
        drop(unpack_sensor_raw_to_le_bytes(payload, size, stride, format));
    }
}

/// Exercises `img-meta` container sniffers, EXIF/TIFF/GPS, JPEG comments, MPF, MP4 box parsers,
/// and strict-allowlist metadata scrubbing invariance.
///
/// # Panics
///
/// Panics if `scrub_media_metadata_for_share` ever leaves GPS, camera make/model/lens, or JPEG
/// comment metadata behind (a real privacy-invariant violation).
pub fn fuzz_img_meta_containers(data: &[u8]) {
    if data.len() > MAX_FUZZ_INPUT_BYTES {
        return;
    }
    let _header = inspect_container(data);
    let _exif = inspect_exif(data);
    drop(extract_container_exif_tiff(data));
    let _comments = extract_jpeg_comments(data);
    let _mp4 = inspect_mp4_boxes(data);
    let mut scratch = data.to_vec();
    let _recomputed = recompute_jpeg_mpf_offsets_in_place(&mut scratch);
    drop(scrub_dng_bytes_for_share(data));
    drop(scrub_isobmff_bytes_for_share(data));
    drop(scrub_webm_bytes_for_share(data));
    drop(scrub_video_bytes_for_share(data));
    if let Ok(scrubbed) = scrub_media_metadata_for_share(data) {
        let post_exif = inspect_exif(&scrubbed);
        assert!(post_exif.gps.is_none());
        assert!(post_exif.make.is_none());
        assert!(post_exif.model.is_none());
        assert!(post_exif.lens_model.is_none());
        assert_eq!(extract_jpeg_comments(&scrubbed), Vec::<String>::new());
        drop(scrub_media_metadata_for_share(&scrubbed));
    }
}

fn hdr_header_within_fuzz_bounds(data: &[u8]) -> bool {
    if !data.starts_with(b"#?RADIANCE") && !data.starts_with(b"#?RGBE") {
        return true;
    }
    let prefix = &data[..data.len().min(4096)];
    let Ok(text) = core::str::from_utf8(prefix) else {
        return true;
    };
    let Some(res_line) = text
        .lines()
        .find(|line| line.starts_with("-Y ") || line.starts_with("+Y "))
    else {
        return true;
    };
    let mut parts = res_line.split_whitespace();
    let _y_axis = parts.next();
    let Some(height) = parts.next().and_then(|s| s.parse::<u32>().ok()) else {
        return true;
    };
    let _x_axis = parts.next();
    let Some(width) = parts.next().and_then(|s| s.parse::<u32>().ok()) else {
        return true;
    };
    width <= MAX_FUZZ_CODEC_DIM
        && height <= MAX_FUZZ_CODEC_DIM
        && (width as usize)
            .checked_mul(height as usize)
            .is_some_and(|px| px <= MAX_FUZZ_CODEC_PIXELS)
}

/// Exercises `img-codecs` and `gainmap-iso` JPEG, WebP, JXL, EXR, PFM, HDR, ICC, MPF, and `jhgm` parsers.
pub fn fuzz_codecs_and_gainmaps(data: &[u8]) {
    if data.len() > MAX_FUZZ_INPUT_BYTES {
        return;
    }
    drop(extract_jpeg_exif_tiff(data));
    drop(extract_jpeg_xmp_packet(data));
    drop(extract_webp_exif_tiff(data));
    drop(extract_webp_xmp_packet(data));
    drop(extract_jxl_exif_tiff(data));
    drop(extract_jxl_xmp_packet(data));
    drop(extract_jxl_gain_map_box(data));
    let _icc = classify_icc_profile_bytes(data, None);
    let _mpf = core::hint::black_box(inspect_jpeg_mpf(data));
    let _gm = core::hint::black_box(extract_jpeg_gain_map(data));
    drop(parse_jhgm_bundle(data));
    drop(decode_pfm(data));
    if hdr_header_within_fuzz_bounds(data) {
        drop(decode_radiance_hdr(data));
    }
    let _is_exr = core::hint::black_box(is_exr(data));
    drop(decode_exr_to_linear_rgb_with_limits(
        data,
        MAX_FUZZ_CODEC_DIM,
        MAX_FUZZ_CODEC_PIXELS,
    ));
    let hdr = inspect_container(data);
    if hdr.width <= MAX_FUZZ_CODEC_DIM && hdr.height <= MAX_FUZZ_CODEC_DIM {
        drop(decode_bmp_to_rgb8(data));
        drop(decode_jxl_raw_rgb8(data));
        drop(decode_jxl_to_linear_rec2020(data));
    }
}

/// Exercises `cube-lut` 1D+3D `.cube` parsing and sampling.
pub fn fuzz_cube_lut_bytes(data: &[u8]) {
    if data.len() > MAX_FUZZ_INPUT_BYTES {
        return;
    }
    if let Ok(text) = core::str::from_utf8(data) {
        let _blended = core::hint::black_box(cube_lut::blend_cube_lut_text_strength(text, 0.5));
        if let Ok(lut) = CubeLut::parse(text) {
            let _sampled = lut.sample_tetrahedral([0.25, 0.5, 0.75]);
            let _pchip = lut.sample_pchip([0.25, 0.5, 0.75]);
        }
        if let Ok(lut3d) = CubeLut3D::parse(text) {
            let _sampled = lut3d.sample_tetrahedral([0.1, 0.6, 0.9]);
            let _pchip = lut3d.sample_pchip([0.1, 0.6, 0.9]);
        }
    }
}

/// Exercises XMP packet stamping, Ultra HDR XMP directory merging, and DNG in-place XMP updates.
pub fn fuzz_xmp_packet_bytes(data: &[u8]) {
    if data.len() > MAX_FUZZ_INPUT_BYTES {
        return;
    }
    if let Ok(text) = core::str::from_utf8(data) {
        let _merged = merge_ultrahdr_directory_into_xmp(Some(text), 128);
    }
    let mut minimal_dng = Vec::new();
    let size = DngSize {
        width: 4,
        height: 4,
    };
    let raw_le = vec![0_u8; 4 * 4 * 2];
    if dng_io::write_mosaic_dng(
        &mut minimal_dng,
        &raw_le,
        size,
        &dng_io::SensorDngMetadata::default(),
    )
    .is_ok()
    {
        drop(embed_or_update_dng_xmp_in_place(&mut minimal_dng, data));
    }
}

fn fuzz_spectral_rbf_and_hlrecon_from_bytes(data: &[u8]) {
    const IDENTITY_3X3: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let floats: Vec<f32> = data
        .as_chunks::<4>()
        .0
        .iter()
        .take(96)
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    if floats.len() >= 12 {
        let mut rgb_plane: Vec<[f32; 3]> =
            floats.as_chunks::<3>().0.iter().take(19).copied().collect();
        guard_out_of_locus_rec2020_in_place_simd(&mut rgb_plane);
        let patches: Vec<ColorReferencePatch> = floats
            .as_chunks::<6>()
            .0
            .iter()
            .take(8)
            .map(|p| ColorReferencePatch {
                camera_rgb: [p[0], p[1], p[2]],
                target_rec2020: [p[3], p[4], p[5]],
            })
            .collect();
        if let Ok(rbf) = SpectralRbfCalibration::fit_with_base_matrix(
            IDENTITY_3X3,
            &patches,
            DEFAULT_RBF_RIDGE_LAMBDA,
        ) {
            let _mapped = core::hint::black_box(rbf.eval_rgb([floats[0], floats[1], floats[2]]));
        }
    }
    if floats.len() >= 36 {
        let wb = [1.8_f32, 1.0, 1.5];
        let bayer_cfg = HlreconPyramidConfig::bayer(6, 6, BayerCfa::Rggb, wb);
        drop(cpu_reconstruct_highlights_pyramid(
            &bayer_cfg,
            &floats[..36],
        ));
        let xt_cfg = HlreconPyramidConfig::xtrans(6, 6, XTransCfaPattern::FUJIFILM_DEFAULT, wb);
        drop(cpu_reconstruct_highlights_pyramid(&xt_cfg, &floats[..36]));
    }
}

#[cfg(test)]
mod tests {
    use img_codecs::{
        ExrChromaticities, ExrCompressionMode, ExrSampleFormat, PfmEndianness,
        encode_linear_rgb_exr, encode_pfm_grayscale, encode_pfm_rgb_with_endianness,
        encode_radiance_hdr,
    };

    use super::fuzz_codecs_and_gainmaps;
    use crate::{FuzzTarget, run_havoc_campaign};

    const HDR_FLOAT_FUZZ_SEED: u64 = 0x5796_C0DE_0E00_1743;
    const HDR_FLOAT_FUZZ_ITERS: usize = 128;

    #[test]
    fn libafl_havoc_exr_pfm_hdr_decoders_are_panic_free() {
        let rgb_pixels = [
            [-0.25_f32, 0.18, 4.5],
            [0.0, 1.0, 32.0],
            [12.5, 0.5, 0.25],
            [0.75, 0.75, 0.75],
            [2.0, 0.1, 0.05],
            [0.3, 0.6, 0.9],
            [8.0, 4.0, 2.0],
            [0.01, 0.02, 0.03],
        ];
        let gray_samples = [0.0_f32, 0.25, 1.5, 8.0, -0.1, 0.5, 2.0, 4.0];
        let mut seeds = Vec::new();
        for sample_fmt in [ExrSampleFormat::Half16, ExrSampleFormat::Float32] {
            for comp in [
                ExrCompressionMode::Uncompressed,
                ExrCompressionMode::Zip16,
                ExrCompressionMode::Piz,
            ] {
                if let Ok(exr_bytes) = encode_linear_rgb_exr(
                    &rgb_pixels,
                    4,
                    2,
                    sample_fmt,
                    comp,
                    Some(ExrChromaticities::REC2020_D65),
                ) {
                    seeds.push(exr_bytes);
                }
            }
        }
        for endian in [PfmEndianness::Little, PfmEndianness::Big] {
            if let Ok(pfm_rgb) = encode_pfm_rgb_with_endianness(&rgb_pixels, 4, 2, endian) {
                seeds.push(pfm_rgb);
            }
            if let Ok(pfm_gray) = encode_pfm_grayscale(&gray_samples, 4, 2, endian) {
                seeds.push(pfm_gray);
            }
        }
        if let Ok(hdr_flat) = encode_radiance_hdr(&rgb_pixels, 4, 2) {
            seeds.push(hdr_flat);
        }
        if let Ok(hdr_rle) = encode_radiance_hdr(&rgb_pixels, 8, 1) {
            seeds.push(hdr_rle);
        }
        assert!(seeds.len() >= 10, "expected >= 10 EXR/PFM/HDR seeds");
        let campaign = run_havoc_campaign(
            FuzzTarget::CodecsAndGainMaps,
            &seeds,
            HDR_FLOAT_FUZZ_SEED,
            HDR_FLOAT_FUZZ_ITERS,
            fuzz_codecs_and_gainmaps,
        );
        assert!(
            campaign.is_ok(),
            "LibAFL EXR/PFM/HDR campaign failed: {campaign:?}"
        );
        if let Ok(stats) = campaign {
            assert!(stats.executions >= u64::try_from(HDR_FLOAT_FUZZ_ITERS).unwrap_or(1));
        }
    }
}
