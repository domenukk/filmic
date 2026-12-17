//! Bridge translating [`dng_io::DecodedDngMosaic`], `fast_filmic_dng`, native `rawler`, and
//! `wasm32` `rawloader` vendor RAW images into unified [`FullDngDecodeSpec`] payloads for [`super`].

use dng_io::{RawCfa, RawImage, RawImageData, RawOrientation};

#[cfg(target_arch = "wasm32")]
use super::decode_rawloader_catch_unwind;
use super::{fast_filmic_dng, validate_root_tiff_ifd0_bounds};
use crate::{
    capture::error::{CaptureError, CaptureErrorKind},
    constants::{CFA_CHANNELS, TIFF_BE_HEADER, TIFF_LE_HEADER},
    pipeline::{
        cfa::{BayerCfa, CfaColor},
        dng_opcode::{
            DecodedDngMosaic, DngColorCalibration, DngGainMapOpcode, DngNoiseModel, DngOpcodeLists,
            apply_opcode_list2_linear_cfa, decode_dng_io_mosaic,
            describe_unsupported_raw_container, enrich_dng_calibration_full,
            extract_dng_tiff_metadata, is_true_adobe_dng,
        },
    },
};

pub(super) struct FullDngDecodeSpec {
    pub(super) image: RawImage,
    pub(super) opcodes: DngOpcodeLists,
    pub(super) phase_blacks_f32: [f32; CFA_CHANNELS],
    pub(super) phase_whites_f32: [f32; CFA_CHANNELS],
    pub(super) color_calib: DngColorCalibration,
    pub(super) pre_normalized_cfa: Option<Vec<f32>>,
    pub(super) dng_noise_override: Option<DngNoiseModel>,
    pub(super) masked_read_var_rgb: Option<[f32; 3]>,
}

fn cfa_to_raw_cfa(cfa: BayerCfa) -> RawCfa {
    match cfa {
        BayerCfa::Rggb => RawCfa::new("RGGB"),
        BayerCfa::Bggr => RawCfa::new("BGGR"),
        BayerCfa::Grbg => RawCfa::new("GRBG"),
        BayerCfa::Gbrg => RawCfa::new("GBRG"),
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] level fits in u16"
)]
pub(super) fn spec_from_decoded_dng_io(d: DecodedDngMosaic) -> FullDngDecodeSpec {
    let to_u16_quad = |q: [f32; CFA_CHANNELS]| q.map(|v| v.round().clamp(0.0, 65_535.0) as u16);
    let mut xyz_to_cam = [[0.0_f32; 3]; 4];
    if d.calibration.has_camera_matrix {
        xyz_to_cam[..3].copy_from_slice(&d.calibration.cam_to_srgb_d65);
        xyz_to_cam[3][2] = dng_io::PRECOMPUTED_CAM_TO_SRGB_MARKER;
    }
    xyz_to_cam[3][0] = d.calibration.baseline_exposure_ev;
    let wb = d.calibration.wb_gains;
    let make = d.metadata.make.clone().unwrap_or_default();
    let model = d.metadata.model.clone().unwrap_or_default();
    let image = RawImage {
        clean_make: make.clone(),
        clean_model: model.clone(),
        make,
        model,
        width: d.size.width as usize,
        height: d.size.height as usize,
        cpp: 1,
        wb_coeffs: [wb[0], wb[1], wb[2], f32::NAN],
        whitelevels: to_u16_quad(d.white_levels),
        blacklevels: to_u16_quad(d.black_levels),
        xyz_to_cam,
        cfa: cfa_to_raw_cfa(d.cfa),
        crops: [0; CFA_CHANNELS],
        blackareas: Vec::new(),
        orientation: RawOrientation::from(d.orientation),
        data: RawImageData::Integer(d.samples),
    };
    FullDngDecodeSpec {
        image,
        opcodes: d.metadata.opcodes,
        phase_blacks_f32: d.black_levels,
        phase_whites_f32: d.white_levels,
        color_calib: d.calibration,
        pre_normalized_cfa: d.float_samples,
        dng_noise_override: d.noise_model,
        masked_read_var_rgb: d.masked_read_var_rgb,
    }
}

pub(super) fn is_unsupported_camera_or_codec_fallback(
    vendor_detail: &str,
    dng_err: &dng_io::DngError,
) -> bool {
    vendor_detail.contains("Couldn't find camera")
        || vendor_detail.contains("Couldn't find a decoder for make")
        || (dng_err.kind == dng_io::DngErrorKind::UnsupportedFormat
            && dng_err.detail.starts_with("unsupported DNG Compression"))
}

pub(super) fn format_unsupported_tiff_cfa_diagnostic(
    bytes: &[u8],
    vendor_detail: &str,
    dng_err: &dng_io::DngError,
) -> String {
    let meta = extract_dng_tiff_metadata(bytes);
    let cam = match (meta.make.as_deref(), meta.model.as_deref()) {
        (Some(mk), Some(md)) if !md.starts_with(mk) => format!(" ({mk} {md})"),
        (_, Some(md)) => format!(" ({md})"),
        (Some(mk), None) => format!(" ({mk})"),
        _ => String::new(),
    };
    format!("{vendor_detail}{cam}; TIFF-CFA fallback could not decode primary IFD ({dng_err})")
}

fn try_tiff_cfa_fallback_after_vendor_decode(
    bytes: &[u8],
    raw_err: CaptureError,
) -> Result<FullDngDecodeSpec, CaptureError> {
    if describe_unsupported_raw_container(bytes).is_some() {
        return Err(raw_err);
    }
    let is_tiff = bytes.starts_with(TIFF_LE_HEADER) || bytes.starts_with(TIFF_BE_HEADER);
    if is_tiff && !is_true_adobe_dng(bytes) && validate_root_tiff_ifd0_bounds(bytes).is_ok() {
        match decode_dng_io_mosaic(bytes) {
            Ok(decoded) => {
                log::debug!(
                    "Recovered TIFF-CFA camera RAW via dng_io fallback after vendor decode error ({raw_err})"
                );
                return Ok(spec_from_decoded_dng_io(decoded));
            }
            Err(dng_err) => {
                if raw_err.kind == CaptureErrorKind::UnsupportedFormat
                    || is_unsupported_camera_or_codec_fallback(&raw_err.detail, &dng_err)
                {
                    return Err(CaptureError::new(
                        CaptureErrorKind::UnsupportedFormat,
                        format_unsupported_tiff_cfa_diagnostic(bytes, &raw_err.detail, &dng_err),
                    ));
                }
            }
        }
    }
    Err(raw_err)
}

pub(super) fn decode_full_dng_spec(bytes: &[u8]) -> Result<FullDngDecodeSpec, CaptureError> {
    if let Some(fast_res) = fast_filmic_dng::try_decode_fast_filmic_dng_full(bytes) {
        let full = fast_res?;
        return Ok(FullDngDecodeSpec {
            image: full.image,
            opcodes: full.opcodes,
            phase_blacks_f32: full.black_levels_f32,
            phase_whites_f32: full.white_levels_f32,
            color_calib: full.color_calib,
            pre_normalized_cfa: None,
            dng_noise_override: None,
            masked_read_var_rgb: None,
        });
    }
    if is_true_adobe_dng(bytes) {
        match decode_dng_io_mosaic(bytes) {
            Ok(decoded) => return Ok(spec_from_decoded_dng_io(decoded)),
            Err(err) => {
                log::debug!("dng_io::decode_dng_mosaic falling back to vendor decoder: {err}");
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        match super::rawler_decode::decode_with_rawler(bytes) {
            Ok(mut decoded) => {
                let (meta, mut color_calib) =
                    enrich_dng_calibration_full(bytes, &mut decoded.image);
                if meta.calibration_input.color_matrix_1.is_none() {
                    super::rawler_decode::refine_calibration_with_rawler_dual_matrices(
                        &mut color_calib,
                        &decoded,
                    );
                }
                let phase_blacks_f32 = meta.black_levels_f32.unwrap_or(decoded.phase_blacks_f32);
                let phase_whites_f32 = meta.white_levels_f32.unwrap_or(decoded.phase_whites_f32);
                Ok(FullDngDecodeSpec {
                    image: decoded.image,
                    opcodes: meta.opcodes,
                    phase_blacks_f32,
                    phase_whites_f32,
                    color_calib,
                    pre_normalized_cfa: None,
                    dng_noise_override: None,
                    masked_read_var_rgb: None,
                })
            }
            Err(rawler_err) => {
                if crate::pipeline::dng_opcode::is_canon_cr3_container(bytes) {
                    return Err(rawler_err);
                }
                try_tiff_cfa_fallback_after_vendor_decode(bytes, rawler_err)
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let mut image = match decode_rawloader_catch_unwind(bytes) {
            Ok(img) => img,
            Err(raw_err) => return try_tiff_cfa_fallback_after_vendor_decode(bytes, raw_err),
        };
        let (meta, color_calib) = enrich_dng_calibration_full(bytes, &mut image);
        let cfa_opt = match crate::pipeline::cfa::bayer_cfa_from_rawloader(&image.cfa) {
            Ok(cfa) => Some(cfa),
            Err(err) => {
                log::debug!(
                    "decode_full_dng_spec skipping phase-slot remap for CFA '{}': {err}",
                    image.cfa.name
                );
                None
            }
        };
        let phase_blacks_f32 = meta.black_levels_f32.unwrap_or_else(|| {
            let rgbg = image.blacklevels.map(f32::from);
            cfa_opt.map_or(rgbg, |cfa| {
                crate::pipeline::raw::rawloader_rgbg_to_phase_slots(cfa, rgbg)
            })
        });
        let phase_whites_f32 = meta.white_levels_f32.unwrap_or_else(|| {
            let rgbg = image.whitelevels.map(f32::from);
            cfa_opt.map_or(rgbg, |cfa| {
                crate::pipeline::raw::rawloader_rgbg_to_phase_slots(cfa, rgbg)
            })
        });
        Ok(FullDngDecodeSpec {
            image,
            opcodes: meta.opcodes,
            phase_blacks_f32,
            phase_whites_f32,
            color_calib,
            pre_normalized_cfa: None,
            dng_noise_override: None,
            masked_read_var_rgb: None,
        })
    }
}

pub(super) fn should_build_scene_linear_payload(
    phase_blacks: [f32; CFA_CHANNELS],
    opcodes: &DngOpcodeLists,
    color_calib: &DngColorCalibration,
    has_pre_normalized_cfa: bool,
) -> bool {
    if has_pre_normalized_cfa
        || color_calib.has_camera_matrix
        || !opcodes.is_empty()
        || color_calib.baseline_exposure_ev.abs() > 1e-4
    {
        return true;
    }
    let unequal_greens = (phase_blacks[0] - phase_blacks[3]).abs() > 1e-4
        || (phase_blacks[1] - phase_blacks[2]).abs() > 1e-4;
    let fractional_black = phase_blacks.iter().any(|&b| (b - b.trunc()).abs() > 1e-4);
    unequal_greens || fractional_black
}

pub(super) fn prepare_pre_normalized_cfa_f32(
    mut cfa_f32: Vec<f32>,
    (width, height): (usize, usize),
    cfa: BayerCfa,
    wb_gains: [f32; 3],
    opcode_list_2: &[DngGainMapOpcode],
    (hot_pixel_filter, dpc_scale, noise_ab, hlrecon): (
        bool,
        f32,
        Option<(f32, f32)>,
        raw_develop::HlreconConfig,
    ),
) -> Vec<f32> {
    apply_opcode_list2_linear_cfa(opcode_list_2, width, height, &mut cfa_f32);
    let cell = cfa.cell();
    let phase_wb: [f32; 4] = std::array::from_fn(|s| match cell[s] {
        CfaColor::Red => wb_gains[0],
        CfaColor::Green => wb_gains[1],
        CfaColor::Blue => wb_gains[2],
    });
    for y in 0..height {
        let rb = (y & 1) << 1;
        let row = &mut cfa_f32[y * width..(y + 1) * width];
        for (x, v) in row.iter_mut().enumerate() {
            *v *= phase_wb[rb | (x & 1)];
        }
    }
    let default_ab = (
        raw_develop::constants::HOT_PIXEL_DEFAULT_NOISE_A,
        raw_develop::constants::HOT_PIXEL_DEFAULT_NOISE_B,
    );
    let prep_cfg = crate::pipeline::raw::BayerPrepareHlreconConfig {
        width,
        height,
        cfa,
        phase_black_levels: [0.0; CFA_CHANNELS],
        phase_white_levels: [1.0; CFA_CHANNELS],
        wb_gains_rgb: wb_gains,
        kappa_rgb: [1.0; 3],
        opcode_list_2,
        hot_pixel_filter,
        highlight_recon: true,
    };
    let filtered = if hot_pixel_filter && width >= 5 && height >= 5 {
        prep_cfg.filter_hot_pixels_prepared_f32_cpu(
            &cfa_f32,
            noise_ab.unwrap_or(default_ab),
            dpc_scale,
        )
    } else {
        cfa_f32
    };
    super::scene_linear::run_hlrecon_on_prepared_bayer_f32_gpu_or_cpu(
        &filtered,
        (width, height),
        cfa,
        wb_gains,
        opcode_list_2,
        hlrecon,
    )
}
