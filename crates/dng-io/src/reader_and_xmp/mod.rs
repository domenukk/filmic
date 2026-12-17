//! DNG 1.4–1.7 primary-raw IFD metadata/calibration/opcode/`NoiseProfile`/`LinearizationTable`
//! extractor, `Orientation` inspector, full mosaic & `LinearRaw` decoders, and in-place XMP updater.

mod blocks;
mod decode;
mod xmp;
mod xtrans;

pub use decode::{DecodedDngLinearRaw, DecodedDngMosaic, decode_dng_linear_raw, decode_dng_mosaic};
pub use xmp::{
    describe_unsupported_raw_container, embed_or_update_dng_xmp, embed_or_update_dng_xmp_in_place,
    extract_dng_noise_and_iso, extract_dng_tiff_orientation, extract_dng_xmp_slice,
    extract_explicit_dng_noise_profile_model, extract_optional_dng_noise_model,
    is_canon_cr3_container, is_true_adobe_dng, parse_raw_tiff_ifd0_orientation,
    resolve_dng_noise_model,
};
pub use xtrans::{DecodedDngXTransMosaic, decode_dng_xtrans_mosaic};

use crate::{
    calibration::DngCalibrationInput,
    opcodes::{DngProfileGainTableMap, TAG_PROFILE_GAIN_TABLE_MAP, f64_to_f32},
    opcodes_lens::{DngOpcodeLists, parse_dng_opcode_slice},
    profile_tables::{DngProfileTables, parse_profile_tables_from_ifd_entries},
    strip_and_sensor::SampleByteOrder,
    types::{
        BayerCfa, CfaColor, DngError, DngErrorKind, DngRect, RawCfaLayout, XTRANS_CFA_LEN,
        round_non_negative_f64_to_u32,
    },
};

/// Maximum accepted `TAG_XMP` (`0x02BC`) payload size (`4 MiB`).
pub const MAX_TIFF_XMP_TAG_BYTES: usize = 4 * 1024 * 1024;

const MAX_IFDS_VISITED: usize = 32;
const MAX_IFD_ENTRIES: usize = 512;
const MAX_LINEARIZATION_LEN: usize = 65_536;
const MAX_DELTA_LINE_LEN: usize = 65_536;
const MAX_REPEAT_DIM: usize = 16;
const MAX_MASKED_AREAS: usize = 32;
const MAX_GAIN_TABLE_BYTES: usize = 16 * 1024 * 1024;
const MAX_MAKE_MODEL_ASCII_BYTES: usize = 256;
const EXIF_CFA_HEADER_BYTES: usize = 4;
const EXIF_CFA_PATTERN_MIN_BYTES: usize = EXIF_CFA_HEADER_BYTES + 4;
const EXIF_CFA_PATTERN_XTRANS_BYTES: usize = EXIF_CFA_HEADER_BYTES + XTRANS_CFA_LEN;
const EXIF_CFA_REPEAT_2X2_BE: [u8; 4] = [0, 2, 0, 2];
const EXIF_CFA_REPEAT_2X2_LE: [u8; 4] = [2, 0, 2, 0];
const EXIF_CFA_REPEAT_6X6_BE: [u8; 4] = [0, 6, 0, 6];
const EXIF_CFA_REPEAT_6X6_LE: [u8; 4] = [6, 0, 6, 0];

#[derive(Clone, Copy)]
pub(crate) struct RawIfdEntry {
    pub(crate) tag: u16,
    pub(crate) ft: u16,
    pub(crate) count: u32,
    pub(crate) pos: usize,
    pub(super) raw: [u8; 12],
}

pub(super) struct ScannedIfd {
    pub(super) offset: usize,
    pub(super) subfile_type: u32,
    pub(super) photometric: Option<u32>,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) entries: Vec<RawIfdEntry>,
}

pub(super) const fn elem_bytes(ft: u16) -> Option<usize> {
    match ft {
        1 | 2 | 6 | 7 => Some(1),
        3 | 8 => Some(2),
        4 | 9 | 11 | 13 => Some(4),
        5 | 10 | 12 => Some(8),
        _ => None,
    }
}

pub(super) fn tiff_order(bytes: &[u8]) -> Option<SampleByteOrder> {
    match bytes.get(..4)? {
        b"II*\0" => Some(SampleByteOrder::Little),
        b"MM\0*" => Some(SampleByteOrder::Big),
        _ => None,
    }
}

pub(super) fn parse_ifd_at(
    bytes: &[u8],
    order: SampleByteOrder,
    ifd_off: usize,
) -> Result<(usize, u32, Vec<RawIfdEntry>), DngError> {
    let dec = |m: &str| DngError::new(DngErrorKind::Decode, m.to_owned());
    let cnt = usize::from(
        order
            .read_u16(bytes, ifd_off)
            .ok_or_else(|| dec("IFD count OOB"))?,
    )
    .min(MAX_IFD_ENTRIES);
    let start = ifd_off.checked_add(2).ok_or_else(|| dec("IFD overflow"))?;
    let next_pos = cnt
        .checked_mul(12)
        .and_then(|b| start.checked_add(b))
        .ok_or_else(|| dec("IFD table overflow"))?;
    let end = next_pos
        .checked_add(4)
        .filter(|&e| e <= bytes.len())
        .ok_or_else(|| dec("IFD table exceeds buffer"))?;
    let next_ifd = order
        .read_u32(bytes, next_pos)
        .ok_or_else(|| dec("missing next IFD"))?;
    let mut entries = Vec::with_capacity(cnt + 1);
    for i in 0..cnt {
        let pos = start + i * 12;
        let mut raw = [0_u8; 12];
        raw.copy_from_slice(&bytes[pos..pos + 12]);
        entries.push(RawIfdEntry {
            tag: order.read_u16(&raw, 0).unwrap_or(0),
            ft: order.read_u16(&raw, 2).unwrap_or(0),
            count: order.read_u32(&raw, 4).unwrap_or(0),
            pos,
            raw,
        });
    }
    Ok((end, next_ifd, entries))
}

fn read_f32_scalar(
    bytes: &[u8],
    order: SampleByteOrder,
    ft: u16,
    val_off: usize,
    idx: usize,
) -> Option<f32> {
    let off = val_off.checked_add(idx.checked_mul(elem_bytes(ft)?)?)?;
    let val = match ft {
        1 | 7 => f32::from(*bytes.get(off)?),
        6 => f32::from(bytes.get(off)?.cast_signed()),
        3 => f32::from(order.read_u16(bytes, off)?),
        8 => f32::from(order.read_u16(bytes, off)?.cast_signed()),
        4 | 13 => f64_to_f32(f64::from(order.read_u32(bytes, off)?)),
        9 => f64_to_f32(f64::from(order.read_u32(bytes, off)?.cast_signed())),
        5 => {
            let (n, d) = (
                f64::from(order.read_u32(bytes, off)?),
                f64::from(order.read_u32(bytes, off + 4)?),
            );
            (d != 0.0).then(|| f64_to_f32(n / d))?
        }
        10 => {
            let (n, d) = (
                f64::from(order.read_u32(bytes, off)?.cast_signed()),
                f64::from(order.read_u32(bytes, off + 4)?.cast_signed()),
            );
            (d != 0.0).then(|| f64_to_f32(n / d))?
        }
        11 => f32::from_bits(order.read_u32(bytes, off)?),
        12 => {
            let &[b0, b1, b2, b3, b4, b5, b6, b7] = bytes.get(off..off + 8)? else {
                return None;
            };
            let arr = [b0, b1, b2, b3, b4, b5, b6, b7];
            f64_to_f32(match order {
                SampleByteOrder::Little => f64::from_le_bytes(arr),
                SampleByteOrder::Big => f64::from_be_bytes(arr),
            })
        }
        _ => return None,
    };
    val.is_finite().then_some(val)
}

pub(crate) fn read_f32_vec_bounded(
    bytes: &[u8],
    order: SampleByteOrder,
    entry_off: usize,
    ft: u16,
    count: usize,
    max_len: usize,
) -> Option<Vec<f32>> {
    if count == 0 || count > max_len {
        return None;
    }
    let val_off = if count.checked_mul(elem_bytes(ft)?)? <= 4 {
        entry_off + 8
    } else {
        usize::try_from(order.read_u32(bytes, entry_off + 8)?).ok()?
    };
    (0..count)
        .map(|i| read_f32_scalar(bytes, order, ft, val_off, i))
        .collect()
}

fn read_f32_vec(
    bytes: &[u8],
    order: SampleByteOrder,
    entry_off: usize,
    ft: u16,
    count: usize,
) -> Option<Vec<f32>> {
    read_f32_vec_bounded(
        bytes,
        order,
        entry_off,
        ft,
        count,
        MAX_REPEAT_DIM * MAX_REPEAT_DIM,
    )
}

fn read_mat3(
    bytes: &[u8],
    order: SampleByteOrder,
    entry_off: usize,
    ft: u16,
    count: usize,
) -> Option<[[f32; 3]; 3]> {
    (count >= 9).then_some(())?;
    let v = read_f32_vec(bytes, order, entry_off, ft, 9)?;
    Some(std::array::from_fn(|r| {
        std::array::from_fn(|c| v[r * 3 + c])
    }))
}

pub(crate) fn read_uint_vec(
    bytes: &[u8],
    order: SampleByteOrder,
    entry_off: usize,
    ft: u16,
    count: usize,
) -> Option<Vec<u32>> {
    if count == 0 {
        return None;
    }
    let w = elem_bytes(ft)?;
    let off = if count.checked_mul(w)? <= 4 {
        entry_off + 8
    } else {
        usize::try_from(order.read_u32(bytes, entry_off + 8)?).ok()?
    };
    match ft {
        1 | 7 => bytes
            .get(off..off.checked_add(count)?)
            .map(|s| s.iter().map(|&b| u32::from(b)).collect()),
        3 => (0..count)
            .map(|i| {
                order
                    .read_u16(bytes, off.checked_add(i * 2)?)
                    .map(u32::from)
            })
            .collect(),
        4 | 13 => (0..count)
            .map(|i| order.read_u32(bytes, off.checked_add(i * 4)?))
            .collect(),
        _ => None,
    }
}

pub(crate) fn read_first_uint(
    bytes: &[u8],
    order: SampleByteOrder,
    entry_off: usize,
    ft: u16,
    count: usize,
) -> Option<u32> {
    read_uint_vec(bytes, order, entry_off, ft, count.min(1))?
        .first()
        .copied()
}

fn read_ascii_trimmed(
    bytes: &[u8],
    order: SampleByteOrder,
    entry_off: usize,
    ft: u16,
    count: usize,
) -> Option<String> {
    if ft != 2 || count == 0 || count > MAX_MAKE_MODEL_ASCII_BYTES {
        return None;
    }
    let off = if count <= 4 {
        entry_off + 8
    } else {
        usize::try_from(order.read_u32(bytes, entry_off + 8)?).ok()?
    };
    let raw = bytes.get(off..off.checked_add(count)?)?;
    let nul_trimmed = raw.split(|&b| b == 0).next().unwrap_or(raw);
    let text = String::from_utf8_lossy(nul_trimmed).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

pub(super) fn parse_exif_cfa_pattern_a302(
    bytes: &[u8],
    order: SampleByteOrder,
    entry: &RawIfdEntry,
) -> Option<Vec<u8>> {
    let n = usize::try_from(entry.count).ok()?;
    if !matches!(entry.ft, 1 | 7) || n < EXIF_CFA_PATTERN_MIN_BYTES {
        return None;
    }
    let raw = read_uint_vec(
        bytes,
        order,
        entry.pos,
        entry.ft,
        n.min(EXIF_CFA_PATTERN_XTRANS_BYTES),
    )?;
    let pat_bytes: Vec<u8> = raw
        .into_iter()
        .filter_map(|v| u8::try_from(v).ok())
        .collect();
    if pat_bytes.len() < EXIF_CFA_PATTERN_MIN_BYTES {
        return None;
    }
    let header = [pat_bytes[0], pat_bytes[1], pat_bytes[2], pat_bytes[3]];
    if header == EXIF_CFA_REPEAT_2X2_BE || header == EXIF_CFA_REPEAT_2X2_LE {
        Some(pat_bytes[EXIF_CFA_HEADER_BYTES..EXIF_CFA_PATTERN_MIN_BYTES].to_vec())
    } else if (header == EXIF_CFA_REPEAT_6X6_BE || header == EXIF_CFA_REPEAT_6X6_LE)
        && pat_bytes.len() >= EXIF_CFA_PATTERN_XTRANS_BYTES
    {
        Some(pat_bytes[EXIF_CFA_HEADER_BYTES..EXIF_CFA_PATTERN_XTRANS_BYTES].to_vec())
    } else {
        None
    }
}

pub(super) fn parse_default_crop(
    bytes: &[u8],
    order: SampleByteOrder,
    entries: &[RawIfdEntry],
) -> Option<DngRect> {
    let read_pair = |tag: u16| -> Option<[u32; 2]> {
        let e = entries.iter().find(|x| x.tag == tag)?;
        usize::try_from(e.count).ok().filter(|&c| c >= 2)?;
        let f = read_f32_vec(bytes, order, e.pos, e.ft, 2)?;
        (f[0] >= 0.0 && f[1] >= 0.0).then_some([
            round_non_negative_f64_to_u32(f64::from(f[0])),
            round_non_negative_f64_to_u32(f64::from(f[1])),
        ])
    };
    let [x, y] = read_pair(0xC61F)?;
    let [width, height] = read_pair(0xC620)?;
    (width > 0 && height > 0).then_some(DngRect {
        x,
        y,
        width,
        height,
    })
}

fn scan_image_ifds(bytes: &[u8], order: SampleByteOrder) -> (Vec<ScannedIfd>, Vec<usize>) {
    let Some(ifd0) = order
        .read_u32(bytes, 4)
        .and_then(|v| usize::try_from(v).ok())
        .filter(|&o| o >= 8)
    else {
        return (Vec::new(), Vec::new());
    };
    let mut queue = std::collections::VecDeque::from([ifd0]);
    let mut visited = Vec::new();
    let mut image_ifds = Vec::new();
    let mut exif_ifds = Vec::new();

    while let Some(off) = queue.pop_front() {
        if visited.len() >= MAX_IFDS_VISITED || visited.contains(&off) {
            continue;
        }
        visited.push(off);
        let Ok((_, next_ifd, entries)) = parse_ifd_at(bytes, order, off) else {
            continue;
        };
        let mut subfile_type = 0_u32;
        let mut photometric = None;
        let mut width = 0_u32;
        let mut height = 0_u32;
        for e in &entries {
            let Ok(n) = usize::try_from(e.count) else {
                continue;
            };
            match e.tag {
                0x00FE => subfile_type = read_first_uint(bytes, order, e.pos, e.ft, n).unwrap_or(0),
                0x0100 => width = read_first_uint(bytes, order, e.pos, e.ft, n).unwrap_or(0),
                0x0101 => height = read_first_uint(bytes, order, e.pos, e.ft, n).unwrap_or(0),
                0x0106 => photometric = read_first_uint(bytes, order, e.pos, e.ft, n),
                0x014A if matches!(e.ft, 4 | 13) => {
                    if let Some(subs) = read_uint_vec(bytes, order, e.pos, e.ft, n.min(16)) {
                        queue.extend(
                            subs.into_iter()
                                .filter_map(|v| usize::try_from(v).ok())
                                .filter(|&s| s >= 8),
                        );
                    }
                }
                0x8769 if matches!(e.ft, 4 | 13) => {
                    if let Some(ex) = read_first_uint(bytes, order, e.pos, e.ft, n)
                        .and_then(|v| usize::try_from(v).ok())
                        .filter(|&s| s >= 8)
                    {
                        exif_ifds.push(ex);
                    }
                }
                _ => {}
            }
        }
        if let Ok(next) = usize::try_from(next_ifd)
            && next >= 8
        {
            queue.push_back(next);
        }
        image_ifds.push(ScannedIfd {
            offset: off,
            subfile_type,
            photometric,
            width,
            height,
            entries,
        });
    }
    (image_ifds, exif_ifds)
}

fn select_primary_raw_index(ifds: &[ScannedIfd], want_photometric: Option<u32>) -> Option<usize> {
    let area = |ifd: &ScannedIfd| u64::from(ifd.width) * u64::from(ifd.height);
    let matches_photo = |p: Option<u32>| match want_photometric {
        Some(target) => p == Some(target),
        None => matches!(p, Some(32_803 | 34_892)),
    };
    // Strict DNG rule: primary full-resolution raw image has NewSubFileType == 0 (never preview/mask).
    if let Some((idx, _)) = ifds
        .iter()
        .enumerate()
        .filter(|(_, d)| d.subfile_type == 0 && matches_photo(d.photometric))
        .max_by_key(|&(i, d)| (area(d), usize::MAX - i))
    {
        return Some(idx);
    }
    if want_photometric.is_some() {
        return None;
    }
    // Metadata-only fallback for calibration-only synthetic DNG IFDs (`NewSubFileType == 0`).
    // Prefer a larger area; on `area == 0` ties prefer child SubIFDs (`i > 0`) over bare IFD0
    // containers because `extract_dng_tiff_metadata` already scans `ifds[0]` for shared tags.
    ifds.iter()
        .enumerate()
        .filter(|(_, d)| d.subfile_type == 0)
        .max_by_key(|&(i, d)| (area(d), if area(d) == 0 { i } else { usize::MAX - i }))
        .map(|(i, _)| i)
}

pub(super) fn find_primary_raw_ifd(
    bytes: &[u8],
    order: SampleByteOrder,
    want_photometric: Option<u32>,
) -> Option<ScannedIfd> {
    let (mut ifds, _) = scan_image_ifds(bytes, order);
    let idx = select_primary_raw_index(&ifds, want_photometric)?;
    Some(ifds.swap_remove(idx))
}

type NoisePair = ((f32, f32), ([f32; 3], [f32; 3]));

/// Converts a DNG `NoiseProfile` (`0xC761`) `[S_0, O_0, ...]` slice into mean + `[R, G, B]` pairs,
/// mapping 4-plane Bayer profiles according to the spatial 2×2 `cfa` order (`RGGB`, `BGGR`, `GRBG`, `GBRG`).
#[must_use]
pub fn parse_noise_profile_planes_for_cfa(vals: &[f32], cfa: BayerCfa) -> Option<NoisePair> {
    if vals.len() < 2 || !vals.len().is_multiple_of(2) || vals.len() > 16 {
        return None;
    }
    let planes = vals.len() / 2;
    let (mut sa, mut sb) = (0.0_f32, 0.0_f32);
    for p in 0..planes {
        let (a, b) = (vals[p * 2], vals[p * 2 + 1]);
        if !a.is_finite() || !b.is_finite() || a < 0.0 || b < 0.0 {
            return None;
        }
        sa += a;
        sb += b;
    }
    let inv = 1.0 / f32::from(u8::try_from(planes).unwrap_or(1));
    let rgb = match planes {
        1 => ([vals[0]; 3], [vals[1]; 3]),
        2 => ([vals[0], vals[2], vals[0]], [vals[1], vals[3], vals[1]]),
        3 => ([vals[0], vals[2], vals[4]], [vals[1], vals[3], vals[5]]),
        _ => {
            let cell = cfa.cell();
            let (mut ra, mut rb) = (0.0_f32, 0.0_f32);
            let (mut ga, mut gb, mut gc) = (0.0_f32, 0.0_f32, 0.0_f32);
            let (mut ba, mut bb) = (0.0_f32, 0.0_f32);
            for (slot, &color) in cell.iter().enumerate() {
                let (s, o) = (vals[slot * 2], vals[slot * 2 + 1]);
                match color {
                    CfaColor::Red => (ra, rb) = (s, o),
                    CfaColor::Green => {
                        ga += s;
                        gb += o;
                        gc += 1.0;
                    }
                    CfaColor::Blue => (ba, bb) = (s, o),
                }
            }
            let inv_g = 1.0 / gc.max(1.0);
            ([ra, ga * inv_g, ba], [rb, gb * inv_g, bb])
        }
    };
    Some(((sa * inv, sb * inv), rgb))
}

/// Converts a DNG `NoiseProfile` (`0xC761`) slice assuming canonical `RGGB` order when 4-plane
/// (prefer [`parse_noise_profile_planes_for_cfa`] when the sensor [`BayerCfa`] is known).
#[must_use]
pub fn parse_noise_profile_planes_to_rgb(vals: &[f32]) -> Option<NoisePair> {
    parse_noise_profile_planes_for_cfa(vals, BayerCfa::Rggb)
}

/// Complete extracted DNG 1.4–1.7 metadata from `IFD0`, the primary raw IFD, and `ExifIFD`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct DngTiffMetadata {
    /// Camera manufacturer from `Make` (`0x010F`), trimmed of NULs and whitespace.
    pub make: Option<String>,
    /// Camera model from `Model` (`0x0110`), trimmed of NULs and whitespace.
    pub model: Option<String>,
    /// Separated `OpcodeList1/2/3` descriptors from the primary raw image IFD only.
    pub opcodes: DngOpcodeLists,
    /// Detected 2×2 [`BayerCfa`] pattern on the primary raw image IFD.
    pub cfa: Option<BayerCfa>,
    /// Detected [`RawCfaLayout`] (`2×2` Bayer or `6×6` Fujifilm X-Trans) on the primary raw IFD.
    pub cfa_layout: Option<RawCfaLayout>,
    /// `BlackLevelRepeatDim` (`0xC619`, `[repeat_rows, repeat_cols]`, `[1, 1]` when omitted).
    pub black_level_repeat_dim: [usize; 2],
    /// Exact row-major `repeat_rows × repeat_cols` `BlackLevel` (`0xC61A`) grid.
    pub black_level_grid: Vec<f32>,
    /// Exact 4-phase `[f32; 4]` `BlackLevel` (`0xC61A`) expanded for 2×2 Bayer alignment.
    pub black_levels_f32: Option<[f32; 4]>,
    /// Exact 4-phase `[f32; 4]` `WhiteLevel` (`0xC61D`).
    pub white_levels_f32: Option<[f32; 4]>,
    /// 3-channel `[f32; 3]` `BlackLevel` (for `LinearRaw`).
    pub black_levels_rgb: Option<[f32; 3]>,
    /// 3-channel `[f32; 3]` `WhiteLevel` (for `LinearRaw`).
    pub white_levels_rgb: Option<[f32; 3]>,
    /// Per-active-column additive `BlackLevelDeltaH` (`0xC61B`).
    pub black_level_delta_h: Vec<f32>,
    /// Per-active-row additive `BlackLevelDeltaV` (`0xC61C`).
    pub black_level_delta_v: Vec<f32>,
    /// Stage-1 `LinearizationTable` (`0xC618`) 16-bit lookup table.
    pub linearization_table: Vec<u16>,
    /// `ActiveArea` (`0xC68D`, `[top, left, bottom, right]`).
    pub active_area: Option<[usize; 4]>,
    /// Optical-black `MaskedAreas` (`0xC68E`, `[top, left, bottom, right]` rectangles).
    pub masked_areas: Vec<[usize; 4]>,
    /// `DefaultCropOrigin` / `DefaultCropSize` (`0xC61F` / `0xC620`).
    pub default_crop: Option<DngRect>,
    /// DNG 1.6 spatially and intensity-indexed `ProfileGainTableMap` (`0xCD2D`).
    pub profile_gain_table_map: Option<DngProfileGainTableMap>,
    /// DNG 1.4/1.7 `ProfileHueSatMap`, `ProfileLookTable`, and `ProfileToneCurve` tables.
    pub profile_tables: DngProfileTables,
    /// Primary raw `PhotometricInterpretation` (`32803` CFA, `34892` `LinearRaw`).
    pub photometric: Option<u32>,
    /// Primary raw `SamplesPerPixel`.
    pub samples_per_pixel: Option<u32>,
    /// `BaselineExposure` (`0xC62A`) in EV stops.
    pub baseline_exposure_ev: Option<f32>,
    /// Mean `(shot_slope_a, read_var_b)` from `NoiseProfile` (`0xC761`).
    pub noise_profile: Option<(f32, f32)>,
    /// CFA-aware per-channel `([a_R, a_G, a_B], [b_R, b_G, b_B])` from `NoiseProfile`.
    pub noise_profile_rgb: Option<([f32; 3], [f32; 3])>,
    /// Exif `ISOSpeedRatings` (`0x8827`).
    pub iso_speed: Option<u32>,
    /// Exif `RecommendedExposureIndex` (`0x8832`).
    pub rei_iso: Option<u32>,
    /// Raw calibration tag inputs ready for [`crate::solve_dng_color_calibration`].
    pub calibration_input: DngCalibrationInput,
}

fn expand_4phase_with_repeat(vals: &[f32], repeat: [usize; 2]) -> Option<[f32; 4]> {
    (!vals.iter().any(|&x| !x.is_finite() || x < 0.0)).then_some(())?;
    match (repeat, vals) {
        (_, [v0]) => Some([*v0; 4]),
        ([2, 1], [r0, r1, ..]) => Some([*r0, *r0, *r1, *r1]),
        ([1, 2], [c0, c1, ..]) => Some([*c0, *c1, *c0, *c1]),
        ([rr, rc], _) if rr >= 2 && rc >= 2 && vals.len() >= rr * rc => {
            Some([vals[0], vals[1], vals[rc], vals[rc + 1]])
        }
        (_, [v0, v1]) => Some([*v0, *v1, *v0, *v1]),
        (_, [v0, v1, v2, v3, ..]) => Some([*v0, *v1, *v2, *v3]),
        _ => None,
    }
}

fn expand_rgb(v: &[f32]) -> Option<[f32; 3]> {
    (!v.iter().any(|&x| !x.is_finite() || x < 0.0)).then_some(())?;
    match v {
        [a] => Some([*a; 3]),
        [a, b, c, ..] => Some([*a, *b, *c]),
        _ => None,
    }
}

fn apply_shared_profile_tags(
    b: &[u8],
    order: SampleByteOrder,
    entries: &[RawIfdEntry],
    meta: &mut DngTiffMetadata,
    raw_noise: &mut Option<Vec<f32>>,
) {
    let cal = &mut meta.calibration_input;
    for e in entries {
        let Ok(n) = usize::try_from(e.count) else {
            continue;
        };
        let off = e.pos;
        let ft = e.ft;
        match e.tag {
            0x010F => meta.make = read_ascii_trimmed(b, order, off, ft, n).or(meta.make.take()),
            0x0110 => meta.model = read_ascii_trimmed(b, order, off, ft, n).or(meta.model.take()),
            0x7303 if n >= 3 && cal.fallback_wb_coeffs[0] <= 0.0 => {
                if let Some(v) = read_f32_vec(b, order, off, ft, 3)
                    && v[0] > 0.0
                    && v[1] > 0.0
                    && v[2] > 0.0
                {
                    cal.fallback_wb_coeffs = [v[1], v[0], v[2], f32::NAN];
                }
            }
            0x7313 if n >= 4 && cal.fallback_wb_coeffs[0] <= 0.0 => {
                if let Some(v) = read_f32_vec(b, order, off, ft, 4)
                    && v[0] > 0.0
                    && v[1] > 0.0
                    && v[3] > 0.0
                {
                    cal.fallback_wb_coeffs = [v[0], v[1], v[3], f32::NAN];
                }
            }
            0xC65A => {
                cal.calib_illum_1 = read_first_uint(b, order, off, ft, n).or(cal.calib_illum_1);
            }
            0xC65B => {
                cal.calib_illum_2 = read_first_uint(b, order, off, ft, n).or(cal.calib_illum_2);
            }
            0xC621 => cal.color_matrix_1 = read_mat3(b, order, off, ft, n).or(cal.color_matrix_1),
            0xC622 => cal.color_matrix_2 = read_mat3(b, order, off, ft, n).or(cal.color_matrix_2),
            0xC714 => {
                cal.forward_matrix_1 = read_mat3(b, order, off, ft, n).or(cal.forward_matrix_1);
            }
            0xC715 => {
                cal.forward_matrix_2 = read_mat3(b, order, off, ft, n).or(cal.forward_matrix_2);
            }
            0xC623 => cal.camera_calib_1 = read_mat3(b, order, off, ft, n).or(cal.camera_calib_1),
            0xC624 => cal.camera_calib_2 = read_mat3(b, order, off, ft, n).or(cal.camera_calib_2),
            0xC627 if n >= 3 => {
                if let Some(v) = read_f32_vec(b, order, off, ft, 3) {
                    cal.analog_balance = Some([v[0], v[1], v[2]]);
                }
            }
            0xC628 if n >= 3 => {
                if let Some(v) = read_f32_vec(b, order, off, ft, 3) {
                    cal.as_shot_neutral = Some([v[0], v[1], v[2]]);
                }
            }
            0xC629 if n >= 2 => {
                if let Some(v) = read_f32_vec(b, order, off, ft, 2) {
                    cal.as_shot_white_xy = Some([v[0], v[1]]);
                }
            }
            0xC62A if n == 1 => {
                if let Some(v) = read_f32_vec(b, order, off, ft, 1) {
                    meta.baseline_exposure_ev = Some(v[0]);
                    cal.baseline_exposure_ev = Some(v[0]);
                }
            }
            0xC761 if matches!(ft, 5 | 11 | 12) => {
                if let Some(v) = read_f32_vec(b, order, off, ft, n) {
                    *raw_noise = Some(v);
                }
            }
            TAG_PROFILE_GAIN_TABLE_MAP
                if matches!(ft, 1 | 7) && (64..=MAX_GAIN_TABLE_BYTES).contains(&n) =>
            {
                if let Some(so) = order
                    .read_u32(b, off + 8)
                    .and_then(|v| usize::try_from(v).ok())
                    && let Some(slice) = b.get(so..so.saturating_add(n))
                    && let Some(gtm) = DngProfileGainTableMap::parse(slice, order)
                {
                    meta.profile_gain_table_map = Some(gtm);
                }
            }
            0x8827 => {
                meta.iso_speed = read_first_uint(b, order, off, ft, n)
                    .filter(|&v| v > 0)
                    .or(meta.iso_speed);
            }
            0x8832 => {
                meta.rei_iso = read_first_uint(b, order, off, ft, n)
                    .filter(|&v| v > 0)
                    .or(meta.rei_iso);
            }
            _ => {}
        }
    }
    parse_profile_tables_from_ifd_entries(b, order, entries, &mut meta.profile_tables);
}

fn parse_rect_quad(v: &[f32]) -> Option<[usize; 4]> {
    let coord = |x: f32| {
        (0.0..=1.0e8)
            .contains(&x)
            .then(|| round_non_negative_f64_to_u32(f64::from(x.round())) as usize)
    };
    let (t, l, bt, r) = (coord(v[0])?, coord(v[1])?, coord(v[2])?, coord(v[3])?);
    (bt > t && r > l).then_some([t, l, bt, r])
}

fn apply_primary_raw_tags(
    b: &[u8],
    order: SampleByteOrder,
    entries: &[RawIfdEntry],
    meta: &mut DngTiffMetadata,
) {
    let mut repeat_dim: Option<[usize; 2]> = None;
    let mut raw_bl: Option<Vec<f32>> = None;
    for e in entries {
        let Ok(n) = usize::try_from(e.count) else {
            continue;
        };
        let (off, ft) = (e.pos, e.ft);
        match e.tag {
            0x0106 => meta.photometric = read_first_uint(b, order, off, ft, n),
            0x0115 => meta.samples_per_pixel = read_first_uint(b, order, off, ft, n),
            0x7310 if n >= 4 && raw_bl.is_none() => {
                raw_bl = read_f32_vec(b, order, off, ft, 4);
            }
            0x787F if n >= 1 && meta.white_levels_f32.is_none() => {
                if let Some(v) = read_f32_vec(b, order, off, ft, n.min(4)) {
                    meta.white_levels_f32 = expand_4phase_with_repeat(&v, [2, 2]);
                    meta.white_levels_rgb = expand_rgb(&v);
                }
            }
            0xC618 if n <= MAX_LINEARIZATION_LEN => {
                if let Some(v) = read_uint_vec(b, order, off, ft, n) {
                    meta.linearization_table = v
                        .into_iter()
                        .map(|x| u16::try_from(x).unwrap_or(u16::MAX))
                        .collect();
                }
            }
            0xC619 if n >= 2 => {
                if let Some(v) = read_uint_vec(b, order, off, ft, 2) {
                    let (rr, rc) = (v[0] as usize, v[1] as usize);
                    if (1..=MAX_REPEAT_DIM).contains(&rr) && (1..=MAX_REPEAT_DIM).contains(&rc) {
                        repeat_dim = Some([rr, rc]);
                    }
                }
            }
            0xC61A => raw_bl = read_f32_vec(b, order, off, ft, n),
            0xC61B => {
                if let Some(v) = read_f32_vec_bounded(b, order, off, ft, n, MAX_DELTA_LINE_LEN) {
                    meta.black_level_delta_h = v;
                }
            }
            0xC61C => {
                if let Some(v) = read_f32_vec_bounded(b, order, off, ft, n, MAX_DELTA_LINE_LEN) {
                    meta.black_level_delta_v = v;
                }
            }
            0xC61D => {
                if let Some(v) = read_f32_vec(b, order, off, ft, n) {
                    meta.white_levels_f32 = expand_4phase_with_repeat(&v, [2, 2]);
                    meta.white_levels_rgb = expand_rgb(&v);
                }
            }
            0xC68D if n >= 4 => {
                if let Some(q) = read_f32_vec(b, order, off, ft, 4)
                    .as_deref()
                    .and_then(parse_rect_quad)
                {
                    meta.active_area = Some(q);
                }
            }
            0xC68E if n >= 4 && n.is_multiple_of(4) => {
                let cap = n.min(MAX_MASKED_AREAS * 4);
                if let Some(v) = read_f32_vec_bounded(b, order, off, ft, cap, MAX_MASKED_AREAS * 4)
                {
                    meta.masked_areas = v
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .filter_map(|q| parse_rect_quad(q))
                        .collect();
                }
            }
            0xC740 | 0xC741 | 0xC74E if matches!(ft, 1 | 7) && n > 4 => {
                extend_opcode_list_entry(b, order, e, n, &mut meta.opcodes);
            }
            _ => {}
        }
    }
    apply_primary_raw_cfa_tags(b, order, entries, meta);
    meta.default_crop = parse_default_crop(b, order, entries);
    finalize_black_level_grid(raw_bl, repeat_dim, meta);
}

fn apply_primary_raw_cfa_tags(
    b: &[u8],
    order: SampleByteOrder,
    entries: &[RawIfdEntry],
    meta: &mut DngTiffMetadata,
) {
    let mut cfa_repeat_dim: Option<[u32; 2]> = None;
    let mut cfa_pattern_bytes: Option<Vec<u8>> = None;
    for e in entries {
        let Ok(n) = usize::try_from(e.count) else {
            continue;
        };
        match e.tag {
            0x828D if n >= 2 => {
                if let Some(v) = read_uint_vec(b, order, e.pos, e.ft, 2) {
                    cfa_repeat_dim = Some([v[0], v[1]]);
                }
            }
            0x828E => {
                if let Some(v) = read_uint_vec(b, order, e.pos, e.ft, n.min(XTRANS_CFA_LEN)) {
                    cfa_pattern_bytes =
                        Some(v.into_iter().filter_map(|x| u8::try_from(x).ok()).collect());
                }
            }
            0xA302 if cfa_pattern_bytes.is_none() => {
                cfa_pattern_bytes = parse_exif_cfa_pattern_a302(b, order, e);
            }
            _ => {}
        }
    }
    if let Some(pat) = cfa_pattern_bytes
        && let Some(layout) = RawCfaLayout::from_dng_pattern(cfa_repeat_dim, &pat)
    {
        meta.cfa_layout = Some(layout);
        meta.cfa = layout.as_bayer();
    }
}

fn extend_opcode_list_entry(
    b: &[u8],
    order: SampleByteOrder,
    e: &RawIfdEntry,
    n: usize,
    opcodes: &mut DngOpcodeLists,
) {
    if let Some(so) = order
        .read_u32(b, e.pos + 8)
        .and_then(|v| usize::try_from(v).ok())
        && let Some(slice) = b.get(so..so.saturating_add(n))
    {
        let stage = match e.tag {
            0xC740 => 1,
            0xC741 => 2,
            _ => 3,
        };
        opcodes.extend_stage(stage, parse_dng_opcode_slice(slice));
    }
}

fn finalize_black_level_grid(
    raw_bl: Option<Vec<f32>>,
    repeat_dim: Option<[usize; 2]>,
    meta: &mut DngTiffMetadata,
) {
    if let Some(v) = raw_bl {
        let rep = repeat_dim.unwrap_or(match v.len() {
            4.. => [2, 2],
            2 => [1, 2],
            _ => [1, 1],
        });
        meta.black_level_repeat_dim = rep;
        let need = rep[0] * rep[1];
        if v.len() >= need && !v[..need].iter().any(|&x| !x.is_finite() || x < 0.0) {
            meta.black_level_grid = v[..need].to_vec();
        }
        meta.black_levels_f32 = expand_4phase_with_repeat(&v, rep);
        meta.black_levels_rgb = expand_rgb(&v);
    } else {
        meta.black_level_repeat_dim = repeat_dim.unwrap_or([1, 1]);
    }
}

/// Extracts [`DngTiffMetadata`] from `IFD0`, the single primary raw image IFD (`NewSubFileType == 0`),
/// and `ExifIFD`, ignoring reduced-resolution preview/thumbnail IFDs (`NewSubFileType & 1 != 0`).
#[must_use]
pub fn extract_dng_tiff_metadata(bytes: &[u8]) -> DngTiffMetadata {
    let Some(order) = tiff_order(bytes) else {
        return DngTiffMetadata::default();
    };
    let (ifds, exif_ifds) = scan_image_ifds(bytes, order);
    if ifds.is_empty() {
        return DngTiffMetadata::default();
    }
    let mut meta = DngTiffMetadata {
        black_level_repeat_dim: [1, 1],
        ..DngTiffMetadata::default()
    };
    let mut raw_noise: Option<Vec<f32>> = None;

    // Shared DNG camera profile tags live in IFD0; primary raw SubIFD may refine/override them.
    apply_shared_profile_tags(bytes, order, &ifds[0].entries, &mut meta, &mut raw_noise);
    if let Some(p_idx) = select_primary_raw_index(&ifds, None) {
        if ifds[p_idx].offset != ifds[0].offset {
            apply_shared_profile_tags(
                bytes,
                order,
                &ifds[p_idx].entries,
                &mut meta,
                &mut raw_noise,
            );
        }
        apply_primary_raw_tags(bytes, order, &ifds[p_idx].entries, &mut meta);
    }
    for ex_off in exif_ifds {
        if let Ok((_, _, ex_entries)) = parse_ifd_at(bytes, order, ex_off) {
            for e in &ex_entries {
                let Ok(n) = usize::try_from(e.count) else {
                    continue;
                };
                match e.tag {
                    0x8827 => {
                        meta.iso_speed = read_first_uint(bytes, order, e.pos, e.ft, n)
                            .filter(|&v| v > 0)
                            .or(meta.iso_speed);
                    }
                    0x8832 => {
                        meta.rei_iso = read_first_uint(bytes, order, e.pos, e.ft, n)
                            .filter(|&v| v > 0)
                            .or(meta.rei_iso);
                    }
                    _ => {}
                }
            }
        }
    }
    if let Some(ref np) = raw_noise {
        let cfa = meta.cfa.unwrap_or(BayerCfa::Rggb);
        if let Some((m, rgb)) = parse_noise_profile_planes_for_cfa(np, cfa) {
            meta.noise_profile = Some(m);
            meta.noise_profile_rgb = Some(rgb);
        }
    }
    meta
}

/// Fast header-only extractor returning [`DngProfileTables`] (`ProfileHueSatMap`, `ProfileLookTable`,
/// `ProfileToneCurve`) from `IFD0` and the primary raw `SubIFD` without decoding image pixels.
#[must_use]
pub fn extract_dng_profile_tables(bytes: &[u8]) -> DngProfileTables {
    let Some(order) = tiff_order(bytes) else {
        return DngProfileTables::default();
    };
    let (ifds, _) = scan_image_ifds(bytes, order);
    if ifds.is_empty() {
        return DngProfileTables::default();
    }
    let mut tables = DngProfileTables::default();
    parse_profile_tables_from_ifd_entries(bytes, order, &ifds[0].entries, &mut tables);
    if let Some(p_idx) = select_primary_raw_index(&ifds, None)
        && ifds[p_idx].offset != ifds[0].offset
    {
        parse_profile_tables_from_ifd_entries(bytes, order, &ifds[p_idx].entries, &mut tables);
    }
    tables
}
