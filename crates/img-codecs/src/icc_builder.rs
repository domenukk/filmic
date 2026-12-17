//! Pure-Rust ICC v4.4 (`ICC.1:2022`) RGB matrix-shaper profile builder emitting spec-compliant
//! `mntr`/`RGB ` profiles with mandatory `rTRC`, `gTRC`, `bTRC` (shared offset), `wtpt`, `chad`,
//! `rXYZ`/`gXYZ`/`bXYZ`, `desc`/`cprt` (`mluc`), and optional `chrm` tags.

#![forbid(unsafe_code)]

const ICC_HEADER_BYTES: usize = 128;
const ICC_VERSION_4_4: u32 = 0x0440_0000;
const ICC_TAG_COUNT_BYTES: usize = 4;
const ICC_TAG_ENTRY_BYTES: usize = 12;
const ICC_TAG_ALIGN_BYTES: usize = 4;
const FIXED16_SCALE: f64 = 65_536.0;
const MLUC_RECORD_COUNT: u32 = 1;
const MLUC_RECORD_SIZE: u32 = 12;
const MLUC_HEADER_BYTES: usize = 28;
const MLUC_HEADER_BYTES_U32: u32 = 28;
const CHRM_CHANNEL_COUNT: u16 = 3;
const CHRM_PHOSPHOR_UNKNOWN: u16 = 0;
const PARA_FUNC_TYPE_GAMMA: u16 = 0;
const PARA_FUNC_TYPE_IEC_SRGB: u16 = 3;

/// Exact ICC PCS D50 illuminant `XYZ` (`s15Fixed16Number` `[0x0000f6d6, 0x00010000, 0x0000d32d]`).
pub const ICC_D50_ILLUMINANT_XYZ: [f32; 3] = [63_190.0 / 65_536.0, 1.0, 54_061.0 / 65_536.0];

/// Bradford D65-to-D50 `3×3` chromatic adaptation matrix (row-major).
pub const ICC_BRADFORD_D65_TO_D50: [[f32; 3]; 3] = [
    [1.047_887_4, 0.022_919_7, -0.050_215_5],
    [0.029_583_2, 0.990_482, -0.017_078_6],
    [-0.009_251_6, 0.015_072_1, 0.751_683_3],
];

/// Bradford D50-adapted `[rXYZ, gXYZ, bXYZ]` columns for `Display P3 (D65)`.
pub const ICC_DISPLAY_P3_D50_COLORANTS: [[f32; 3]; 3] = [
    [0.515_119_6, 0.241_189_5, -0.001_050_4],
    [0.291_978_9, 0.692_243_4, 0.041_879_1],
    [0.157_104_4, 0.066_567_1, 0.784_076_8],
];

/// Bradford D50-adapted `[rXYZ, gXYZ, bXYZ]` columns for `sRGB (D65)`.
pub const ICC_SRGB_D50_COLORANTS: [[f32; 3]; 3] = [
    [0.436_042, 0.222_484_8, 0.013_920_3],
    [0.385_114_1, 0.716_904_5, 0.097_067_6],
    [0.143_046_7, 0.060_610_6, 0.713_917_5],
];

/// Bradford D50-adapted `[rXYZ, gXYZ, bXYZ]` columns for `ITU-R BT.2020 (D65)`.
pub const ICC_REC2020_D50_COLORANTS: [[f32; 3]; 3] = [
    [0.673_481_3, 0.279_043_1, -0.001_933_5],
    [0.165_672, 0.675_343_7, 0.029_982_7],
    [0.125_049_5, 0.045_613_2, 0.796_856_1],
];

const SRGB_PARA_GAMMA: f64 = 2.4;
const SRGB_PARA_A: f64 = 1.0 / 1.055;
const SRGB_PARA_B: f64 = 0.055 / 1.055;
const SRGB_PARA_C: f64 = 1.0 / 12.92;
const SRGB_PARA_D: f64 = 0.040_45;

const DEFAULT_COPYRIGHT: &str = "No copyright, use freely";
const DISPLAY_P3_DESCRIPTION: &str = "Display P3";
const SRGB_DESCRIPTION: &str = "sRGB IEC61966-2.1";
const LINEAR_REC2020_DESCRIPTION: &str = "Linear Rec.2020";

/// CIE 1931 `(x, y)` primary chromaticities for an ICC `chrm` tag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IccChromaticities {
    /// Red primary `(x, y)`.
    pub red: [f32; 2],
    /// Green primary `(x, y)`.
    pub green: [f32; 2],
    /// Blue primary `(x, y)`.
    pub blue: [f32; 2],
}

/// Transfer curve encoded into the mandatory `rTRC`, `gTRC`, and `bTRC` tags.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IccTransferCurve {
    /// Exact IEC 61966-2-1 piecewise `sRGB` TRC as ICC v4 `para` function type `3` (32 bytes).
    SrgbParametric,
    /// Exact linear identity TRC as ICC `curv` with count `0` (12 bytes).
    LinearIdentity,
    /// Pure power-law gamma (`Y = X^gamma`) as ICC v4 `para` function type `0` (16 bytes).
    PureGamma(f32),
}

/// Complete specification for an ICC v4.4 RGB display (`mntr`) matrix-shaper profile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IccMatrixShaperSpec<'a> {
    /// Human-readable ASCII/Unicode profile description (`desc` `mluc`).
    pub description: &'a str,
    /// Profile copyright notice (`cprt` `mluc`).
    pub copyright: &'a str,
    /// Bradford D50-adapted `[rXYZ, gXYZ, bXYZ]` primary colorants.
    pub d50_colorants: [[f32; 3]; 3],
    /// Optional `3×3` chromatic adaptation matrix (`chad` `sf32`).
    pub chromatic_adaptation: Option<[[f32; 3]; 3]>,
    /// Optional CIE 1931 primary chromaticities (`chrm`).
    pub chromaticities: Option<IccChromaticities>,
    /// Mandatory transfer curve shared across `rTRC`, `gTRC`, and `bTRC`.
    pub transfer: IccTransferCurve,
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "finite colorant/matrix values in [-32768, 32767] fit s15Fixed16Number i32"
)]
fn to_s15_fixed16(v: f64) -> i32 {
    let clamped = if v.is_finite() {
        v.clamp(-32_767.0, 32_767.0)
    } else {
        0.0
    };
    (clamped * FIXED16_SCALE).round() as i32
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped chromaticity in [0.0, 65535.0] fits u16Fixed16Number u32"
)]
fn to_u16_fixed16(v: f64) -> u32 {
    let clamped = if v.is_finite() {
        v.clamp(0.0, 65_535.0)
    } else {
        0.0
    };
    (clamped * FIXED16_SCALE).round() as u32
}

fn encode_mluc_tag(text: &str) -> Vec<u8> {
    let utf16_units: Vec<u16> = text.encode_utf16().collect();
    let str_bytes = u32::try_from(utf16_units.len().saturating_mul(2)).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(MLUC_HEADER_BYTES + utf16_units.len() * 2);
    out.extend_from_slice(b"mluc");
    out.extend_from_slice(&0_u32.to_be_bytes());
    out.extend_from_slice(&MLUC_RECORD_COUNT.to_be_bytes());
    out.extend_from_slice(&MLUC_RECORD_SIZE.to_be_bytes());
    out.extend_from_slice(b"enUS");
    out.extend_from_slice(&str_bytes.to_be_bytes());
    out.extend_from_slice(&MLUC_HEADER_BYTES_U32.to_be_bytes());
    for unit in utf16_units {
        out.extend_from_slice(&unit.to_be_bytes());
    }
    out
}

fn encode_xyz_tag(xyz: [f32; 3]) -> Vec<u8> {
    let mut out = Vec::with_capacity(20);
    out.extend_from_slice(b"XYZ ");
    out.extend_from_slice(&0_u32.to_be_bytes());
    for c in xyz {
        out.extend_from_slice(&to_s15_fixed16(f64::from(c)).to_be_bytes());
    }
    out
}

fn encode_sf32_matrix_tag(mat: &[[f32; 3]; 3]) -> Vec<u8> {
    let mut out = Vec::with_capacity(44);
    out.extend_from_slice(b"sf32");
    out.extend_from_slice(&0_u32.to_be_bytes());
    for row in mat {
        for &c in row {
            out.extend_from_slice(&to_s15_fixed16(f64::from(c)).to_be_bytes());
        }
    }
    out
}

fn encode_chrm_tag(chrm: IccChromaticities) -> Vec<u8> {
    let mut out = Vec::with_capacity(36);
    out.extend_from_slice(b"chrm");
    out.extend_from_slice(&0_u32.to_be_bytes());
    out.extend_from_slice(&CHRM_CHANNEL_COUNT.to_be_bytes());
    out.extend_from_slice(&CHRM_PHOSPHOR_UNKNOWN.to_be_bytes());
    for pair in [chrm.red, chrm.green, chrm.blue] {
        for coord in pair {
            out.extend_from_slice(&to_u16_fixed16(f64::from(coord)).to_be_bytes());
        }
    }
    out
}

fn encode_trc_tag(trc: IccTransferCurve) -> Vec<u8> {
    match trc {
        IccTransferCurve::SrgbParametric => {
            let mut out = Vec::with_capacity(32);
            out.extend_from_slice(b"para");
            out.extend_from_slice(&0_u32.to_be_bytes());
            out.extend_from_slice(&PARA_FUNC_TYPE_IEC_SRGB.to_be_bytes());
            out.extend_from_slice(&0_u16.to_be_bytes());
            for p in [
                SRGB_PARA_GAMMA,
                SRGB_PARA_A,
                SRGB_PARA_B,
                SRGB_PARA_C,
                SRGB_PARA_D,
            ] {
                out.extend_from_slice(&to_s15_fixed16(p).to_be_bytes());
            }
            out
        }
        IccTransferCurve::LinearIdentity => {
            let mut out = Vec::with_capacity(12);
            out.extend_from_slice(b"curv");
            out.extend_from_slice(&0_u32.to_be_bytes());
            out.extend_from_slice(&0_u32.to_be_bytes());
            out
        }
        IccTransferCurve::PureGamma(gamma) => {
            let clamped = if gamma.is_finite() {
                f64::from(gamma.clamp(0.1, 16.0))
            } else {
                2.2
            };
            let mut out = Vec::with_capacity(16);
            out.extend_from_slice(b"para");
            out.extend_from_slice(&0_u32.to_be_bytes());
            out.extend_from_slice(&PARA_FUNC_TYPE_GAMMA.to_be_bytes());
            out.extend_from_slice(&0_u16.to_be_bytes());
            out.extend_from_slice(&to_s15_fixed16(clamped).to_be_bytes());
            out
        }
    }
}

/// Builds a compact, 4-byte-aligned ICC v4.4 (`ICC.1:2022` §8.4) RGB display matrix-shaper
/// profile containing all mandatory tags (`desc`, `cprt`, `wtpt`, `rXYZ`, `gXYZ`, `bXYZ`, `rTRC`,
/// `gTRC`, `bTRC` with shared TRC payload offset, plus optional `chad` and `chrm`).
#[must_use]
pub fn build_rgb_matrix_shaper_icc_v4(spec: &IccMatrixShaperSpec<'_>) -> Vec<u8> {
    let mut unique_tags: Vec<([u8; 4], Vec<u8>)> = Vec::with_capacity(9);
    unique_tags.push((*b"desc", encode_mluc_tag(spec.description)));
    unique_tags.push((*b"cprt", encode_mluc_tag(spec.copyright)));
    unique_tags.push((*b"wtpt", encode_xyz_tag(ICC_D50_ILLUMINANT_XYZ)));
    if let Some(ref chad) = spec.chromatic_adaptation {
        unique_tags.push((*b"chad", encode_sf32_matrix_tag(chad)));
    }
    unique_tags.push((*b"rXYZ", encode_xyz_tag(spec.d50_colorants[0])));
    unique_tags.push((*b"gXYZ", encode_xyz_tag(spec.d50_colorants[1])));
    unique_tags.push((*b"bXYZ", encode_xyz_tag(spec.d50_colorants[2])));
    if let Some(chrm) = spec.chromaticities {
        unique_tags.push((*b"chrm", encode_chrm_tag(chrm)));
    }
    let trc_payload = encode_trc_tag(spec.transfer);

    // Three TRC entries (`rTRC`, `gTRC`, `bTRC`) share a single TRC payload offset.
    let tag_count = unique_tags.len() + 3;
    let table_end = ICC_HEADER_BYTES + ICC_TAG_COUNT_BYTES + tag_count * ICC_TAG_ENTRY_BYTES;
    let mut entries: Vec<([u8; 4], u32, u32)> = Vec::with_capacity(tag_count);
    let mut data_block = Vec::with_capacity(512);
    let mut cursor = table_end;

    for (sig, payload) in unique_tags {
        let off = u32::try_from(cursor).unwrap_or(u32::MAX);
        let sz = u32::try_from(payload.len()).unwrap_or(u32::MAX);
        entries.push((sig, off, sz));
        data_block.extend_from_slice(&payload);
        cursor += payload.len();
        let pad = (ICC_TAG_ALIGN_BYTES - (cursor % ICC_TAG_ALIGN_BYTES)) % ICC_TAG_ALIGN_BYTES;
        data_block.resize(data_block.len() + pad, 0);
        cursor += pad;
    }

    let trc_off = u32::try_from(cursor).unwrap_or(u32::MAX);
    let trc_sz = u32::try_from(trc_payload.len()).unwrap_or(u32::MAX);
    for sig in [*b"rTRC", *b"gTRC", *b"bTRC"] {
        entries.push((sig, trc_off, trc_sz));
    }
    data_block.extend_from_slice(&trc_payload);
    cursor += trc_payload.len();
    let tail_pad = (ICC_TAG_ALIGN_BYTES - (cursor % ICC_TAG_ALIGN_BYTES)) % ICC_TAG_ALIGN_BYTES;
    data_block.resize(data_block.len() + tail_pad, 0);
    cursor += tail_pad;

    let total_size = u32::try_from(cursor).unwrap_or(u32::MAX);
    let mut out = vec![0_u8; cursor];
    out[0..4].copy_from_slice(&total_size.to_be_bytes());
    out[4..8].copy_from_slice(b"flmc"); // Preferred CMM
    out[8..12].copy_from_slice(&ICC_VERSION_4_4.to_be_bytes());
    out[12..16].copy_from_slice(b"mntr"); // Display device profile
    out[16..20].copy_from_slice(b"RGB "); // Data colour space
    out[20..24].copy_from_slice(b"XYZ "); // PCS
    // Creation timestamp: 2026-01-01 00:00:00 UTC (deterministic, zero wall-clock nondeterminism).
    out[24..26].copy_from_slice(&2026_u16.to_be_bytes());
    out[26..28].copy_from_slice(&1_u16.to_be_bytes());
    out[28..30].copy_from_slice(&1_u16.to_be_bytes());
    out[36..40].copy_from_slice(b"acsp"); // Profile file signature
    // PCS illuminant D50 (bytes 68..80).
    for (idx, &coord) in ICC_D50_ILLUMINANT_XYZ.iter().enumerate() {
        let base = 68 + idx * 4;
        out[base..base + 4].copy_from_slice(&to_s15_fixed16(f64::from(coord)).to_be_bytes());
    }
    out[80..84].copy_from_slice(b"flmc"); // Profile creator

    let tag_count_u32 = u32::try_from(entries.len()).unwrap_or(u32::MAX);
    out[ICC_HEADER_BYTES..ICC_HEADER_BYTES + ICC_TAG_COUNT_BYTES]
        .copy_from_slice(&tag_count_u32.to_be_bytes());
    for (i, (sig, off, sz)) in entries.into_iter().enumerate() {
        let base = ICC_HEADER_BYTES + ICC_TAG_COUNT_BYTES + i * ICC_TAG_ENTRY_BYTES;
        out[base..base + 4].copy_from_slice(&sig);
        out[base + 4..base + 8].copy_from_slice(&off.to_be_bytes());
        out[base + 8..base + 12].copy_from_slice(&sz.to_be_bytes());
    }
    out[table_end..table_end + data_block.len()].copy_from_slice(&data_block);
    out
}

/// Builds a spec-compliant ICC v4.4 `Display P3 (D65)` profile with IEC 61966-2-1 `para` type `3`
/// `rTRC`/`gTRC`/`bTRC` tags.
#[must_use]
pub fn build_display_p3_icc_v4() -> Vec<u8> {
    build_rgb_matrix_shaper_icc_v4(&IccMatrixShaperSpec {
        description: DISPLAY_P3_DESCRIPTION,
        copyright: DEFAULT_COPYRIGHT,
        d50_colorants: ICC_DISPLAY_P3_D50_COLORANTS,
        chromatic_adaptation: Some(ICC_BRADFORD_D65_TO_D50),
        chromaticities: Some(IccChromaticities {
            red: [0.680, 0.320],
            green: [0.265, 0.690],
            blue: [0.150, 0.060],
        }),
        transfer: IccTransferCurve::SrgbParametric,
    })
}

/// Builds a spec-compliant ICC v4.4 `sRGB IEC61966-2.1 (D65)` profile with IEC 61966-2-1 `para`
/// type `3` `rTRC`/`gTRC`/`bTRC` tags.
#[must_use]
pub fn build_srgb_icc_v4() -> Vec<u8> {
    build_rgb_matrix_shaper_icc_v4(&IccMatrixShaperSpec {
        description: SRGB_DESCRIPTION,
        copyright: DEFAULT_COPYRIGHT,
        d50_colorants: ICC_SRGB_D50_COLORANTS,
        chromatic_adaptation: Some(ICC_BRADFORD_D65_TO_D50),
        chromaticities: Some(IccChromaticities {
            red: [0.640, 0.330],
            green: [0.300, 0.600],
            blue: [0.150, 0.060],
        }),
        transfer: IccTransferCurve::SrgbParametric,
    })
}

/// Builds a spec-compliant ICC v4.4 `Linear Rec.2020 (D65)` profile with identity linear
/// `rTRC`/`gTRC`/`bTRC` (`curv` count `0`) for HDR floating-point TIFF/EXR/JXL tagging.
#[must_use]
pub fn build_linear_rec2020_icc_v4() -> Vec<u8> {
    build_rgb_matrix_shaper_icc_v4(&IccMatrixShaperSpec {
        description: LINEAR_REC2020_DESCRIPTION,
        copyright: DEFAULT_COPYRIGHT,
        d50_colorants: ICC_REC2020_D50_COLORANTS,
        chromatic_adaptation: Some(ICC_BRADFORD_D65_TO_D50),
        chromaticities: Some(IccChromaticities {
            red: [0.708, 0.292],
            green: [0.170, 0.797],
            blue: [0.131, 0.046],
        }),
        transfer: IccTransferCurve::LinearIdentity,
    })
}
