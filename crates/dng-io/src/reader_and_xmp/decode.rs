//! Full DNG 1.4–1.7 primary-raw IFD decoder (`IFD0` and `SubIFDs`, striped and tiled, `8..=16`-bit
//! integer + `LinearizationTable`, `SampleFormat = 3` `f16`/`fp24`/`f32` + `Predictor = 3`,
//! `Compression = 1/7/8/32946/34892/52546`) for Bayer CFA and 3-channel `LinearRaw` negatives.

use super::{
    DngTiffMetadata,
    blocks::{DecodedSamples, decode_full_plane, parse_image_layout},
    extract_dng_tiff_metadata, extract_explicit_dng_noise_profile_model,
    extract_optional_dng_noise_model, find_primary_raw_ifd, read_first_uint, tiff_order,
    xmp::{describe_unsupported_raw_container, is_true_adobe_dng, parse_ifd0},
};
use crate::{
    calibration::{
        DngColorCalibration, DngNoiseModel, VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV,
        solve_dng_color_calibration,
    },
    opcodes::{
        apply_opcode_list1_pre_black_cfa, apply_stage1_defect_and_table_opcodes_u16,
        apply_trim_bounds_f32, apply_trim_bounds_rgb_f32, apply_trim_bounds_u16,
        f32_to_u16_clamped,
    },
    strip_and_sensor::SampleByteOrder,
    types::{BayerCfa, CfaColor, DngError, DngErrorKind, DngOrientation, DngRect, DngSize},
};

pub(super) const PHOTOMETRIC_CFA: u32 = 32_803;
const PHOTOMETRIC_LINEAR_RAW: u32 = 34_892;
pub(super) const U16_MAX_F32: f32 = 65_535.0;
pub(super) const UINT_MIN_NORMALIZATION_SPAN: f32 = 1.0;
pub(super) const FLOAT_MIN_NORMALIZATION_SPAN: f32 = 1.0e-6;

/// Complete decoded Bayer CFA DNG mosaic with metadata, color calibration, opcodes, and noise model.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedDngMosaic {
    /// Active mosaic pixel dimensions (`width`, `height`).
    pub size: DngSize,
    /// Original `BitsPerSample` (`8..=32`).
    pub bits_per_sample: u16,
    /// Original TIFF `SampleFormat` (`1` = unsigned integer, `3` = IEEE 754 float).
    pub sample_format: u16,
    /// Bayer CFA layout (shifted when `ActiveArea` begins on an odd row or column).
    pub cfa: BayerCfa,
    /// Stored-to-upright TIFF orientation.
    pub orientation: DngOrientation,
    /// Optional `DefaultCropOrigin` / `DefaultCropSize` rectangle.
    pub default_crop: Option<DngRect>,
    /// Row-major `width * height` linearized `u16` samples.
    pub samples: Vec<u16>,
    /// Unclamped normalized linear `f32` CFA samples (`(x - black) / (white - black)`) populated
    /// whenever the DNG uses IEEE float samples, `BlackLevelDeltaH`/`DeltaV`, `MaskedAreas` dark
    /// subtraction, or a non-`2×2` `BlackLevelRepeatDim` (preserving `< 0.0` and `> 1.0`).
    pub float_samples: Option<Vec<f32>>,
    /// Exact 4-phase black levels in active 2×2 CFA order (`[0.0; 4]` when normalized into `float_samples`).
    pub black_levels: [f32; 4],
    /// Exact 4-phase white levels in active 2×2 CFA order (`[1.0; 4]` when normalized into `float_samples`).
    pub white_levels: [f32; 4],
    /// Solved DNG dual-illuminant color calibration.
    pub calibration: DngColorCalibration,
    /// Extracted metadata and staged `OpcodeList1/2/3`.
    pub metadata: DngTiffMetadata,
    /// Optional calibrated explicit `0xC761` Poisson-Gaussian noise model.
    pub noise_model: Option<DngNoiseModel>,
    /// Optional pre-crop per-channel `[b_R, b_G, b_B]` optical-black MAD read-noise variance
    /// measured across DNG `MaskedAreas` (`0xC68E`) before `ActiveArea` cropping.
    pub masked_read_var_rgb: Option<[f32; 3]>,
}

impl DecodedDngMosaic {
    /// Returns unclamped black-subtracted, white-normalized scene-linear `f32` CFA samples
    /// (`0.0` = optical black, `1.0` = sensor white, `< 0.0` and `> 1.0` preserved).
    #[must_use]
    pub fn to_normalized_linear_cfa(&self) -> Vec<f32> {
        if let Some(ref f) = self.float_samples {
            return f.clone();
        }
        let (w, h) = (self.size.width as usize, self.size.height as usize);
        let spans: [f32; 4] = std::array::from_fn(|p| {
            1.0 / (self.white_levels[p] - self.black_levels[p]).max(1.0e-6)
        });
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h {
            let row_bit = (y & 1) << 1;
            for x in 0..w {
                let p = row_bit | (x & 1);
                out.push((f32::from(self.samples[y * w + x]) - self.black_levels[p]) * spans[p]);
            }
        }
        out
    }
}

/// Decoded 3-channel DNG `LinearRaw` (`PhotometricInterpretation = 34892`, `SamplesPerPixel = 3`)
/// image prior to color-matrix rendering, preserving `< 0.0` shadow noise and `> 1.0` HDR headroom.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedDngLinearRaw {
    /// Active image pixel dimensions (`width`, `height`).
    pub size: DngSize,
    /// Original `BitsPerSample` (`8..=32`).
    pub bits_per_sample: u16,
    /// Original TIFF `SampleFormat` (`1` = unsigned int, `3` = IEEE float).
    pub sample_format: u16,
    /// Stored-to-upright TIFF orientation.
    pub orientation: DngOrientation,
    /// Optional `DefaultCropOrigin` / `DefaultCropSize` rectangle.
    pub default_crop: Option<DngRect>,
    /// Unclamped linear camera RGB `[R, G, B]` samples after `LinearizationTable`, `ActiveArea`,
    /// `OpcodeList1`, per-channel `BlackLevel` + `BlackLevelDeltaH/V`, and `WhiteLevel` scaling
    /// (prior to white-balance multiplication).
    pub camera_rgb: Vec<[f32; 3]>,
    /// Solved DNG color calibration.
    pub calibration: DngColorCalibration,
    /// Extracted metadata (including staged `OpcodeList1/2/3` and optional `ProfileGainTableMap`).
    pub metadata: DngTiffMetadata,
    /// Optional calibrated/ISO noise model.
    pub noise_model: Option<DngNoiseModel>,
}

pub(super) fn apply_linearization_lut_in_place(samples: &mut [u16], lut: &[u16]) {
    if lut.is_empty() {
        return;
    }
    let last = lut.len() - 1;
    // Fast skip for identity LUTs (e.g. 8-bit 0..=255 table).
    if lut.iter().enumerate().all(|(i, &v)| usize::from(v) == i) {
        return;
    }
    for s in samples {
        *s = lut[usize::from(*s).min(last)];
    }
}

fn measure_masked_areas_cfa_black(
    samples_f32: &dyn Fn(usize) -> f32,
    (full_w, full_h): (usize, usize),
    masked_areas: &[[usize; 4]],
) -> Option<[f32; 4]> {
    if masked_areas.is_empty() || full_w == 0 || full_h == 0 {
        return None;
    }
    let mut sums = [0.0_f64; 4];
    let mut counts = [0_u64; 4];
    for &[t, l, b, r] in masked_areas {
        let (bt, rt) = (b.min(full_h), r.min(full_w));
        for y in t.min(bt)..bt {
            for x in l.min(rt)..rt {
                let phase = ((y & 1) << 1) | (x & 1);
                sums[phase] += f64::from(samples_f32(y * full_w + x));
                counts[phase] += 1;
            }
        }
    }
    if counts.iter().all(|&c| c == 0) {
        return None;
    }
    let total_sum: f64 = sums.iter().sum();
    let total_cnt: u64 = counts.iter().sum();
    #[expect(
        clippy::cast_precision_loss,
        reason = "sensor pixel counts fit well inside 53-bit f64 mantissa"
    )]
    let fallback = crate::types::f64_to_f32(total_sum / (total_cnt.max(1) as f64));
    Some(std::array::from_fn(|p| {
        if counts[p] > 0 {
            #[expect(
                clippy::cast_precision_loss,
                reason = "phase pixel counts fit well inside 53-bit f64 mantissa"
            )]
            let mean = sums[p] / (counts[p] as f64);
            crate::types::f64_to_f32(mean)
        } else {
            fallback
        }
    }))
}

const fn shift_cfa(cfa: BayerCfa, left: usize, top: usize) -> BayerCfa {
    let cur = cfa.cell();
    let (dx, dy) = (left & 1, top & 1);
    let shifted = [
        cur[(dy << 1) | dx],
        cur[(dy << 1) | (dx ^ 1)],
        cur[((dy ^ 1) << 1) | dx],
        cur[((dy ^ 1) << 1) | (dx ^ 1)],
    ];
    match shifted {
        [
            CfaColor::Red,
            CfaColor::Green,
            CfaColor::Green,
            CfaColor::Blue,
        ] => BayerCfa::Rggb,
        [
            CfaColor::Blue,
            CfaColor::Green,
            CfaColor::Green,
            CfaColor::Red,
        ] => BayerCfa::Bggr,
        [
            CfaColor::Green,
            CfaColor::Red,
            CfaColor::Blue,
            CfaColor::Green,
        ] => BayerCfa::Grbg,
        _ => BayerCfa::Gbrg,
    }
}

pub(super) fn crop_plane<T: Copy>(
    data: Vec<T>,
    (full_w, full_h, spp): (usize, usize, usize),
    active_area: Option<[usize; 4]>,
) -> (Vec<T>, usize, usize, usize, usize) {
    let Some([t, l, b, r]) = active_area else {
        return (data, full_w, full_h, 0, 0);
    };
    let (bt, rt) = (b.min(full_h), r.min(full_w));
    if bt <= t || rt <= l || (t == 0 && l == 0 && bt == full_h && rt == full_w) {
        return (data, full_w, full_h, 0, 0);
    }
    let (aw, ah) = (rt - l, bt - t);
    let mut out = Vec::with_capacity(aw * ah * spp);
    for y in 0..ah {
        let s0 = ((t + y) * full_w + l) * spp;
        out.extend_from_slice(&data[s0..s0 + aw * spp]);
    }
    (out, aw, ah, t, l)
}

pub(super) fn ifd0_fallback_orientation(bytes: &[u8], order: SampleByteOrder) -> DngOrientation {
    parse_ifd0(bytes, order)
        .ok()
        .and_then(|(_, _, _, e)| {
            let tag = e.iter().find(|x| x.tag == 0x0112)?;
            let v = read_first_uint(
                bytes,
                order,
                tag.pos,
                tag.ft,
                usize::try_from(tag.count).ok()?,
            )?;
            DngOrientation::from_tag_value(u16::try_from(v).ok()?).ok()
        })
        .unwrap_or(DngOrientation::TopLeft)
}

pub(super) fn default_uint_white_level(bps: u16, lut: &[u16]) -> f32 {
    if let Some(&mx) = lut.iter().max()
        && !(bps == 8 && mx == 255)
    {
        return f32::from(mx.max(1));
    }
    let shift = u32::from(bps.clamp(1, 16));
    #[expect(
        clippy::cast_precision_loss,
        reason = "(1 << 16) - 1 = 65535 fits losslessly in f32"
    )]
    let wl = ((1_u32 << shift) - 1) as f32;
    wl
}

struct FloatBayerTrimState {
    samples: Vec<f32>,
    width: usize,
    height: usize,
    cfa: BayerCfa,
    blacks: [f32; 4],
    whites: [f32; 4],
}

fn apply_bayer_trim_list_f32(
    st: &mut FloatBayerTrimState,
    metadata: &mut DngTiffMetadata,
    trims: &[crate::opcodes::DngTrimBoundsOpcode],
    shift_levels: bool,
) {
    for trim in trims {
        if let Some((trimmed, nw, nh, t_top, t_left)) =
            apply_trim_bounds_f32(&st.samples, (st.width, st.height), trim)
        {
            crop_metadata_opcodes_and_gain_table(
                metadata,
                (t_top, t_left),
                (st.height, st.width),
                (nh, nw),
            );
            st.samples = trimmed;
            st.width = nw;
            st.height = nh;
            st.cfa = shift_cfa(st.cfa, t_left, t_top);
            if shift_levels {
                st.blacks = shift_quad(st.blacks, t_left, t_top);
                st.whites = shift_quad(st.whites, t_left, t_top);
            }
        }
    }
}

fn finalize_float_mosaic(
    floats: Vec<f32>,
    layout: &super::blocks::IfdImageLayout,
    (raw_cfa, orientation, default_crop): (BayerCfa, DngOrientation, Option<DngRect>),
    calibration: &DngColorCalibration,
    mut metadata: DngTiffMetadata,
    noise_model: Option<DngNoiseModel>,
) -> Result<DecodedDngMosaic, DngError> {
    let masked_bl = if metadata.black_levels_f32.is_none() {
        measure_masked_areas_cfa_black(
            &|i| floats[i],
            (layout.width, layout.height),
            &metadata.masked_areas,
        )
    } else {
        None
    };
    let black_quad = metadata.black_levels_f32.or(masked_bl).unwrap_or([0.0; 4]);
    let white_quad = metadata.white_levels_f32.unwrap_or([1.0; 4]);
    let masked_read_var_rgb = DngNoiseModel::measure_bayer_masked_areas_read_var_rgb(
        &|i| floats[i],
        (layout.width, layout.height),
        &metadata.masked_areas,
        raw_cfa,
        (black_quad, white_quad, FLOAT_MIN_NORMALIZATION_SPAN),
    );
    let (mut cropped, aw, ah, top, left) = crop_plane(
        floats,
        (layout.width, layout.height, 1),
        metadata.active_area,
    );
    crop_metadata_opcodes_and_gain_table(
        &mut metadata,
        (top, left),
        (layout.height, layout.width),
        (ah, aw),
    );
    if !metadata.opcodes.opcode_list_1.is_empty() {
        crate::opcodes::apply_opcode_list2_linear_cfa(
            &metadata.opcodes.opcode_list_1,
            aw,
            ah,
            &mut cropped,
        );
    }
    let mut st = FloatBayerTrimState {
        samples: cropped,
        width: aw,
        height: ah,
        cfa: shift_cfa(raw_cfa, left, top),
        blacks: metadata
            .black_levels_f32
            .or_else(|| masked_bl.map(|b| shift_quad(b, left, top)))
            .unwrap_or([0.0; 4]),
        whites: metadata.white_levels_f32.unwrap_or([1.0; 4]),
    };
    let trims1 = metadata.opcodes.trim_bounds_1.clone();
    apply_bayer_trim_list_f32(&mut st, &mut metadata, &trims1, true);
    st.samples = normalize_cfa_with_grid_and_deltas(
        &|i| st.samples[i],
        (st.width, st.height),
        &metadata,
        st.blacks,
        st.whites,
        FLOAT_MIN_NORMALIZATION_SPAN,
    );
    let trims2 = metadata.opcodes.trim_bounds_2.clone();
    apply_bayer_trim_list_f32(&mut st, &mut metadata, &trims2, false);
    let samples: Vec<u16> = st
        .samples
        .iter()
        .map(|&v| f32_to_u16_clamped(v.clamp(0.0, 1.0) * U16_MAX_F32, u16::MAX))
        .collect();
    Ok(DecodedDngMosaic {
        size: to_dng_size(st.width, st.height)?,
        bits_per_sample: layout.bps,
        sample_format: u16::try_from(layout.sample_format).unwrap_or(3),
        cfa: st.cfa,
        orientation,
        default_crop,
        samples,
        float_samples: Some(st.samples),
        black_levels: [0.0; 4],
        white_levels: [1.0; 4],
        calibration: *calibration,
        metadata,
        noise_model,
        masked_read_var_rgb,
    })
}

struct UintBayerTrimState {
    samples: Vec<u16>,
    float_samples: Option<Vec<f32>>,
    width: usize,
    height: usize,
    cfa: BayerCfa,
    blacks: [f32; 4],
    whites: [f32; 4],
}

fn apply_bayer_trim_list_u16(
    st: &mut UintBayerTrimState,
    metadata: &mut DngTiffMetadata,
    trims: &[crate::opcodes::DngTrimBoundsOpcode],
) {
    for trim in trims {
        if let Some((trimmed, nw, nh, t_top, t_left)) =
            apply_trim_bounds_u16(&st.samples, (st.width, st.height), trim)
        {
            if let Some(ref fl) = st.float_samples
                && let Some((trimmed_f, _, _, _, _)) =
                    apply_trim_bounds_f32(fl, (st.width, st.height), trim)
            {
                st.float_samples = Some(trimmed_f);
            }
            crop_metadata_opcodes_and_gain_table(
                metadata,
                (t_top, t_left),
                (st.height, st.width),
                (nh, nw),
            );
            st.samples = trimmed;
            st.width = nw;
            st.height = nh;
            st.cfa = shift_cfa(st.cfa, t_left, t_top);
            st.blacks = shift_quad(st.blacks, t_left, t_top);
            st.whites = shift_quad(st.whites, t_left, t_top);
        }
    }
}

fn normalize_uint_stage1_with_deltas(
    st: &UintBayerTrimState,
    metadata: &DngTiffMetadata,
) -> Vec<f32> {
    let stage1_src = if metadata.opcodes.has_stage1_defect_or_table_opcodes()
        || !metadata.opcodes.opcode_list_1.is_empty()
    {
        let mut s1 = st.samples.clone();
        apply_stage1_defect_and_table_opcodes_u16(
            &mut s1,
            st.width,
            st.height,
            &metadata.opcodes.bad_pixels_const_1,
            &metadata.opcodes.bad_pixels_list_1,
            &metadata.opcodes.map_tables_1,
        );
        apply_opcode_list1_pre_black_cfa(
            &metadata.opcodes.opcode_list_1,
            st.width,
            st.height,
            &mut s1,
        );
        std::borrow::Cow::Owned(s1)
    } else {
        std::borrow::Cow::Borrowed(st.samples.as_slice())
    };
    normalize_cfa_with_grid_and_deltas(
        &|i| f32::from(stage1_src[i]),
        (st.width, st.height),
        metadata,
        st.blacks,
        st.whites,
        UINT_MIN_NORMALIZATION_SPAN,
    )
}

fn finalize_uint_mosaic(
    mut samples: Vec<u16>,
    native_bps: u16,
    layout: &super::blocks::IfdImageLayout,
    (raw_cfa, orientation, default_crop): (BayerCfa, DngOrientation, Option<DngRect>),
    calibration: &DngColorCalibration,
    mut metadata: DngTiffMetadata,
    noise_model: Option<DngNoiseModel>,
) -> Result<DecodedDngMosaic, DngError> {
    let has_deltas =
        !metadata.black_level_delta_h.is_empty() || !metadata.black_level_delta_v.is_empty();
    let [rr, rc] = metadata.black_level_repeat_dim;
    let non_quad_repeat = rr > 2 || rc > 2;
    apply_linearization_lut_in_place(&mut samples, &metadata.linearization_table);
    let masked_bl = if metadata.black_levels_f32.is_none() {
        measure_masked_areas_cfa_black(
            &|i| f32::from(samples[i]),
            (layout.width, layout.height),
            &metadata.masked_areas,
        )
    } else {
        None
    };
    let def_wl = default_uint_white_level(native_bps, &metadata.linearization_table);
    let black_quad = metadata.black_levels_f32.or(masked_bl).unwrap_or([0.0; 4]);
    let white_quad = metadata.white_levels_f32.unwrap_or([def_wl; 4]);
    let masked_read_var_rgb = DngNoiseModel::measure_bayer_masked_areas_read_var_rgb(
        &|i| f32::from(samples[i]),
        (layout.width, layout.height),
        &metadata.masked_areas,
        raw_cfa,
        (black_quad, white_quad, UINT_MIN_NORMALIZATION_SPAN),
    );
    let (cropped, aw, ah, top, left) = crop_plane(
        samples,
        (layout.width, layout.height, 1),
        metadata.active_area,
    );
    crop_metadata_opcodes_and_gain_table(
        &mut metadata,
        (top, left),
        (layout.height, layout.width),
        (ah, aw),
    );
    let mut st = UintBayerTrimState {
        samples: cropped,
        float_samples: None,
        width: aw,
        height: ah,
        cfa: shift_cfa(raw_cfa, left, top),
        blacks: metadata
            .black_levels_f32
            .or_else(|| masked_bl.map(|b| shift_quad(b, left, top)))
            .unwrap_or([0.0; 4]),
        whites: metadata.white_levels_f32.unwrap_or([def_wl; 4]),
    };
    let trims1 = metadata.opcodes.trim_bounds_1.clone();
    apply_bayer_trim_list_u16(&mut st, &mut metadata, &trims1);
    if has_deltas || non_quad_repeat {
        st.float_samples = Some(normalize_uint_stage1_with_deltas(&st, &metadata));
    }
    let trims2 = metadata.opcodes.trim_bounds_2.clone();
    apply_bayer_trim_list_u16(&mut st, &mut metadata, &trims2);
    if masked_bl.is_some() && metadata.black_levels_f32.is_none() {
        metadata.black_levels_f32 = Some(st.blacks);
    }
    if st.float_samples.is_some() {
        st.blacks = metadata.black_levels_f32.unwrap_or(st.blacks);
    }
    Ok(DecodedDngMosaic {
        size: to_dng_size(st.width, st.height)?,
        bits_per_sample: layout.bps,
        sample_format: u16::try_from(layout.sample_format).unwrap_or(1),
        cfa: st.cfa,
        orientation,
        default_crop,
        samples: st.samples,
        float_samples: st.float_samples,
        black_levels: st.blacks,
        white_levels: st.whites,
        calibration: *calibration,
        metadata,
        noise_model,
        masked_read_var_rgb,
    })
}

/// Decodes a DNG 1.4–1.7 Bayer CFA negative (`IFD0` or `SubIFDs`, striped or tiled, `8..=16`-bit
/// integer + `LinearizationTable`, `SampleFormat = 3` IEEE float `f16`/`fp24`/`f32` + `Predictor = 3`,
/// `Compression = 1` uncompressed, `7` `SOF3` lossless JPEG, `8`/`32946` Deflate, and `52546`
/// JPEG XL) into a [`DecodedDngMosaic`].
///
/// # Errors
///
/// Returns [`DngError`] for malformed containers, unsupported layouts, or corrupt strips/tiles.
pub fn decode_dng_mosaic(bytes: &[u8]) -> Result<DecodedDngMosaic, DngError> {
    if let Some(unsupported_msg) = describe_unsupported_raw_container(bytes) {
        return Err(DngError::new(
            DngErrorKind::UnsupportedFormat,
            unsupported_msg,
        ));
    }
    let order = tiff_order(bytes)
        .ok_or_else(|| DngError::new(DngErrorKind::UnsupportedFormat, "not a TIFF/DNG buffer"))?;
    let primary = find_primary_raw_ifd(bytes, order, Some(PHOTOMETRIC_CFA)).ok_or_else(|| {
        DngError::new(
            DngErrorKind::UnsupportedFormat,
            "no primary Bayer CFA image IFD found",
        )
    })?;
    let layout = parse_image_layout(bytes, order, &primary.entries, PHOTOMETRIC_CFA, 1)?;
    let raw_cfa = BayerCfa::from_dng_pattern(&layout.cfa_pattern).ok_or_else(|| {
        DngError::new(
            DngErrorKind::UnsupportedCfa,
            "unsupported or missing CFAPattern",
        )
    })?;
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

    match decoded {
        DecodedSamples::U16 {
            samples,
            native_bps,
        } => finalize_uint_mosaic(
            samples,
            native_bps,
            &layout,
            (raw_cfa, orientation, default_crop),
            &calibration,
            metadata,
            noise_model,
        ),
        DecodedSamples::F32(floats) => finalize_float_mosaic(
            floats,
            &layout,
            (raw_cfa, orientation, default_crop),
            &calibration,
            metadata,
            noise_model,
        ),
    }
}

fn apply_linear_raw_trim_bounds(
    camera_rgb: &mut Vec<[f32; 3]>,
    (aw, ah): &mut (usize, usize),
    metadata: &mut DngTiffMetadata,
) {
    let all_trims: Vec<_> = metadata
        .opcodes
        .trim_bounds_1
        .iter()
        .chain(&metadata.opcodes.trim_bounds_2)
        .chain(&metadata.opcodes.trim_bounds_3)
        .copied()
        .collect();
    for trim in all_trims {
        if let Some((trimmed, nw, nh, t_top, t_left)) =
            apply_trim_bounds_rgb_f32(camera_rgb, (*aw, *ah), &trim)
        {
            crop_metadata_opcodes_and_gain_table(metadata, (t_top, t_left), (*ah, *aw), (nh, nw));
            *camera_rgb = trimmed;
            *aw = nw;
            *ah = nh;
        }
    }
}

fn normalize_decoded_linear_raw(
    decoded: DecodedSamples,
    layout: &super::blocks::IfdImageLayout,
    metadata: &mut DngTiffMetadata,
) -> (Vec<[f32; 3]>, usize, usize) {
    match decoded {
        DecodedSamples::U16 {
            mut samples,
            native_bps,
        } => {
            apply_linearization_lut_in_place(&mut samples, &metadata.linearization_table);
            let (mut cropped, aw, ah, top, left) = crop_plane(
                samples,
                (layout.width, layout.height, 3),
                metadata.active_area,
            );
            crop_metadata_opcodes_and_gain_table(
                metadata,
                (top, left),
                (layout.height, layout.width),
                (ah, aw),
            );
            apply_opcode_list1_rgb_u16(&metadata.opcodes.opcode_list_1, aw, ah, &mut cropped);
            let def_wl = default_uint_white_level(native_bps, &metadata.linearization_table);
            let blacks = metadata.black_levels_rgb.unwrap_or([0.0; 3]);
            let whites = metadata.white_levels_rgb.unwrap_or([def_wl; 3]);
            let rgb = normalize_rgb_plane(
                &|idx| f32::from(cropped[idx]),
                (aw, ah),
                blacks,
                whites,
                &metadata.black_level_delta_h,
                &metadata.black_level_delta_v,
                UINT_MIN_NORMALIZATION_SPAN,
            );
            (rgb, aw, ah)
        }
        DecodedSamples::F32(floats) => {
            let (mut cropped, aw, ah, top, left) = crop_plane(
                floats,
                (layout.width, layout.height, 3),
                metadata.active_area,
            );
            crop_metadata_opcodes_and_gain_table(
                metadata,
                (top, left),
                (layout.height, layout.width),
                (ah, aw),
            );
            apply_opcode_list1_rgb_f32(&metadata.opcodes.opcode_list_1, aw, ah, &mut cropped);
            let blacks = metadata.black_levels_rgb.unwrap_or([0.0; 3]);
            let whites = metadata.white_levels_rgb.unwrap_or([1.0; 3]);
            let rgb = normalize_rgb_plane(
                &|idx| cropped[idx],
                (aw, ah),
                blacks,
                whites,
                &metadata.black_level_delta_h,
                &metadata.black_level_delta_v,
                FLOAT_MIN_NORMALIZATION_SPAN,
            );
            (rgb, aw, ah)
        }
    }
}

/// Decodes a 3-channel DNG `LinearRaw` (`PhotometricInterpretation = 34892`, `SamplesPerPixel = 3`)
/// image (`IFD0` or `SubIFDs`, striped or tiled, `8/10/12/14/16`-bit int + `LinearizationTable`,
/// `SampleFormat = 3` `f16`/`fp24`/`f32` + `Predictor = 3`, `Compression = 1 / 7 / 8 / 32946 / 34892 / 52546`).
///
/// Returns `Ok(None)` when `bytes` is not a 3-channel `LinearRaw` DNG.
///
/// # Errors
///
/// Returns [`DngError`] when `bytes` declares a 3-channel `LinearRaw` IFD with corrupt or
/// unsupported strip/tile data.
pub fn decode_dng_linear_raw(bytes: &[u8]) -> Result<Option<DecodedDngLinearRaw>, DngError> {
    let Some(order) = tiff_order(bytes) else {
        return Ok(None);
    };
    let Some(primary) = find_primary_raw_ifd(bytes, order, Some(PHOTOMETRIC_LINEAR_RAW)) else {
        return Ok(None);
    };
    let spp = primary
        .entries
        .iter()
        .find(|e| e.tag == 0x0115)
        .and_then(|e| read_first_uint(bytes, order, e.pos, e.ft, usize::try_from(e.count).ok()?))
        .unwrap_or(1);
    if spp != 3 {
        return Ok(None);
    }
    let layout = parse_image_layout(bytes, order, &primary.entries, PHOTOMETRIC_LINEAR_RAW, 3)?;
    let decoded = decode_full_plane(bytes, order, &layout)?;
    let mut metadata = extract_dng_tiff_metadata(bytes);
    let orientation = layout
        .orientation
        .unwrap_or_else(|| ifd0_fallback_orientation(bytes, order));
    let mut calibration = solve_dng_color_calibration(&metadata.calibration_input);
    calibration.source_orientation = orientation;
    let noise_model = extract_optional_dng_noise_model(bytes);
    let default_crop = layout.default_crop.or(metadata.default_crop);

    let (mut camera_rgb, aw, ah) = normalize_decoded_linear_raw(decoded, &layout, &mut metadata);
    if camera_rgb.len() != aw * ah {
        camera_rgb.truncate(aw * ah);
    }
    let mut dims = (aw, ah);
    apply_linear_raw_trim_bounds(&mut camera_rgb, &mut dims, &mut metadata);
    let (aw, ah) = dims;
    Ok(Some(DecodedDngLinearRaw {
        size: to_dng_size(aw, ah)?,
        bits_per_sample: layout.bps,
        sample_format: u16::try_from(layout.sample_format).unwrap_or(1),
        orientation,
        default_crop,
        camera_rgb,
        calibration,
        metadata,
        noise_model,
    }))
}

fn normalize_cfa_with_grid_and_deltas(
    sample_at: &dyn Fn(usize) -> f32,
    (aw, ah): (usize, usize),
    meta: &DngTiffMetadata,
    bl_quad: [f32; 4],
    wl_quad: [f32; 4],
    min_span: f32,
) -> Vec<f32> {
    let [rr, rc] = meta.black_level_repeat_dim;
    let use_grid = rr >= 1 && rc >= 1 && meta.black_level_grid.len() >= rr * rc;
    let mut out = Vec::with_capacity(aw * ah);
    for y in 0..ah {
        let dv = meta.black_level_delta_v.get(y).copied().unwrap_or(0.0);
        for x in 0..aw {
            let dh = meta.black_level_delta_h.get(x).copied().unwrap_or(0.0);
            let phase = ((y & 1) << 1) | (x & 1);
            let base_b = if use_grid {
                meta.black_level_grid[(y % rr) * rc + (x % rc)]
            } else {
                bl_quad[phase]
            };
            let total_black = base_b + dv + dh;
            let span = (wl_quad[phase] - total_black).max(min_span);
            out.push((sample_at(y * aw + x) - total_black) / span);
        }
    }
    out
}

fn normalize_rgb_plane(
    sample_at: &dyn Fn(usize) -> f32,
    (aw, ah): (usize, usize),
    blacks: [f32; 3],
    whites: [f32; 3],
    delta_h: &[f32],
    delta_v: &[f32],
    min_span: f32,
) -> Vec<[f32; 3]> {
    let mut out = Vec::with_capacity(aw * ah);
    for y in 0..ah {
        let dv = delta_v.get(y).copied().unwrap_or(0.0);
        for x in 0..aw {
            let d = dv + delta_h.get(x).copied().unwrap_or(0.0);
            let base = (y * aw + x) * 3;
            out.push(std::array::from_fn(|c| {
                let total_black = blacks[c] + d;
                let span = (whites[c] - total_black).max(min_span);
                (sample_at(base + c) - total_black) / span
            }));
        }
    }
    out
}

fn apply_opcode_list1_rgb_u16(
    ops: &[crate::opcodes::DngGainMapOpcode],
    width: usize,
    height: usize,
    samples: &mut [u16],
) {
    for gm in ops {
        if gm.map_planes == 0 {
            continue;
        }
        let (rp, cp) = (gm.row_pitch.max(1), gm.col_pitch.max(1));
        let p_end = (gm.plane + gm.planes).min(3);
        let mut row = gm.top;
        while row < gm.bottom.min(height) {
            let mut col = gm.left;
            while col < gm.right.min(width) {
                let base = (row * width + col) * 3;
                for ch in gm.plane..p_end {
                    let mp = (ch - gm.plane).min(gm.map_planes - 1);
                    let gain = gm.sample_gain_for_plane(row, col, height, width, mp);
                    samples[base + ch] =
                        f32_to_u16_clamped(f32::from(samples[base + ch]) * gain, u16::MAX);
                }
                col = col.saturating_add(cp);
            }
            row = row.saturating_add(rp);
        }
    }
}

fn apply_opcode_list1_rgb_f32(
    ops: &[crate::opcodes::DngGainMapOpcode],
    w: usize,
    h: usize,
    samples: &mut [f32],
) {
    for gm in ops {
        if gm.map_planes == 0 {
            continue;
        }
        let (rp, cp) = (gm.row_pitch.max(1), gm.col_pitch.max(1));
        let p_end = (gm.plane + gm.planes).min(3);
        let mut r = gm.top;
        while r < gm.bottom.min(h) {
            let mut c = gm.left;
            while c < gm.right.min(w) {
                let base = (r * w + c) * 3;
                for ch in gm.plane..p_end {
                    let mp = (ch - gm.plane).min(gm.map_planes - 1);
                    samples[base + ch] *= gm.sample_gain_for_plane(r, c, h, w, mp);
                }
                c = c.saturating_add(cp);
            }
            r = r.saturating_add(rp);
        }
    }
}

fn crop_metadata_opcodes(
    meta: &mut DngTiffMetadata,
    (top, left): (usize, usize),
    (full_h, full_w): (usize, usize),
    (ah, aw): (usize, usize),
) {
    if top == 0 && left == 0 && ah == full_h && aw == full_w {
        return;
    }
    for list in [
        &mut meta.opcodes.opcode_list_1,
        &mut meta.opcodes.opcode_list_2,
        &mut meta.opcodes.opcode_list_3,
    ] {
        *list = list
            .iter()
            .filter_map(|gm| gm.cropped_to_active_area(top, left, ah, aw))
            .collect();
    }
}

pub(super) fn crop_metadata_opcodes_and_gain_table(
    meta: &mut DngTiffMetadata,
    (top, left): (usize, usize),
    (full_h, full_w): (usize, usize),
    (ah, aw): (usize, usize),
) {
    crop_metadata_opcodes(meta, (top, left), (full_h, full_w), (ah, aw));
    if let Some(ref gtm) = meta.profile_gain_table_map {
        meta.profile_gain_table_map =
            Some(gtm.cropped_to_active_area((top, left), (full_h, full_w), (ah, aw)));
    }
}

const fn shift_quad(q: [f32; 4], left: usize, top: usize) -> [f32; 4] {
    let (dx, dy) = (left & 1, top & 1);
    [
        q[(dy << 1) | dx],
        q[(dy << 1) | (dx ^ 1)],
        q[((dy ^ 1) << 1) | dx],
        q[((dy ^ 1) << 1) | (dx ^ 1)],
    ]
}

pub(super) fn to_dng_size(w: usize, h: usize) -> Result<DngSize, DngError> {
    Ok(DngSize {
        width: u32::try_from(w).map_err(|_| DngError::new(DngErrorKind::Decode, "width > u32"))?,
        height: u32::try_from(h)
            .map_err(|_| DngError::new(DngErrorKind::Decode, "height > u32"))?,
    })
}
