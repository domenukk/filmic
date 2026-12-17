//! TIFF/DNG IFD0 and Exif `SubIFD` binary entry builder and serializer for [`super`].

use super::{
    ANALOG_BALANCE_TAG, BASELINE_EXPOSURE_EPSILON_EV, BLACK_LEVEL_TAG, CAMERA_CALIBRATION_1_TAG,
    CAMERA_CALIBRATION_2_TAG, CFA_PATTERN_TAG, CFA_REPEAT_PATTERN_DIM_TAG, CaptureAcquisition,
    DEFAULT_CROP_ORIGIN_TAG, DEFAULT_CROP_SIZE_TAG, DEFAULT_DNG_MAKE, DEFAULT_DNG_MODEL,
    DNG_BACKWARD_VERSION_TAG, DNG_VERSION_TAG, DngGps, DngProfileAndCfaSpec,
    LINEARIZATION_TABLE_TAG, PostRawExposureMetadata, SensorDngMetadata,
    SensorDngOpticalCalibration, TAG_BASELINE_EXPOSURE, TAG_GPS_IFD_POINTER, TAG_NOISE_PROFILE,
    TAG_OPCODE_LIST_1, TAG_OPCODE_LIST_2, TAG_OPCODE_LIST_3, TAG_RECOMMENDED_EXPOSURE_INDEX,
    TAG_SENSITIVITY_TYPE, TAG_XMP, UNIQUE_CAMERA_MODEL_TAG, WHITE_LEVEL_TAG,
};
use crate::{
    codecs::{TIFF_SAMPLE_FORMAT_IEEEFP, TIFF_SAMPLE_FORMAT_UINT},
    opcodes::build_gain_map_opcode_list2,
    profile_tables::{
        DngProfileTables, TAG_PROFILE_HUE_SAT_MAP_DATA_1, TAG_PROFILE_HUE_SAT_MAP_DATA_2,
        TAG_PROFILE_HUE_SAT_MAP_DIMS, TAG_PROFILE_HUE_SAT_MAP_ENCODING,
        TAG_PROFILE_LOOK_TABLE_DATA, TAG_PROFILE_LOOK_TABLE_DIMS, TAG_PROFILE_LOOK_TABLE_ENCODING,
        TAG_PROFILE_TONE_CURVE,
    },
    strip_and_sensor::{
        SensorBlackLevels, order_rggb_black_levels_to_cfa_f32, quantize_cfa_black_levels,
        scale_cfa_black_levels_f32,
    },
    types::{
        DngError, DngErrorKind, DngSize, DngTimestamp, RawCfaLayout, Srational, Urational,
        round_non_negative_f64_to_u32,
    },
};

const DNG_VERSION_1_4: [u8; 4] = [1, 4, 0, 0];
const DNG_VERSION_1_7: [u8; 4] = [1, 7, 0, 0];
const EXIF_VERSION_2_32: [u8; 4] = *b"0232";
const EXIF_GPS_VERSION_ID: [u8; 4] = [2, 3, 0, 0];
const TAG_GPS_VERSION_ID: u16 = 0x0000;
const TAG_GPS_LATITUDE_REF: u16 = 0x0001;
const TAG_GPS_LATITUDE: u16 = 0x0002;
const TAG_GPS_LONGITUDE_REF: u16 = 0x0003;
const TAG_GPS_LONGITUDE: u16 = 0x0004;
const TAG_GPS_ALTITUDE_REF: u16 = 0x0005;
const TAG_GPS_ALTITUDE: u16 = 0x0006;
const TAG_GPS_TIMESTAMP: u16 = 0x0007;
const TAG_GPS_DATE_STAMP: u16 = 0x001D;
const TIFF_LE_MAGIC: [u8; 4] = [b'I', b'I', 0x2A, 0x00];
const BLACK_LEVEL_RATIONAL_DENOM_U32: u32 = 10_000;
const BLACK_LEVEL_RATIONAL_DENOM: u64 = BLACK_LEVEL_RATIONAL_DENOM_U32 as u64;
const FRACTIONAL_BLACK_EPSILON: f32 = 1.0e-4;
const BLACK_LEVEL_REPEAT_DIM_TAG: u16 = 0xC619;

pub(super) struct HeaderSpec<'a> {
    pub(super) size: DngSize,
    pub(super) bps: u16,
    pub(super) sample_format: u16,
    pub(super) comp: u16,
    pub(super) pred: u16,
    pub(super) dng_17: bool,
    pub(super) wl: u32,
    pub(super) bl_scale: f32,
    pub(super) rps: u32,
    pub(super) strip_lens: &'a [u32],
    pub(super) profile_and_cfa: DngProfileAndCfaSpec<'a>,
}

pub(super) const fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

fn exposure_ns_to_rational(ns: u64) -> Urational {
    const NS_PER_SEC: u64 = 1_000_000_000;
    let g = gcd_u64(ns, NS_PER_SEC).max(1);
    let (mut num, mut den) = (ns / g, NS_PER_SEC / g);
    while num > u64::from(u32::MAX) || den > u64::from(u32::MAX) {
        num = (num / 10).max(1);
        den = (den / 10).max(1);
    }
    Urational(
        u32::try_from(num).unwrap_or(u32::MAX),
        u32::try_from(den).unwrap_or(1).max(1),
    )
}

fn f_number_to_apex(f_num: f64) -> Option<Urational> {
    if !f_num.is_finite() || f_num <= 0.0 {
        return None;
    }
    let av = (2.0 * f_num.log2()).clamp(0.0, 32.0);
    Some(Urational(
        round_non_negative_f64_to_u32(av * 1_000.0),
        1_000,
    ))
}

fn positive_f32_rational(v: f32, denom: u32) -> Urational {
    let scaled = (f64::from(v) * f64::from(denom)).round();
    Urational(round_non_negative_f64_to_u32(scaled), denom.max(1))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to [0.0, 65535.0 * 10_000.0] = 655_350_000 which fits in u64 and u32"
)]
fn black_level_to_rational(level: f32, max_level: u32) -> Urational {
    if !level.is_finite() || level <= 0.0 {
        return Urational(0, 1);
    }
    let upper = f64::from(max_level.min(u32::from(u16::MAX)));
    let clamped = f64::from(level).clamp(0.0, upper);
    let scaled = (clamped * f64::from(BLACK_LEVEL_RATIONAL_DENOM_U32)).round() as u64;
    let g = gcd_u64(scaled, BLACK_LEVEL_RATIONAL_DENOM).max(1);
    let num = scaled / g;
    let den = BLACK_LEVEL_RATIONAL_DENOM / g;
    Urational(
        u32::try_from(num).unwrap_or(u32::MAX),
        u32::try_from(den).unwrap_or(1).max(1),
    )
}

fn quad_has_fractional_black(levels: [f32; 4]) -> bool {
    levels
        .iter()
        .any(|&v| v.is_finite() && (v - v.round()).abs() > FRACTIONAL_BLACK_EPSILON)
}

fn push_quad_black_level(e: &mut Vec<TiffEntry>, scaled: [f32; 4], wl: u32) {
    e.push(TiffEntry::shorts(BLACK_LEVEL_REPEAT_DIM_TAG, &[2, 2]));
    if quad_has_fractional_black(scaled) {
        let max_bl = wl.saturating_sub(1).max(1);
        let rats = scaled.map(|v| black_level_to_rational(v, max_bl));
        e.push(TiffEntry::urats(BLACK_LEVEL_TAG, &rats));
    } else {
        e.push(TiffEntry::shorts(
            BLACK_LEVEL_TAG,
            &quantize_cfa_black_levels(scaled, wl, 1.0),
        ));
    }
}

pub(super) struct TiffEntry {
    pub(super) tag: u16,
    ft: u16,
    count: u32,
    bytes: Vec<u8>,
}

impl TiffEntry {
    fn short(tag: u16, v: u16) -> Self {
        Self {
            tag,
            ft: 3,
            count: 1,
            bytes: v.to_le_bytes().to_vec(),
        }
    }
    fn shorts(tag: u16, vals: &[u16]) -> Self {
        Self {
            tag,
            ft: 3,
            count: u32::try_from(vals.len()).unwrap_or(u32::MAX),
            bytes: vals.iter().flat_map(|v| v.to_le_bytes()).collect(),
        }
    }
    fn long(tag: u16, v: u32) -> Self {
        Self {
            tag,
            ft: 4,
            count: 1,
            bytes: v.to_le_bytes().to_vec(),
        }
    }
    fn longs(tag: u16, vals: &[u32]) -> Self {
        Self {
            tag,
            ft: 4,
            count: u32::try_from(vals.len()).unwrap_or(u32::MAX),
            bytes: vals.iter().flat_map(|v| v.to_le_bytes()).collect(),
        }
    }
    fn raw(tag: u16, ft: u16, vals: &[u8]) -> Self {
        Self {
            tag,
            ft,
            count: u32::try_from(vals.len()).unwrap_or(u32::MAX),
            bytes: vals.to_vec(),
        }
    }
    fn ascii(tag: u16, s: &str) -> Self {
        let mut bytes: Vec<u8> = s.bytes().filter(|&b| b != 0 && b.is_ascii()).collect();
        bytes.push(0);
        Self {
            tag,
            ft: 2,
            count: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
            bytes,
        }
    }
    fn urats(tag: u16, vals: &[Urational]) -> Self {
        let mut bytes = Vec::with_capacity(vals.len() * 8);
        for &Urational(n, d) in vals {
            bytes.extend_from_slice(&n.to_le_bytes());
            bytes.extend_from_slice(&d.max(1).to_le_bytes());
        }
        Self {
            tag,
            ft: 5,
            count: u32::try_from(vals.len()).unwrap_or(u32::MAX),
            bytes,
        }
    }
    fn srats(tag: u16, vals: &[Srational]) -> Self {
        let mut bytes = Vec::with_capacity(vals.len() * 8);
        for &Srational(n, d) in vals {
            bytes.extend_from_slice(&n.to_le_bytes());
            bytes.extend_from_slice(&(if d == 0 { 1 } else { d }).to_le_bytes());
        }
        Self {
            tag,
            ft: 10,
            count: u32::try_from(vals.len()).unwrap_or(u32::MAX),
            bytes,
        }
    }
    fn floats(tag: u16, vals: &[f32]) -> Self {
        Self {
            tag,
            ft: 11,
            count: u32::try_from(vals.len()).unwrap_or(u32::MAX),
            bytes: vals.iter().flat_map(|v| v.to_le_bytes()).collect(),
        }
    }
    fn doubles(tag: u16, vals: &[f64]) -> Self {
        Self {
            tag,
            ft: 12,
            count: u32::try_from(vals.len()).unwrap_or(u32::MAX),
            bytes: vals.iter().flat_map(|v| v.to_le_bytes()).collect(),
        }
    }
}

fn collect_exif_entries(
    time: Option<DngTimestamp>,
    acq: &CaptureAcquisition,
    post: PostRawExposureMetadata,
    model: &str,
) -> Vec<TiffEntry> {
    let mut e = Vec::new();
    if let Some(ns) = acq.exposure_time_ns.filter(|&v| v > 0) {
        e.push(TiffEntry::urats(0x829A, &[exposure_ns_to_rational(ns)]));
    }
    if let Some(fnm) = acq.f_number.filter(|f| f.is_finite() && *f > 0.0) {
        e.push(TiffEntry::urats(0x829D, &[positive_f32_rational(fnm, 100)]));
        if let Some(av) = f_number_to_apex(f64::from(fnm)) {
            e.push(TiffEntry::urats(0x9202, &[av]));
        }
    }
    if let Some(mf) = acq
        .max_aperture_f_number
        .or(acq.f_number)
        .filter(|f| f.is_finite() && *f > 0.0)
        && let Some(mav) = f_number_to_apex(f64::from(mf))
    {
        e.push(TiffEntry::urats(0x9205, &[mav]));
    }
    if let Some(rei) = post
        .recommended_exposure_index
        .filter(|&v| v > 0)
        .or_else(|| acq.iso.filter(|&v| v > 0).map(u32::from))
    {
        e.push(TiffEntry::short(
            0x8827,
            u16::try_from(rei).unwrap_or(u16::MAX),
        ));
        e.push(TiffEntry::short(TAG_SENSITIVITY_TYPE, 2));
        e.push(TiffEntry::long(TAG_RECOMMENDED_EXPOSURE_INDEX, rei));
    }
    if let Some(t) = time {
        let (dt, off) = (t.exif_datetime(), t.exif_offset());
        e.push(TiffEntry::ascii(0x9003, &dt));
        e.push(TiffEntry::ascii(0x9004, &dt));
        e.push(TiffEntry::ascii(0x9010, &off));
        e.push(TiffEntry::ascii(0x9011, &off));
        e.push(TiffEntry::ascii(0x9012, &off));
        e.push(TiffEntry::ascii(0x9291, &t.exif_subsec()));
    }
    if let Some(fl) = acq.focal_length_mm.filter(|f| f.is_finite() && *f > 0.0) {
        e.push(TiffEntry::urats(0x920A, &[positive_f32_rational(fl, 100)]));
        if let Some(fnm) = acq.f_number.filter(|f| f.is_finite() && *f > 0.0) {
            e.push(TiffEntry::ascii(
                0xA434,
                format!("{model} {fl:.1}mm f/{fnm:.2}").trim(),
            ));
        }
    }
    if let Some(f35) = acq.focal_length_35mm.filter(|&v| v > 0) {
        e.push(TiffEntry::short(0xA405, f35));
    }
    if !e.is_empty() {
        e.push(TiffEntry::raw(0x9000, 7, &EXIF_VERSION_2_32));
    }
    e.sort_by_key(|x| x.tag);
    e
}

fn collect_gps_entries(gps: DngGps) -> Vec<TiffEntry> {
    if !gps.is_valid() {
        return Vec::new();
    }
    let mut e = vec![
        TiffEntry::raw(TAG_GPS_VERSION_ID, 1, &EXIF_GPS_VERSION_ID),
        TiffEntry::ascii(TAG_GPS_LATITUDE_REF, gps.latitude_ref()),
        TiffEntry::urats(TAG_GPS_LATITUDE, &gps.latitude_dms()),
        TiffEntry::ascii(TAG_GPS_LONGITUDE_REF, gps.longitude_ref()),
        TiffEntry::urats(TAG_GPS_LONGITUDE, &gps.longitude_dms()),
    ];
    if let Some((alt_ref, alt_rat)) = gps.altitude_ref_and_rational() {
        e.push(TiffEntry::raw(TAG_GPS_ALTITUDE_REF, 1, &[alt_ref]));
        e.push(TiffEntry::urats(TAG_GPS_ALTITUDE, &[alt_rat]));
    }
    if let Some((hms, date_stamp)) = gps.utc_time_and_date_stamp() {
        e.push(TiffEntry::urats(TAG_GPS_TIMESTAMP, &hms));
        e.push(TiffEntry::ascii(TAG_GPS_DATE_STAMP, &date_stamp));
    }
    e.sort_by_key(|x| x.tag);
    e
}

fn push_calib_tags(
    e: &mut Vec<TiffEntry>,
    spec: &HeaderSpec<'_>,
    meta: &SensorDngMetadata<'_>,
    post: PostRawExposureMetadata,
    extra: SensorDngOpticalCalibration<'_>,
) {
    let is_float = u32::from(spec.sample_format) == TIFF_SAMPLE_FORMAT_IEEEFP;
    if is_float {
        e.push(TiffEntry::urats(BLACK_LEVEL_TAG, &[Urational(0, 1)]));
        e.push(TiffEntry::long(WHITE_LEVEL_TAG, 1));
    } else {
        match meta.black_levels {
            SensorBlackLevels::Scalar(bl) => {
                if (spec.bl_scale - 1.0).abs() > FRACTIONAL_BLACK_EPSILON {
                    let exact = f32::from(bl) * spec.bl_scale;
                    let max_bl = spec.wl.saturating_sub(1).max(1);
                    if (exact - exact.round()).abs() > FRACTIONAL_BLACK_EPSILON {
                        e.push(TiffEntry::urats(
                            BLACK_LEVEL_TAG,
                            &[black_level_to_rational(exact, max_bl)],
                        ));
                    } else {
                        let q = round_non_negative_f64_to_u32(
                            f64::from(exact).clamp(0.0, f64::from(max_bl)),
                        );
                        e.push(TiffEntry::short(
                            BLACK_LEVEL_TAG,
                            u16::try_from(q).unwrap_or(u16::MAX),
                        ));
                    }
                } else {
                    let c = u32::from(bl).min(spec.wl.saturating_sub(1));
                    e.push(TiffEntry::short(
                        BLACK_LEVEL_TAG,
                        u16::try_from(c).unwrap_or(u16::MAX),
                    ));
                }
            }
            SensorBlackLevels::CfaQuad(q) => {
                let scaled = scale_cfa_black_levels_f32(q, spec.wl, spec.bl_scale);
                push_quad_black_level(e, scaled, spec.wl);
            }
            SensorBlackLevels::RggbChannels(rggb) => {
                let scaled =
                    order_rggb_black_levels_to_cfa_f32(rggb, meta.cfa, spec.wl, spec.bl_scale);
                push_quad_black_level(e, scaled, spec.wl);
            }
        }
        e.push(TiffEntry::long(WHITE_LEVEL_TAG, spec.wl));
    }
    if let Some(crop) = meta.default_crop {
        e.push(TiffEntry::longs(DEFAULT_CROP_ORIGIN_TAG, &[crop.x, crop.y]));
        e.push(TiffEntry::longs(
            DEFAULT_CROP_SIZE_TAG,
            &[crop.width, crop.height],
        ));
    }
    push_color_and_optical_tags(e, spec, meta, post, extra);
}

fn push_color_and_optical_tags(
    e: &mut Vec<TiffEntry>,
    spec: &HeaderSpec<'_>,
    meta: &SensorDngMetadata<'_>,
    post: PostRawExposureMetadata,
    extra: SensorDngOpticalCalibration<'_>,
) {
    if let Some(ref cm1) = meta.color_matrix_1 {
        e.push(TiffEntry::srats(0xC621, cm1));
    }
    if let Some(ref cm2) = meta.color_matrix_2 {
        e.push(TiffEntry::srats(0xC622, cm2));
    }
    if let Some(cc1) = meta
        .camera_calibration_1
        .filter(|m| m.iter().all(|v| v.is_finite()))
    {
        e.push(TiffEntry::srats(
            CAMERA_CALIBRATION_1_TAG,
            &cc1.map(Srational::from_f32),
        ));
    }
    if let Some(cc2) = meta
        .camera_calibration_2
        .filter(|m| m.iter().all(|v| v.is_finite()))
    {
        e.push(TiffEntry::srats(
            CAMERA_CALIBRATION_2_TAG,
            &cc2.map(Srational::from_f32),
        ));
    }
    if let Some(ab) = meta
        .analog_balance
        .filter(|v| v.iter().all(|&x| x.is_finite() && x > 0.0))
    {
        e.push(TiffEntry::urats(
            ANALOG_BALANCE_TAG,
            &ab.map(Urational::from_f32),
        ));
    }
    if let Some(ref asn) = meta.as_shot_neutral {
        e.push(TiffEntry::urats(0xC628, asn));
    }
    if let Some(ev) = post
        .baseline_exposure_ev
        .filter(|v| v.is_finite() && v.abs() > BASELINE_EXPOSURE_EPSILON_EV)
    {
        e.push(TiffEntry::srats(
            TAG_BASELINE_EXPOSURE,
            &[Srational::from_f32(ev)],
        ));
    }
    if let Some(il1) = meta.calibration_illuminant_1 {
        e.push(TiffEntry::short(0xC65A, il1));
    }
    if let Some(il2) = meta.calibration_illuminant_2 {
        e.push(TiffEntry::short(0xC65B, il2));
    }
    if let Some(ref fm1) = meta.forward_matrix_1 {
        e.push(TiffEntry::srats(0xC714, fm1));
    }
    if let Some(ref fm2) = meta.forward_matrix_2 {
        e.push(TiffEntry::srats(0xC715, fm2));
    }
    if let Some(op1) = extra.opcode_list_1.filter(|b| !b.is_empty()) {
        e.push(TiffEntry::raw(TAG_OPCODE_LIST_1, 7, op1));
    }
    if let Some(ref grid) = meta.lens_shading
        && let Some(op2) = build_gain_map_opcode_list2(grid, spec.size, meta.cfa)
    {
        e.push(TiffEntry::raw(TAG_OPCODE_LIST_2, 7, &op2));
    }
    if let Some(op3) = extra.opcode_list_3.filter(|b| !b.is_empty()) {
        e.push(TiffEntry::raw(TAG_OPCODE_LIST_3, 7, op3));
    }
    if let Some(np) = extra.noise_profile.filter(|v| {
        v.len() >= 2 && v.len().is_multiple_of(2) && v.iter().all(|x| x.is_finite() && *x >= 0.0)
    }) {
        e.push(TiffEntry::doubles(TAG_NOISE_PROFILE, np));
    }
    if let Some(tables) = spec.profile_and_cfa.profile_tables {
        push_profile_table_tags(e, tables);
    }
}

fn push_profile_table_tags(e: &mut Vec<TiffEntry>, tables: &DngProfileTables) {
    if let Some(hs_dims_src) = tables
        .hue_sat_map_1
        .as_ref()
        .or(tables.hue_sat_map_2.as_ref())
    {
        e.push(TiffEntry::longs(
            TAG_PROFILE_HUE_SAT_MAP_DIMS,
            &hs_dims_src.dims.as_tag_array(),
        ));
        e.push(TiffEntry::long(
            TAG_PROFILE_HUE_SAT_MAP_ENCODING,
            hs_dims_src.encoding.tag_value(),
        ));
    }
    if let Some(ref map1) = tables.hue_sat_map_1 {
        e.push(TiffEntry::floats(
            TAG_PROFILE_HUE_SAT_MAP_DATA_1,
            &map1.to_flat_floats(),
        ));
    }
    if let Some(ref map2) = tables.hue_sat_map_2 {
        e.push(TiffEntry::floats(
            TAG_PROFILE_HUE_SAT_MAP_DATA_2,
            &map2.to_flat_floats(),
        ));
    }
    if let Some(ref look) = tables.look_table {
        e.push(TiffEntry::longs(
            TAG_PROFILE_LOOK_TABLE_DIMS,
            &look.dims.as_tag_array(),
        ));
        e.push(TiffEntry::floats(
            TAG_PROFILE_LOOK_TABLE_DATA,
            &look.to_flat_floats(),
        ));
        e.push(TiffEntry::long(
            TAG_PROFILE_LOOK_TABLE_ENCODING,
            look.encoding.tag_value(),
        ));
    }
    if let Some(ref curve) = tables.tone_curve {
        e.push(TiffEntry::floats(
            TAG_PROFILE_TONE_CURVE,
            &curve.to_flat_floats(),
        ));
    }
}

fn non_empty<'a>(s: &'a str, fallback: &'a str) -> &'a str {
    let t = s.trim();
    if t.is_empty() { fallback } else { t }
}

fn ifd_len(entries: &[TiffEntry]) -> usize {
    2 + entries.len() * 12
        + 4
        + entries
            .iter()
            .filter(|e| e.bytes.len() > 4)
            .map(|e| e.bytes.len() + (e.bytes.len() & 1))
            .sum::<usize>()
}

fn append_ifd(out: &mut Vec<u8>, entries: &[TiffEntry]) -> Result<(), DngError> {
    let n = u16::try_from(entries.len())
        .map_err(|_| DngError::new(DngErrorKind::Encode, "IFD entry count overflows u16"))?;
    out.extend_from_slice(&n.to_le_bytes());
    let mut val_off = out.len() + entries.len() * 12 + 4;
    for e in entries {
        out.extend_from_slice(&e.tag.to_le_bytes());
        out.extend_from_slice(&e.ft.to_le_bytes());
        out.extend_from_slice(&e.count.to_le_bytes());
        if e.bytes.len() <= 4 {
            let mut inl = [0_u8; 4];
            inl[..e.bytes.len()].copy_from_slice(&e.bytes);
            out.extend_from_slice(&inl);
        } else {
            let off = u32::try_from(val_off)
                .map_err(|_| DngError::new(DngErrorKind::Encode, "IFD offset overflows u32"))?;
            out.extend_from_slice(&off.to_le_bytes());
            val_off += e.bytes.len() + (e.bytes.len() & 1);
        }
    }
    out.extend_from_slice(&0_u32.to_le_bytes());
    for e in entries.iter().filter(|e| e.bytes.len() > 4) {
        out.extend_from_slice(&e.bytes);
        if !e.bytes.len().is_multiple_of(2) {
            out.push(0);
        }
    }
    Ok(())
}

fn push_cfa_pattern_tags(
    e: &mut Vec<TiffEntry>,
    spec: &HeaderSpec<'_>,
    meta: &SensorDngMetadata<'_>,
) {
    let cfa_layout = spec
        .profile_and_cfa
        .cfa_layout
        .unwrap_or(RawCfaLayout::Bayer(meta.cfa));
    e.push(TiffEntry::shorts(
        CFA_REPEAT_PATTERN_DIM_TAG,
        &cfa_layout.repeat_dim(),
    ));
    match cfa_layout {
        RawCfaLayout::Bayer(bayer) => {
            e.push(TiffEntry::raw(CFA_PATTERN_TAG, 1, &bayer.dng_pattern()));
        }
        RawCfaLayout::XTrans(xtrans) => {
            e.push(TiffEntry::raw(CFA_PATTERN_TAG, 1, &xtrans.dng_pattern()));
        }
    }
}

pub(super) fn build_header(
    spec: &HeaderSpec<'_>,
    meta: &SensorDngMetadata<'_>,
    post: PostRawExposureMetadata,
    extra: SensorDngOpticalCalibration<'_>,
) -> Result<Vec<u8>, DngError> {
    let make = non_empty(meta.make, DEFAULT_DNG_MAKE);
    let model = non_empty(meta.model, DEFAULT_DNG_MODEL);
    let unique = non_empty(meta.unique_camera_model, model);
    let software = non_empty(meta.software, make);
    let dng_ver = if spec.dng_17 {
        DNG_VERSION_1_7
    } else {
        DNG_VERSION_1_4
    };
    let eff_time = meta
        .capture_time
        .map(|t| match meta.acquisition.utc_offset_minutes {
            Some(off) if t.utc_offset_minutes == 0 => DngTimestamp::new(t.unix_epoch_ms, off),
            _ => t,
        });
    let exif = collect_exif_entries(eff_time, &meta.acquisition, post, model);
    let gps = meta.gps.map(collect_gps_entries).unwrap_or_default();
    let mut e = vec![
        TiffEntry::long(0x00FE, 0),
        TiffEntry::long(0x0100, spec.size.width),
        TiffEntry::long(0x0101, spec.size.height),
        TiffEntry::short(0x0102, spec.bps),
        TiffEntry::short(0x0103, spec.comp),
        TiffEntry::short(0x0106, 32_803),
        TiffEntry::ascii(0x010F, make),
        TiffEntry::ascii(0x0110, model),
        TiffEntry::longs(0x0111, &vec![0_u32; spec.strip_lens.len()]),
        TiffEntry::short(0x0112, meta.orientation.tag_value()),
        TiffEntry::short(0x0115, 1),
        TiffEntry::long(0x0116, spec.rps),
        TiffEntry::longs(0x0117, spec.strip_lens),
        TiffEntry::short(0x011C, 1),
        TiffEntry::ascii(0x0131, software),
        TiffEntry::short(0x0153, spec.sample_format),
        TiffEntry::raw(DNG_VERSION_TAG, 1, &dng_ver),
        TiffEntry::raw(DNG_BACKWARD_VERSION_TAG, 1, &dng_ver),
        TiffEntry::ascii(UNIQUE_CAMERA_MODEL_TAG, unique),
    ];
    push_cfa_pattern_tags(&mut e, spec, meta);
    if let Some(t) = eff_time {
        e.push(TiffEntry::ascii(0x0132, &t.exif_datetime()));
    }
    if spec.pred != 1 {
        e.push(TiffEntry::short(0x013D, spec.pred));
    }
    if let Some(xmp) = meta.xmp_packet.filter(|b| !b.is_empty()) {
        e.push(TiffEntry::raw(TAG_XMP, 1, xmp));
    }
    if !exif.is_empty() {
        e.push(TiffEntry::long(0x8769, 0));
    }
    if !gps.is_empty() {
        e.push(TiffEntry::long(TAG_GPS_IFD_POINTER, 0));
    }
    if spec.bps == 8 && u32::from(spec.sample_format) == TIFF_SAMPLE_FORMAT_UINT {
        let tbl: [u16; 256] = std::array::from_fn(|i| u16::try_from(i).unwrap_or(255));
        e.push(TiffEntry::shorts(LINEARIZATION_TABLE_TAG, &tbl));
    }
    push_calib_tags(&mut e, spec, meta, post, extra);
    e.sort_by_key(|x| x.tag);

    let exif_off = 8 + ifd_len(&e);
    let gps_off = exif_off + if exif.is_empty() { 0 } else { ifd_len(&exif) };
    let total_hdr = gps_off + if gps.is_empty() { 0 } else { ifd_len(&gps) };
    let first_strip = total_hdr + (total_hdr & 1);
    let mut cursor = u32::try_from(first_strip)
        .map_err(|_| DngError::new(DngErrorKind::Encode, "DNG header overflows u32"))?;
    let mut strip_offs = Vec::with_capacity(spec.strip_lens.len());
    for &len in spec.strip_lens {
        strip_offs.push(cursor);
        cursor = len
            .checked_add(len & 1)
            .and_then(|p| cursor.checked_add(p))
            .ok_or_else(|| DngError::new(DngErrorKind::Encode, "DNG exceeds 4 GiB TIFF limit"))?;
    }
    if let Some(so) = e.iter_mut().find(|x| x.tag == 0x0111) {
        *so = TiffEntry::longs(0x0111, &strip_offs);
    }
    if let Some(ep) = e.iter_mut().find(|x| x.tag == 0x8769) {
        let eo = u32::try_from(exif_off)
            .map_err(|_| DngError::new(DngErrorKind::Encode, "Exif SubIFD offset overflows u32"))?;
        *ep = TiffEntry::long(0x8769, eo);
    }
    if let Some(gp) = e.iter_mut().find(|x| x.tag == TAG_GPS_IFD_POINTER) {
        let go = u32::try_from(gps_off)
            .map_err(|_| DngError::new(DngErrorKind::Encode, "GPS SubIFD offset overflows u32"))?;
        *gp = TiffEntry::long(TAG_GPS_IFD_POINTER, go);
    }
    let mut out = Vec::with_capacity(first_strip);
    out.extend_from_slice(&TIFF_LE_MAGIC);
    out.extend_from_slice(&8_u32.to_le_bytes());
    append_ifd(&mut out, &e)?;
    if !exif.is_empty() {
        append_ifd(&mut out, &exif)?;
    }
    if !gps.is_empty() {
        append_ifd(&mut out, &gps)?;
    }
    out.resize(first_strip, 0);
    Ok(out)
}
