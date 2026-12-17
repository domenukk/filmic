//! Synthetic TIFF/DNG container builders for Track `S79.2` behavioral verification.

use dng_io::{
    BayerCfa, CfaColor, DngCompressionMode, DngFixVignetteRadialOpcode, DngHueSatEntry,
    DngHueSatMap, DngHueSatMapDims, DngProfileAndCfaSpec, DngProfileTableEncoding,
    DngProfileTables, DngSize, DngTrimBoundsOpcode, DngWarpRectilinear2Opcode,
    DngWarpRectilinearOpcode, PostRawExposureMetadata, RawCfaLayout, SensorBlackLevels,
    SensorDngMetadata, SensorDngOpticalCalibration, Srational, TAG_OPCODE_LIST_1,
    TAG_OPCODE_LIST_3, Urational, XTransCfaPattern, encode_dng_opcode_list_stream,
    write_mosaic_dng_with_profile_and_cfa,
};
use filmic_engine::constants::{RGB_CHANNELS, TIFF_LE_HEADER};
use raw_develop::HlreconMosaicCfa;

use super::{
    RAW_BLACK_F32, RAW_BLACK_U16, RAW_SPAN_F32, RAW_WHITE_U32, TestRng, WIDE_CIRCLE_RADIUS,
    WIDE_CLIP_BOOST, WIDE_H, WIDE_W, WIDE_WB, f32_to_u16_clamped, hsm_total_entries,
    mosaic_color_idx_at, sunset_gradient_rgb, usize_to_f32,
};

const ILLUM_D65: u16 = 21;
const ASN_DENOM: u32 = 10_000;
const DAYLIGHT_ASN: [Urational; RGB_CHANNELS] = [
    Urational(5_405, ASN_DENOM),
    Urational(10_000, ASN_DENOM),
    Urational(6_897, ASN_DENOM),
];
const IDENTITY_CM_SRAT: [Srational; 9] = [
    Srational(6_700, 10_000),
    Srational(-1_200, 10_000),
    Srational(-600, 10_000),
    Srational(-4_300, 10_000),
    Srational(12_200, 10_000),
    Srational(2_200, 10_000),
    Srational(-700, 10_000),
    Srational(1_600, 10_000),
    Srational(6_400, 10_000),
];

/// Minimal single-IFD little-endian TIFF/DNG tag for custom test DNGs.
pub struct MiniTiffTag {
    pub tag: u16,
    pub ft: u16,
    pub count: u32,
    pub data: Vec<u8>,
}

impl MiniTiffTag {
    #[must_use]
    pub fn short(tag: u16, v: u16) -> Self {
        Self {
            tag,
            ft: 3,
            count: 1,
            data: v.to_le_bytes().to_vec(),
        }
    }

    #[must_use]
    pub fn shorts(tag: u16, vs: &[u16]) -> Self {
        Self {
            tag,
            ft: 3,
            count: u32::try_from(vs.len()).expect("short count"),
            data: vs.iter().flat_map(|v| v.to_le_bytes()).collect(),
        }
    }

    #[must_use]
    pub fn long(tag: u16, v: u32) -> Self {
        Self {
            tag,
            ft: 4,
            count: 1,
            data: v.to_le_bytes().to_vec(),
        }
    }

    #[must_use]
    pub fn longs(tag: u16, vs: &[u32]) -> Self {
        Self {
            tag,
            ft: 4,
            count: u32::try_from(vs.len()).expect("long count"),
            data: vs.iter().flat_map(|v| v.to_le_bytes()).collect(),
        }
    }

    #[must_use]
    pub fn bytes(tag: u16, ft: u16, bytes: &[u8]) -> Self {
        Self {
            tag,
            ft,
            count: u32::try_from(bytes.len()).expect("byte count"),
            data: bytes.to_vec(),
        }
    }

    #[must_use]
    pub fn ascii(tag: u16, text: &str) -> Self {
        let mut data = text.as_bytes().to_vec();
        data.push(0);
        Self::bytes(tag, 2, &data)
    }

    #[must_use]
    pub fn urats(tag: u16, vs: &[(u32, u32)]) -> Self {
        let mut data = Vec::with_capacity(vs.len() * 8);
        for &(n, d) in vs {
            data.extend_from_slice(&n.to_le_bytes());
            data.extend_from_slice(&d.to_le_bytes());
        }
        Self {
            tag,
            ft: 5,
            count: u32::try_from(vs.len()).expect("urat count"),
            data,
        }
    }

    #[must_use]
    pub fn srats(tag: u16, vs: &[(i32, i32)]) -> Self {
        let mut data = Vec::with_capacity(vs.len() * 8);
        for &(n, d) in vs {
            data.extend_from_slice(&n.to_le_bytes());
            data.extend_from_slice(&d.to_le_bytes());
        }
        Self {
            tag,
            ft: 10,
            count: u32::try_from(vs.len()).expect("srat count"),
            data,
        }
    }
}

#[must_use]
pub fn build_single_ifd_dng(mut tags: Vec<MiniTiffTag>, pixel_bytes: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(pixel_bytes.len() + 2048);
    buf.extend_from_slice(TIFF_LE_HEADER);
    buf.extend_from_slice(&8_u32.to_le_bytes());
    tags.push(MiniTiffTag::long(0x0111, 0));
    tags.push(MiniTiffTag::long(
        0x0117,
        u32::try_from(pixel_bytes.len()).expect("strip len"),
    ));
    tags.sort_by_key(|t| t.tag);
    let ifd_off = buf.len();
    buf.extend_from_slice(&u16::try_from(tags.len()).expect("tag count").to_le_bytes());
    let mut ool_off = ifd_off + 2 + tags.len() * 12 + 4;
    let mut ool_data = Vec::new();
    let mut strip_entry_val_pos = None;
    for t in &tags {
        let entry_pos = buf.len();
        buf.extend_from_slice(&t.tag.to_le_bytes());
        buf.extend_from_slice(&t.ft.to_le_bytes());
        buf.extend_from_slice(&t.count.to_le_bytes());
        if t.tag == 0x0111 {
            strip_entry_val_pos = Some(entry_pos + 8);
        }
        if t.data.len() <= 4 {
            let mut inline = [0_u8; 4];
            inline[..t.data.len()].copy_from_slice(&t.data);
            buf.extend_from_slice(&inline);
        } else {
            buf.extend_from_slice(&u32::try_from(ool_off).expect("ool").to_le_bytes());
            ool_data.extend_from_slice(&t.data);
            ool_off += t.data.len();
            if !ool_off.is_multiple_of(2) {
                ool_data.push(0);
                ool_off += 1;
            }
        }
    }
    buf.extend_from_slice(&0_u32.to_le_bytes());
    buf.extend_from_slice(&ool_data);
    let pixel_off = buf.len();
    buf.extend_from_slice(pixel_bytes);
    if let Some(pos) = strip_entry_val_pos {
        buf[pos..pos + 4].copy_from_slice(&u32::try_from(pixel_off).expect("px off").to_le_bytes());
    }
    buf
}

fn common_dng_calibration_tags(make: &str, model: &str, iso: u16) -> Vec<MiniTiffTag> {
    let cm = IDENTITY_CM_SRAT.map(|s| (s.0, s.1));
    vec![
        MiniTiffTag::bytes(0xC612, 1, &[1, 6, 0, 0]),
        MiniTiffTag::bytes(0xC613, 1, &[1, 4, 0, 0]),
        MiniTiffTag::ascii(0x010F, make),
        MiniTiffTag::ascii(0x0110, model),
        MiniTiffTag::ascii(0xC614, model),
        MiniTiffTag::short(0x0112, 1),
        MiniTiffTag::short(0x0103, 1),
        MiniTiffTag::short(0x0115, 1),
        MiniTiffTag::short(0x8827, iso),
        MiniTiffTag::short(0xC65A, ILLUM_D65),
        MiniTiffTag::srats(0xC621, &cm),
        MiniTiffTag::urats(
            0xC628,
            &[(5_405, 10_000), (10_000, 10_000), (6_897, 10_000)],
        ),
    ]
}

fn push_cfa_tags(tags: &mut Vec<MiniTiffTag>, is_xtrans: bool) {
    if is_xtrans {
        let pat: Vec<u8> = (0..6)
            .flat_map(|r| {
                (0..6).map(
                    move |c| match XTransCfaPattern::FUJIFILM_DEFAULT.color_at(r, c) {
                        CfaColor::Red => 0_u8,
                        CfaColor::Green => 1_u8,
                        CfaColor::Blue => 2_u8,
                    },
                )
            })
            .collect();
        tags.push(MiniTiffTag::shorts(0x828D, &[6, 6]));
        tags.push(MiniTiffTag::bytes(0x828E, 1, &pat));
    } else {
        tags.push(MiniTiffTag::shorts(0x828D, &[2, 2]));
        tags.push(MiniTiffTag::bytes(0x828E, 1, &[0, 1, 1, 2]));
    }
}

/// Builds a 32-bit IEEE float Bayer DNG (`SampleFormat = 3`) with an isolated hot pixel and a
/// wide clipped sunset highlight to verify Deliverable 1(d).
#[must_use]
pub fn build_float32_bayer_dng_with_hotpx_and_wide_clip(
    hot_pos: (usize, usize),
    clip_center: (usize, usize),
) -> Vec<u8> {
    let (w, h) = (WIDE_W, WIDE_H);
    let mcfa = HlreconMosaicCfa::Bayer(BayerCfa::Rggb);
    let mut floats = vec![0.0_f32; w * h];
    for y in 0..h {
        let dy = y.abs_diff(clip_center.1);
        for x in 0..w {
            let dx = x.abs_diff(clip_center.0);
            let ch = mosaic_color_idx_at(mcfa, x, y);
            let val = if x < 32 && y < 32 {
                0.08
            } else {
                let boost = if dx * dx + dy * dy <= WIDE_CIRCLE_RADIUS * WIDE_CIRCLE_RADIUS {
                    WIDE_CLIP_BOOST
                } else {
                    1.0
                };
                let base = sunset_gradient_rgb(x, w);
                (base[ch] * boost / WIDE_WB[ch]).clamp(0.0, 1.0)
            };
            floats[y * w + x] = val;
        }
    }
    floats[hot_pos.1 * w + hot_pos.0] = 0.85;
    let pixel_bytes: Vec<u8> = floats.iter().flat_map(|v| v.to_le_bytes()).collect();
    let mut tags = common_dng_calibration_tags("FilmicFloatLab", "FloatCam1", 400);
    tags.extend([
        MiniTiffTag::long(0x0100, u32::try_from(w).expect("w")),
        MiniTiffTag::long(0x0101, u32::try_from(h).expect("h")),
        MiniTiffTag::short(0x0102, 32),
        MiniTiffTag::short(0x0106, 32_803),
        MiniTiffTag::short(0x0153, 3),
        MiniTiffTag::long(0x0116, u32::try_from(h).expect("h")),
        MiniTiffTag::urats(0xC61A, &[(0, 1)]),
        MiniTiffTag::long(0xC61D, 1),
    ]);
    push_cfa_tags(&mut tags, false);
    build_single_ifd_dng(tags, &pixel_bytes)
}

/// Builds an Adobe Bayer or X-Trans DNG WITHOUT `0xC761` (`NoiseProfile`) and WITH a top
/// `MaskedAreas` optical-black strip (`ob_rows`) + active ramp with synthetic Poisson-Gaussian noise.
#[must_use]
pub fn build_noisy_dng_with_masked_areas(
    make: &str,
    model: &str,
    iso: u16,
    is_xtrans: bool,
    (shot_a, read_b): (f32, f32),
    seed: u64,
) -> Vec<u8> {
    let ob_rows: usize = 24;
    let active_w: usize = 192;
    let active_h: usize = 144;
    let total_h = ob_rows + active_h;
    let mut rng = TestRng::new(seed);
    let read_sd = read_b.sqrt();
    let mut samples = vec![0_u16; active_w * total_h];
    for y in 0..total_h {
        for x in 0..active_w {
            let signal = if y < ob_rows {
                0.0
            } else {
                0.08 + 0.55 * (usize_to_f32(x) / usize_to_f32(active_w))
            };
            let sigma = (shot_a * signal + read_b).max(0.0).sqrt();
            let noisy = if y < ob_rows {
                rng.next_normal() * read_sd
            } else {
                signal + rng.next_normal() * sigma
            };
            samples[y * active_w + x] = f32_to_u16_clamped(RAW_BLACK_F32 + noisy * RAW_SPAN_F32);
        }
    }
    let pixel_bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut tags = common_dng_calibration_tags(make, model, iso);
    tags.extend([
        MiniTiffTag::long(0x0100, u32::try_from(active_w).expect("w")),
        MiniTiffTag::long(0x0101, u32::try_from(total_h).expect("h")),
        MiniTiffTag::short(0x0102, 16),
        MiniTiffTag::short(0x0106, 32_803),
        MiniTiffTag::long(0x0116, u32::try_from(total_h).expect("h")),
        MiniTiffTag::urats(0xC61A, &[(u32::from(RAW_BLACK_U16), 1)]),
        MiniTiffTag::long(0xC61D, RAW_WHITE_U32),
        MiniTiffTag::longs(
            0xC68D,
            &[
                u32::try_from(ob_rows).expect("ob"),
                0,
                u32::try_from(total_h).expect("th"),
                u32::try_from(active_w).expect("w"),
            ],
        ),
        MiniTiffTag::longs(
            0xC68E,
            &[
                0,
                0,
                u32::try_from(ob_rows).expect("ob"),
                u32::try_from(active_w).expect("w"),
            ],
        ),
    ]);
    push_cfa_tags(&mut tags, is_xtrans);
    build_single_ifd_dng(tags, &pixel_bytes)
}

/// Builds a Bayer or X-Trans DNG of dimensions `(w, h)` carrying `TrimBounds` in `OpcodeList3`.
#[must_use]
pub fn build_dng_with_stage3_trim_sized(
    (w, h): (usize, usize),
    trim: DngTrimBoundsOpcode,
    is_xtrans: bool,
) -> Vec<u8> {
    let mut samples = vec![0_u16; w * h];
    for y in 0..h {
        let v = usize_to_f32(y) / usize_to_f32(h.max(1));
        for x in 0..w {
            let u = usize_to_f32(x) / usize_to_f32(w.max(1));
            let val = 0.15 + 0.35 * u + 0.25 * v;
            samples[y * w + x] = f32_to_u16_clamped(RAW_BLACK_F32 + val * RAW_SPAN_F32);
        }
    }
    let pixel_bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let op3_stream = encode_dng_opcode_list_stream(&[trim.encode_opcode_bytes(0)]);
    let mut tags = common_dng_calibration_tags("FilmicOptics", "TrimStage3Cam", 200);
    tags.extend([
        MiniTiffTag::long(0x0100, u32::try_from(w).expect("w")),
        MiniTiffTag::long(0x0101, u32::try_from(h).expect("h")),
        MiniTiffTag::short(0x0102, 16),
        MiniTiffTag::short(0x0106, 32_803),
        MiniTiffTag::long(0x0116, u32::try_from(h).expect("h")),
        MiniTiffTag::urats(0xC61A, &[(u32::from(RAW_BLACK_U16), 1)]),
        MiniTiffTag::long(0xC61D, RAW_WHITE_U32),
        MiniTiffTag::bytes(TAG_OPCODE_LIST_3, 7, &op3_stream),
    ]);
    push_cfa_tags(&mut tags, is_xtrans);
    build_single_ifd_dng(tags, &pixel_bytes)
}

/// Builds a Bayer or X-Trans DNG carrying `TrimBounds` in `OpcodeList3` (post-demosaic Stage-3).
#[must_use]
pub fn build_dng_with_stage3_trim(trim: DngTrimBoundsOpcode, is_xtrans: bool) -> Vec<u8> {
    build_dng_with_stage3_trim_sized((48, 36), trim, is_xtrans)
}

/// Builds a synthetic Bayer or X-Trans DNG carrying `TrimBounds` (`OpcodeList1`) and optional
/// `WarpRectilinear2` (`OpcodeList3`) to test end-to-end parsing and execution.
#[must_use]
pub fn build_dng_with_trim_and_warp2(
    trim: DngTrimBoundsOpcode,
    warp2: Option<&DngWarpRectilinear2Opcode>,
    is_xtrans: bool,
) -> Vec<u8> {
    let (w, h) = (48_usize, 36_usize);
    let mut samples = vec![0_u16; w * h];
    for y in 0..h {
        for x in 0..w {
            let val = 0.2 + 0.5 * (usize_to_f32(x) / usize_to_f32(w));
            samples[y * w + x] = f32_to_u16_clamped(RAW_BLACK_F32 + val * RAW_SPAN_F32);
        }
    }
    let pixel_bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let op1_stream = encode_dng_opcode_list_stream(&[trim.encode_opcode_bytes(0)]);
    let mut tags = common_dng_calibration_tags("FilmicOptics", "TrimWarpCam", 200);
    tags.extend([
        MiniTiffTag::long(0x0100, u32::try_from(w).expect("w")),
        MiniTiffTag::long(0x0101, u32::try_from(h).expect("h")),
        MiniTiffTag::short(0x0102, 16),
        MiniTiffTag::short(0x0106, 32_803),
        MiniTiffTag::long(0x0116, u32::try_from(h).expect("h")),
        MiniTiffTag::urats(0xC61A, &[(u32::from(RAW_BLACK_U16), 1)]),
        MiniTiffTag::long(0xC61D, RAW_WHITE_U32),
        MiniTiffTag::bytes(TAG_OPCODE_LIST_1, 7, &op1_stream),
    ]);
    if let Some(w2) = warp2 {
        let op3_stream = encode_dng_opcode_list_stream(&[w2.encode_opcode_bytes(0)]);
        tags.push(MiniTiffTag::bytes(TAG_OPCODE_LIST_3, 7, &op3_stream));
    }
    push_cfa_tags(&mut tags, is_xtrans);
    build_single_ifd_dng(tags, &pixel_bytes)
}

/// Builds a synthetic `6×6` Fujifilm X-Trans DNG with either a narrow (`< 42×42`) or wide
/// (`96×96`) clipped highlight region.
#[must_use]
pub fn build_xtrans_clipped_dng(width: usize, height: usize, radius: usize) -> Vec<u8> {
    let xtrans = XTransCfaPattern::FUJIFILM_DEFAULT;
    let mcfa = HlreconMosaicCfa::XTrans(xtrans);
    let mut raw_le = Vec::with_capacity(width * height * 2);
    let (cx, cy) = (width / 2, height / 2);
    for y in 0..height {
        let dy = y.abs_diff(cy);
        for x in 0..width {
            let dx = x.abs_diff(cx);
            let boost = if dx * dx + dy * dy <= radius * radius {
                WIDE_CLIP_BOOST
            } else {
                1.0
            };
            let base = sunset_gradient_rgb(x, width);
            let ch = mosaic_color_idx_at(mcfa, x, y);
            let sensor = (base[ch] * boost / WIDE_WB[ch]).clamp(0.0, 1.0);
            raw_le.extend_from_slice(
                &f32_to_u16_clamped(RAW_BLACK_F32 + sensor * RAW_SPAN_F32).to_le_bytes(),
            );
        }
    }
    let meta = SensorDngMetadata {
        make: "Fujifilm",
        model: "X-Synthetic",
        unique_camera_model: "Fujifilm X-Synthetic",
        cfa: BayerCfa::Rggb,
        black_levels: SensorBlackLevels::Scalar(RAW_BLACK_U16),
        camera_white_level: Some(RAW_WHITE_U32),
        color_matrix_1: Some(IDENTITY_CM_SRAT),
        calibration_illuminant_1: Some(ILLUM_D65),
        as_shot_neutral: Some(DAYLIGHT_ASN),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };
    let mut out = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut out,
        &raw_le,
        DngSize {
            width: u32::try_from(width).expect("w"),
            height: u32::try_from(height).expect("h"),
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::XTrans(xtrans)),
            profile_tables: None,
        },
    )
    .expect("write X-Trans DNG");
    out
}

/// Builds a Bayer DNG carrying strong synthetic radial lateral chromatic aberration (`R` shifted
/// outward `+1.4 px`, `B` shifted inward `-1.1 px`) to verify zoomed `1:1` Bayer loupe CA reuse.
#[must_use]
pub fn build_bayer_ca_dng(width: usize, height: usize) -> Vec<u8> {
    let (cx, cy) = (usize_to_f32(width) * 0.5, usize_to_f32(height) * 0.5);
    let max_r2 = cx * cx + cy * cy;
    let cfa = BayerCfa::Rggb;
    let mut raw_le = Vec::with_capacity(width * height * 2);
    for y in 0..height {
        for x in 0..width {
            let color = cfa.cell()[((y & 1) << 1) | (x & 1)];
            let (dx, dy) = (usize_to_f32(x) - cx, usize_to_f32(y) - cy);
            let r2 = (dx * dx + dy * dy) / max_r2;
            let scale = match color {
                CfaColor::Red => 1.0 - 0.014 * r2,
                CfaColor::Green => 1.0,
                CfaColor::Blue => 1.0 + 0.011 * r2,
            };
            let sdx = dx * scale;
            let sdy = dy * scale;
            let lum = 0.42
                + 0.24 * ((sdx * sdx + sdy * sdy).sqrt() * 0.35).sin()
                + 0.10 * (sdy.atan2(sdx) * 8.0).cos();
            let ch = match color {
                CfaColor::Red => 0,
                CfaColor::Green => 1,
                CfaColor::Blue => 2,
            };
            let sensor = (lum / WIDE_WB[ch]).clamp(0.0, 1.0);
            raw_le.extend_from_slice(
                &f32_to_u16_clamped(RAW_BLACK_F32 + sensor * RAW_SPAN_F32).to_le_bytes(),
            );
        }
    }
    let meta = SensorDngMetadata {
        make: "FilmicCA",
        model: "CALensCam",
        unique_camera_model: "FilmicCA CALensCam",
        cfa,
        black_levels: SensorBlackLevels::Scalar(RAW_BLACK_U16),
        camera_white_level: Some(RAW_WHITE_U32),
        color_matrix_1: Some(IDENTITY_CM_SRAT),
        calibration_illuminant_1: Some(ILLUM_D65),
        as_shot_neutral: Some(DAYLIGHT_ASN),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };
    let mut out = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut out,
        &raw_le,
        DngSize {
            width: u32::try_from(width).expect("w"),
            height: u32::try_from(height).expect("h"),
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::Bayer(cfa)),
            profile_tables: None,
        },
    )
    .expect("write CA Bayer DNG");
    out
}

/// Builds a Bayer DNG with Stage-3 `WarpRectilinear` + `FixVignetteRadial` and optional
/// `ProfileHueSatMap` + `ProfileLookTable` to verify GPU Stage-3 routing in `profile_eval.rs`.
#[must_use]
pub fn build_profiled_stage3_bayer_dng_with_options(
    width: usize,
    height: usize,
    include_profiles: bool,
) -> Vec<u8> {
    build_profiled_stage3_bayer_dng_with_trim((width, height), include_profiles, None)
}

/// Builds a Bayer DNG with Stage-3 `WarpRectilinear` + `FixVignetteRadial`, optional `TrimBounds`,
/// and optional `ProfileHueSatMap` + `ProfileLookTable`.
#[must_use]
pub fn build_profiled_stage3_bayer_dng_with_trim(
    (width, height): (usize, usize),
    include_profiles: bool,
    trim3: Option<DngTrimBoundsOpcode>,
) -> Vec<u8> {
    let cfa = BayerCfa::Rggb;
    let mut raw_le = Vec::with_capacity(width * height * 2);
    for y in 0..height {
        for x in 0..width {
            let u = usize_to_f32(x) / usize_to_f32(width);
            let v = usize_to_f32(y) / usize_to_f32(height);
            let rgb = [0.22 + 0.5 * u, 0.25 + 0.45 * v, 0.20 + 0.45 * (1.0 - u)];
            let ch = match cfa.cell()[((y & 1) << 1) | (x & 1)] {
                CfaColor::Red => 0,
                CfaColor::Green => 1,
                CfaColor::Blue => 2,
            };
            let sensor = (rgb[ch] / WIDE_WB[ch]).clamp(0.0, 1.0);
            raw_le.extend_from_slice(
                &f32_to_u16_clamped(RAW_BLACK_F32 + sensor * RAW_SPAN_F32).to_le_bytes(),
            );
        }
    }
    let hsm_dims = DngHueSatMapDims {
        hue_divisions: 6,
        sat_divisions: 3,
        val_divisions: 2,
    };
    let hsm_count = hsm_total_entries(hsm_dims);
    let hsm = DngHueSatMap {
        dims: hsm_dims,
        entries: (0..hsm_count)
            .map(|i| DngHueSatEntry {
                hue_shift_deg: if i % 2 == 0 { 14.0 } else { -11.0 },
                sat_scale: 1.25,
                val_scale: 1.08,
            })
            .collect(),
        encoding: DngProfileTableEncoding::Linear,
    };
    let look = DngHueSatMap {
        dims: hsm_dims,
        entries: (0..hsm_count)
            .map(|_| DngHueSatEntry {
                hue_shift_deg: -6.0,
                sat_scale: 1.15,
                val_scale: 1.05,
            })
            .collect(),
        encoding: DngProfileTableEncoding::Srgb,
    };
    let tables = DngProfileTables {
        hue_sat_map_1: Some(hsm),
        hue_sat_map_2: None,
        look_table: Some(look),
        tone_curve: None,
        warnings: Vec::new(),
    };
    let vig = DngFixVignetteRadialOpcode {
        coeffs: [0.45, -0.10, 0.05, 0.0, 0.0],
        optical_center: (0.5, 0.5),
    };
    let rect = DngWarpRectilinearOpcode {
        plane_coeffs: vec![[1.0, -0.06, 0.015, 0.0, 0.002, -0.002]],
        optical_center: (0.5, 0.5),
    };
    let mut op3_entries = vec![vig.encode_opcode_bytes(0), rect.encode_opcode_bytes(0)];
    if let Some(trim) = trim3 {
        op3_entries.push(trim.encode_opcode_bytes(0));
    }
    let op3_stream = encode_dng_opcode_list_stream(&op3_entries);
    let meta = SensorDngMetadata {
        make: "FilmicProf",
        model: "ProfiledCam",
        unique_camera_model: "FilmicProf ProfiledCam",
        cfa,
        black_levels: SensorBlackLevels::Scalar(RAW_BLACK_U16),
        camera_white_level: Some(RAW_WHITE_U32),
        color_matrix_1: Some(IDENTITY_CM_SRAT),
        calibration_illuminant_1: Some(ILLUM_D65),
        as_shot_neutral: Some(DAYLIGHT_ASN),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };
    let mut out = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut out,
        &raw_le,
        DngSize {
            width: u32::try_from(width).expect("w"),
            height: u32::try_from(height).expect("h"),
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration {
            opcode_list_3: Some(&op3_stream),
            ..SensorDngOpticalCalibration::default()
        },
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::Bayer(cfa)),
            profile_tables: include_profiles.then_some(&tables),
        },
    )
    .expect("write profiled DNG");
    out
}
