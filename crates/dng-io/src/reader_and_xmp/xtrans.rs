//! Fujifilm X-Trans (`6×6` CFA) DNG 1.4–1.7 primary-raw IFD decoder supporting striped & tiled
//! codecs, `LinearizationTable`, `ActiveArea` crop + modulo-6 CFA phase shift, `MaskedAreas`,
//! `BlackLevel` grid + `BlackLevelDeltaH/V`, `OpcodeList1/2`, and white-balanced scene-linear
//! `f32` CFA preparation.

use super::{
    DngTiffMetadata,
    blocks::{DecodedSamples, decode_full_plane, parse_image_layout},
    decode::{
        FLOAT_MIN_NORMALIZATION_SPAN, PHOTOMETRIC_CFA, U16_MAX_F32, UINT_MIN_NORMALIZATION_SPAN,
        apply_linearization_lut_in_place, crop_metadata_opcodes_and_gain_table, crop_plane,
        default_uint_white_level, ifd0_fallback_orientation, to_dng_size,
    },
    extract_dng_tiff_metadata, find_primary_raw_ifd, tiff_order,
    xmp::{extract_explicit_dng_noise_profile_model, is_true_adobe_dng},
};
use crate::{
    calibration::{
        DngColorCalibration, DngNoiseModel, VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV,
        solve_dng_color_calibration,
    },
    opcodes::{
        apply_opcode_list1_pre_black_cfa, apply_opcode_list2_linear_cfa,
        apply_poly_and_line_opcodes_cfa_f32_simd, apply_stage1_defect_and_table_opcodes_u16,
        apply_trim_bounds_f32, apply_trim_bounds_u16, f32_to_u16_clamped,
    },
    opcodes_lens::apply_fix_vignette_radial_cfa_f32_simd,
    types::{
        CfaColor, DngError, DngOrientation, DngRect, DngSize, RawCfaLayout, XTransCfaPattern,
        f64_to_f32,
    },
};

/// Complete decoded Fujifilm X-Trans (`6×6` CFA) DNG negative with scene-linear white-balanced
/// CFA samples, calibration, profile tables, staged opcodes, and noise model.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedDngXTransMosaic {
    /// Active mosaic pixel dimensions (`width`, `height`).
    pub size: DngSize,
    /// Original `BitsPerSample` (`8..=32`).
    pub bits_per_sample: u16,
    /// Original TIFF `SampleFormat` (`1` = unsigned integer, `3` = IEEE 754 float).
    pub sample_format: u16,
    /// Active `6×6` X-Trans CFA pattern (already shifted by `ActiveArea` `(left % 6, top % 6)`).
    pub cfa: XTransCfaPattern,
    /// Stored-to-upright TIFF orientation.
    pub orientation: DngOrientation,
    /// Optional `DefaultCropOrigin` / `DefaultCropSize` rectangle.
    pub default_crop: Option<DngRect>,
    /// Row-major `width * height` active linearized `u16` samples.
    pub samples: Vec<u16>,
    /// Unbounded scene-linear white-balanced `f32` X-Trans CFA samples (`width * height`) after
    /// `LinearizationTable`, `ActiveArea`, `OpcodeList1`, `BlackLevel`/`WhiteLevel`, `OpcodeList2`,
    /// and `calibration.wb_gains` (ready for directional X-Trans demosaicing).
    pub cfa_f32: Vec<f32>,
    /// Solved DNG dual-illuminant color calibration.
    pub calibration: DngColorCalibration,
    /// Extracted metadata including `profile_tables` and staged `OpcodeList1/2/3`.
    pub metadata: DngTiffMetadata,
    /// Optional calibrated explicit `0xC761` Poisson-Gaussian noise model.
    pub noise_model: Option<DngNoiseModel>,
    /// Optional pre-crop per-channel `[b_R, b_G, b_B]` optical-black MAD read-noise variance
    /// measured across DNG `MaskedAreas` (`0xC68E`) before `ActiveArea` cropping.
    pub masked_read_var_rgb: Option<[f32; 3]>,
}

fn measure_masked_xtrans_black(
    sample_at: &dyn Fn(usize) -> f32,
    (full_w, full_h): (usize, usize),
    masked_areas: &[[usize; 4]],
) -> Option<f32> {
    if masked_areas.is_empty() || full_w == 0 || full_h == 0 {
        return None;
    }
    let mut sum = 0.0_f64;
    let mut count = 0_u64;
    for &[t, l, b, r] in masked_areas {
        let (bt, rt) = (b.min(full_h), r.min(full_w));
        for y in t.min(bt)..bt {
            for x in l.min(rt)..rt {
                sum += f64::from(sample_at(y * full_w + x));
                count += 1;
            }
        }
    }
    if count == 0 {
        return None;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "masked border pixel count fits inside 53-bit f64 mantissa"
    )]
    let mean = sum / (count as f64);
    Some(f64_to_f32(mean))
}

fn normalize_xtrans_cfa(
    sample_at: &dyn Fn(usize) -> f32,
    (aw, ah): (usize, usize),
    cfa: XTransCfaPattern,
    meta: &DngTiffMetadata,
    (default_black, white_level, min_span): (f32, f32, f32),
    wb_gains: [f32; 3],
) -> Vec<f32> {
    let [rr, rc] = meta.black_level_repeat_dim;
    let use_grid = rr >= 1 && rc >= 1 && meta.black_level_grid.len() >= rr * rc;
    let mut out = Vec::with_capacity(aw.saturating_mul(ah));
    for y in 0..ah {
        let dv = meta.black_level_delta_v.get(y).copied().unwrap_or(0.0);
        let y_u32 = u32::try_from(y).unwrap_or(u32::MAX);
        for x in 0..aw {
            let dh = meta.black_level_delta_h.get(x).copied().unwrap_or(0.0);
            let base_b = if use_grid {
                meta.black_level_grid[(y % rr) * rc + (x % rc)]
            } else {
                default_black
            };
            let total_black = base_b + dv + dh;
            let span = (white_level - total_black).max(min_span);
            let linear = (sample_at(y * aw + x) - total_black) / span;
            let x_u32 = u32::try_from(x).unwrap_or(u32::MAX);
            let wb = match cfa.color_at(y_u32, x_u32) {
                CfaColor::Red => wb_gains[0],
                CfaColor::Green => wb_gains[1],
                CfaColor::Blue => wb_gains[2],
            };
            out.push(linear * wb);
        }
    }
    out
}

fn apply_stage2_xtrans_opcodes(
    metadata: &DngTiffMetadata,
    aw: usize,
    ah: usize,
    cfa_f32: &mut [f32],
) {
    if !metadata.opcodes.opcode_list_2.is_empty() {
        apply_opcode_list2_linear_cfa(&metadata.opcodes.opcode_list_2, aw, ah, cfa_f32);
    }
    apply_poly_and_line_opcodes_cfa_f32_simd(
        cfa_f32,
        aw,
        ah,
        &metadata.opcodes.map_polynomials_2,
        &metadata.opcodes.line_calibs_2,
    );
    apply_fix_vignette_radial_cfa_f32_simd(&metadata.opcodes.vignette_radial_2, aw, ah, cfa_f32);
}

type PreparedXTransPlane = (
    Vec<u16>,
    Vec<f32>,
    usize,
    usize,
    XTransCfaPattern,
    Option<[f32; 3]>,
);

fn prepare_uint_xtrans_plane(
    mut samples: Vec<u16>,
    native_bps: u16,
    (full_w, full_h): (usize, usize),
    raw_xtrans: XTransCfaPattern,
    wb_gains: [f32; 3],
    metadata: &mut DngTiffMetadata,
) -> PreparedXTransPlane {
    apply_linearization_lut_in_place(&mut samples, &metadata.linearization_table);
    let masked_bl = metadata
        .black_levels_f32
        .map_or_else(
            || {
                measure_masked_xtrans_black(
                    &|i| f32::from(samples[i]),
                    (full_w, full_h),
                    &metadata.masked_areas,
                )
            },
            |b| Some(b[0]),
        )
        .unwrap_or(0.0);
    let def_wl = default_uint_white_level(native_bps, &metadata.linearization_table);
    let wl = metadata.white_levels_f32.map_or(def_wl, |w| w[0]);
    let masked_read_var_rgb = DngNoiseModel::measure_xtrans_masked_areas_read_var_rgb(
        &|i| f32::from(samples[i]),
        (full_w, full_h),
        &metadata.masked_areas,
        raw_xtrans,
        (masked_bl, wl, UINT_MIN_NORMALIZATION_SPAN),
    );
    let (mut cropped, mut aw, mut ah, top, left) =
        crop_plane(samples, (full_w, full_h, 1), metadata.active_area);
    crop_metadata_opcodes_and_gain_table(metadata, (top, left), (full_h, full_w), (ah, aw));
    if metadata.opcodes.has_stage1_defect_or_table_opcodes() {
        apply_stage1_defect_and_table_opcodes_u16(
            &mut cropped,
            aw,
            ah,
            &metadata.opcodes.bad_pixels_const_1,
            &metadata.opcodes.bad_pixels_list_1,
            &metadata.opcodes.map_tables_1,
        );
    }
    if !metadata.opcodes.opcode_list_1.is_empty() {
        apply_opcode_list1_pre_black_cfa(&metadata.opcodes.opcode_list_1, aw, ah, &mut cropped);
    }
    let mut shifted = raw_xtrans.shifted(left, top);
    for trim in metadata.opcodes.trim_bounds_1.clone() {
        if let Some((trimmed, nw, nh, t_top, t_left)) =
            apply_trim_bounds_u16(&cropped, (aw, ah), &trim)
        {
            crop_metadata_opcodes_and_gain_table(metadata, (t_top, t_left), (ah, aw), (nh, nw));
            cropped = trimmed;
            aw = nw;
            ah = nh;
            shifted = shifted.shifted(t_left, t_top);
        }
    }
    let norm = normalize_xtrans_cfa(
        &|i| f32::from(cropped[i]),
        (aw, ah),
        shifted,
        metadata,
        (masked_bl, wl, UINT_MIN_NORMALIZATION_SPAN),
        wb_gains,
    );
    (cropped, norm, aw, ah, shifted, masked_read_var_rgb)
}

fn prepare_float_xtrans_plane(
    floats: Vec<f32>,
    (full_w, full_h): (usize, usize),
    raw_xtrans: XTransCfaPattern,
    wb_gains: [f32; 3],
    metadata: &mut DngTiffMetadata,
) -> PreparedXTransPlane {
    let masked_bl = metadata
        .black_levels_f32
        .map_or_else(
            || {
                measure_masked_xtrans_black(
                    &|i| floats[i],
                    (full_w, full_h),
                    &metadata.masked_areas,
                )
            },
            |b| Some(b[0]),
        )
        .unwrap_or(0.0);
    let wl = metadata.white_levels_f32.map_or(1.0, |w| w[0]);
    let masked_read_var_rgb = DngNoiseModel::measure_xtrans_masked_areas_read_var_rgb(
        &|i| floats[i],
        (full_w, full_h),
        &metadata.masked_areas,
        raw_xtrans,
        (masked_bl, wl, FLOAT_MIN_NORMALIZATION_SPAN),
    );
    let (mut cropped, mut aw, mut ah, top, left) =
        crop_plane(floats, (full_w, full_h, 1), metadata.active_area);
    crop_metadata_opcodes_and_gain_table(metadata, (top, left), (full_h, full_w), (ah, aw));
    if !metadata.opcodes.opcode_list_1.is_empty() {
        apply_opcode_list2_linear_cfa(&metadata.opcodes.opcode_list_1, aw, ah, &mut cropped);
    }
    let mut shifted = raw_xtrans.shifted(left, top);
    for trim in metadata.opcodes.trim_bounds_1.clone() {
        if let Some((trimmed, nw, nh, t_top, t_left)) =
            apply_trim_bounds_f32(&cropped, (aw, ah), &trim)
        {
            crop_metadata_opcodes_and_gain_table(metadata, (t_top, t_left), (ah, aw), (nh, nw));
            cropped = trimmed;
            aw = nw;
            ah = nh;
            shifted = shifted.shifted(t_left, t_top);
        }
    }
    let norm = normalize_xtrans_cfa(
        &|i| cropped[i],
        (aw, ah),
        shifted,
        metadata,
        (masked_bl, wl, FLOAT_MIN_NORMALIZATION_SPAN),
        wb_gains,
    );
    let samples_u16: Vec<u16> = cropped
        .iter()
        .map(|&v| f32_to_u16_clamped(v.clamp(0.0, 1.0) * U16_MAX_F32, u16::MAX))
        .collect();
    (samples_u16, norm, aw, ah, shifted, masked_read_var_rgb)
}

/// Decodes a Fujifilm X-Trans (`6×6` CFA) DNG negative into a [`DecodedDngXTransMosaic`].
///
/// Returns `Ok(None)` when `bytes` is not a `6×6` X-Trans CFA DNG (for example, `2×2` Bayer or
/// `LinearRaw` DNGs), allowing callers to dispatch cleanly without touching Bayer paths.
///
/// # Errors
///
/// Returns [`DngError`] when `bytes` declares a `6×6` X-Trans CFA IFD whose strip/tile stream or
/// dimensions are malformed or unsupported.
pub fn decode_dng_xtrans_mosaic(bytes: &[u8]) -> Result<Option<DecodedDngXTransMosaic>, DngError> {
    let Some(order) = tiff_order(bytes) else {
        return Ok(None);
    };
    let Some(primary) = find_primary_raw_ifd(bytes, order, Some(PHOTOMETRIC_CFA)) else {
        return Ok(None);
    };
    let layout = parse_image_layout(bytes, order, &primary.entries, PHOTOMETRIC_CFA, 1)?;
    let Some(RawCfaLayout::XTrans(raw_xtrans)) =
        RawCfaLayout::from_dng_pattern(layout.cfa_repeat_dim, &layout.cfa_pattern)
    else {
        return Ok(None);
    };

    let decoded = decode_full_plane(bytes, order, &layout)?;
    let mut metadata = extract_dng_tiff_metadata(bytes);
    if !is_true_adobe_dng(bytes)
        && metadata.calibration_input.baseline_exposure_ev.is_none()
        && metadata.make.as_deref().is_some_and(|m| !m.is_empty())
    {
        metadata.calibration_input.baseline_exposure_ev =
            Some(VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV);
    }
    let orientation = layout
        .orientation
        .unwrap_or_else(|| ifd0_fallback_orientation(bytes, order));
    let mut calibration = solve_dng_color_calibration(&metadata.calibration_input);
    calibration.source_orientation = orientation;
    let noise_model = extract_explicit_dng_noise_profile_model(bytes);
    let default_crop = layout.default_crop.or(metadata.default_crop);

    let dims = (layout.width, layout.height);
    let (mut samples, mut cfa_f32, mut aw, mut ah, mut shifted_cfa, masked_read_var_rgb) =
        match decoded {
            DecodedSamples::U16 {
                samples,
                native_bps,
            } => prepare_uint_xtrans_plane(
                samples,
                native_bps,
                dims,
                raw_xtrans,
                calibration.wb_gains,
                &mut metadata,
            ),
            DecodedSamples::F32(floats) => prepare_float_xtrans_plane(
                floats,
                dims,
                raw_xtrans,
                calibration.wb_gains,
                &mut metadata,
            ),
        };

    apply_stage2_xtrans_opcodes(&metadata, aw, ah, &mut cfa_f32);
    for trim in metadata.opcodes.trim_bounds_2.clone() {
        if let Some((trimmed_f32, nw, nh, t_top, t_left)) =
            apply_trim_bounds_f32(&cfa_f32, (aw, ah), &trim)
        {
            if let Some((trimmed_u16, _, _, _, _)) =
                apply_trim_bounds_u16(&samples, (aw, ah), &trim)
            {
                samples = trimmed_u16;
            }
            crop_metadata_opcodes_and_gain_table(
                &mut metadata,
                (t_top, t_left),
                (ah, aw),
                (nh, nw),
            );
            cfa_f32 = trimmed_f32;
            aw = nw;
            ah = nh;
            shifted_cfa = shifted_cfa.shifted(t_left, t_top);
        }
    }
    metadata.cfa_layout = Some(RawCfaLayout::XTrans(shifted_cfa));
    metadata.cfa = None;

    Ok(Some(DecodedDngXTransMosaic {
        size: to_dng_size(aw, ah)?,
        bits_per_sample: layout.bps,
        sample_format: u16::try_from(layout.sample_format).unwrap_or(1),
        cfa: shifted_cfa,
        orientation,
        default_crop,
        samples,
        cfa_f32,
        calibration,
        metadata,
        noise_model,
        masked_read_var_rgb,
    }))
}
