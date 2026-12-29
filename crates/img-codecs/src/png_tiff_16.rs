//! Genuine 16-bit PNG & 16-bit TIFF export (with embedded ICC, EXIF, and XMP) and full-precision
//! 8/16/32-bit PNG & TIFF import directly into unbounded `SceneLinearRec2020` with `moxcms` v2/v4
//! ICC color management, `cICP` PQ/HLG support, and strictly linear-light straight-alpha blending.

#![forbid(unsafe_code)]

#[cfg(feature = "tiff")]
use std::io::Cursor;
use std::sync::OnceLock;

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

#[cfg(feature = "tiff")]
use crate::icc_builder::build_linear_rec2020_icc_v4;
#[cfg(feature = "png")]
use crate::png_meta::inject_png_ancillary_chunks;
#[cfg(feature = "png")]
use crate::types::Rgb8Image;
use crate::{
    icc::{
        DISPLAY_P3_TO_REC2020, REC2020_TO_DISPLAY_P3, SRGB_TO_REC2020, extract_png_icc_profile,
        iec_61966_2_1_eotf, iec_61966_2_1_oetf,
    },
    icc_cmm::{
        extract_tiff_icc_profile, transform_icc_rgb_f32_to_linear_rec2020,
        transform_icc_rgb16_to_linear_rec2020,
    },
    png_meta::PNG_MAGIC,
    types::{
        DISPLAY_P3_ICC_PROFILE, OutputColorSpace, PhotoEncodeError, PhotoMetadataPayloads,
        SRGB_ICC_PROFILE, trim_trailing_nuls,
    },
};

/// Maximum scene-linear HDR channel value preserved across 16-bit / float / PQ / HLG imports.
pub const MAX_SCENE_HDR_IMPORT_LINEAR: f32 = 64.0;

const SIMD_LANES: usize = 8;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_TRANSFER_PIXELS: usize = 16_384;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const PARALLEL_TRANSFER_CHUNK_PIXELS: usize = 4_096;
const U16_LUT_LEN: usize = 65_536;
const SRGB_OETF_CUT: f32 = 0.003_130_8;
const SRGB_EOTF_CUT: f32 = 0.040_45;
const SRGB_LINEAR_SLOPE: f32 = 12.92;
const SRGB_GAMMA_SCALE: f32 = 1.055;
const SRGB_GAMMA_OFFSET: f32 = 0.055;
const SRGB_GAMMA_EXP: f32 = 2.4;
const SRGB_INV_GAMMA_EXP: f32 = 1.0 / 2.4;
const ROUND_HALF: f32 = 0.5;

const REC2020_TO_SRGB: [[f32; 3]; 3] = [
    [1.660_491, -0.587_641_1, -0.072_849_86],
    [-0.124_550_47, 1.132_899_9, -0.008_349_42],
    [-0.018_150_76, -0.100_578_9, 1.118_729_7],
];

const TIFF_TAG_ICC_PROFILE: u16 = 0x8773;
const TIFF_TAG_XMP: u16 = 0x02BC;
const U8_INV: f32 = 1.0 / 255.0;
const U16_MAX_F32: f32 = 65_535.0;
const U16_INV: f32 = 1.0 / 65_535.0;
const CICP_PRIMARIES_BT2020: u8 = 9;
const CICP_PRIMARIES_P3_D65: u8 = 12;
const CICP_TRANSFER_LINEAR: u8 = 8;
const CICP_TRANSFER_PQ: u8 = 16;
const CICP_TRANSFER_HLG: u8 = 18;
const HLG_REF_GAMMA: f32 = 1.2;
const HLG_WHITE_NORM_INV: f32 = 4.926_108_4;

#[cfg(all(feature = "png", target_os = "android"))]
const MAX_PNG_DIMENSION: u32 = 16_384;
#[cfg(all(feature = "png", not(target_os = "android")))]
const MAX_PNG_DIMENSION: u32 = 32_768;
#[cfg(all(feature = "png", target_os = "android"))]
const MAX_PNG_PIXELS: usize = 48 * 1024 * 1024;
#[cfg(all(feature = "png", not(target_os = "android")))]
const MAX_PNG_PIXELS: usize = 128 * 1024 * 1024;
#[cfg(all(feature = "png", target_os = "android"))]
const MAX_PNG_DECODED_BYTES: usize = 192 * 1024 * 1024;
#[cfg(all(feature = "png", not(target_os = "android")))]
const MAX_PNG_DECODED_BYTES: usize = 512 * 1024 * 1024;

#[cfg(all(feature = "tiff", target_os = "android"))]
const MAX_TIFF_DIMENSION: u32 = 16_384;
#[cfg(all(feature = "tiff", not(target_os = "android")))]
const MAX_TIFF_DIMENSION: u32 = 32_768;
#[cfg(all(feature = "tiff", target_os = "android"))]
const MAX_TIFF_PIXELS: usize = 48 * 1024 * 1024;
#[cfg(all(feature = "tiff", not(target_os = "android")))]
const MAX_TIFF_PIXELS: usize = 128 * 1024 * 1024;
#[cfg(all(feature = "tiff", target_os = "android"))]
const MAX_TIFF_DECODED_BYTES: usize = 256 * 1024 * 1024;
#[cfg(all(feature = "tiff", not(target_os = "android")))]
const MAX_TIFF_DECODED_BYTES: usize = 512 * 1024 * 1024;

/// Borrowed non-empty packed 16-bit `RGB16` image (`width * height * 3` native-endian `u16`s).
#[derive(Debug, Clone, Copy)]
pub struct Rgb16Image<'a> {
    /// Row-major packed `[R, G, B]` 16-bit samples (`0..=65535`).
    pub samples: &'a [u16],
    /// Image width in pixels (`>= 1`).
    pub width: u32,
    /// Image height in pixels (`>= 1`).
    pub height: u32,
}

impl Rgb16Image<'_> {
    /// Validates non-zero dimensions and exact `width * height * 3` sample length.
    ///
    /// # Errors
    ///
    /// Returns [`PhotoEncodeError`] when dimensions are zero or buffer length mismatches.
    pub fn validate(&self) -> Result<(), PhotoEncodeError> {
        if self.width == 0 || self.height == 0 {
            return Err(PhotoEncodeError::BufferMismatch {
                width: self.width,
                height: self.height,
                expected: 3,
                actual: self.samples.len(),
            });
        }
        let expected = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|px| px.checked_mul(3))
            .ok_or(PhotoEncodeError::DimensionsTooLarge {
                width: self.width,
                height: self.height,
            })?;
        if self.samples.len() != expected {
            return Err(PhotoEncodeError::BufferMismatch {
                width: self.width,
                height: self.height,
                actual: self.samples.len(),
                expected,
            });
        }
        Ok(())
    }
}

/// High-bit-depth / HDR image decoded directly into unbounded `Linear Rec.2020 (D65)` (`[0, 64]`).
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedLinearImage {
    /// Stored image width in pixels.
    pub width: u32,
    /// Stored image height in pixels.
    pub height: u32,
    /// Source channel bit depth (`8`, `16`, or `32`).
    pub bit_depth: u8,
    /// `true` when source uses wide-gamut primaries (`Display P3`, `Adobe RGB`, `ProPhoto`, `Rec.2020`, `DCI-P3`) or HDR.
    pub is_wide_gamut: bool,
    /// `true` when source carries HDR transfer/gain-map or super-white (`> 1.0`) scene-linear energy.
    pub is_hdr: bool,
    /// Row-major `Linear Rec.2020 (D65)` `[R, G, B]` float triples.
    pub pixels: Vec<[f32; 3]>,
}

#[cfg(feature = "png")]
fn srgb_u16_to_linear_lut() -> &'static [f32; U16_LUT_LEN] {
    static LUT: OnceLock<Box<[f32; U16_LUT_LEN]>> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = Vec::with_capacity(U16_LUT_LEN);
        for code in 0..U16_LUT_LEN {
            let norm = f32::from(u16::try_from(code).unwrap_or(u16::MAX)) * U16_INV;
            table.push(iec_61966_2_1_eotf(norm));
        }
        table
            .into_boxed_slice()
            .try_into()
            .unwrap_or_else(|_| unreachable!("U16_LUT_LEN == 65_536"))
    })
}

#[inline]
fn srgb_oetf_unit_simd(lin: f32x8) -> f32x8 {
    let clamped = lin.max(f32x8::ZERO).min(f32x8::ONE);
    let cut = f32x8::splat(SRGB_OETF_CUT);
    let linear_branch = clamped * f32x8::splat(SRGB_LINEAR_SLOPE);
    let safe = clamped.max(cut);
    let gamma_branch = f32x8::splat(SRGB_GAMMA_SCALE)
        * (safe.ln() * f32x8::splat(SRGB_INV_GAMMA_EXP)).exp()
        - f32x8::splat(SRGB_GAMMA_OFFSET);
    clamped
        .simd_le(cut)
        .select(linear_branch, gamma_branch)
        .max(f32x8::ZERO)
        .min(f32x8::ONE)
}

#[cfg(feature = "tiff")]
#[inline]
fn srgb_eotf_unit_simd(enc: f32x8) -> f32x8 {
    let clamped = enc.max(f32x8::ZERO).min(f32x8::ONE);
    let cut = f32x8::splat(SRGB_EOTF_CUT);
    let linear_branch = clamped * f32x8::splat(1.0 / SRGB_LINEAR_SLOPE);
    let base = ((clamped + f32x8::splat(SRGB_GAMMA_OFFSET)) * f32x8::splat(1.0 / SRGB_GAMMA_SCALE))
        .max(f32x8::splat(1.0e-7));
    let gamma_branch = (base.ln() * f32x8::splat(SRGB_GAMMA_EXP)).exp();
    clamped.simd_le(cut).select(linear_branch, gamma_branch)
}

#[inline]
fn mat3_mul_simd(m: &[[f32; 3]; 3], r: f32x8, g: f32x8, b: f32x8) -> (f32x8, f32x8, f32x8) {
    (
        f32x8::splat(m[0][0]) * r + f32x8::splat(m[0][1]) * g + f32x8::splat(m[0][2]) * b,
        f32x8::splat(m[1][0]) * r + f32x8::splat(m[1][1]) * g + f32x8::splat(m[1][2]) * b,
        f32x8::splat(m[2][0]) * r + f32x8::splat(m[2][1]) * g + f32x8::splat(m[2][2]) * b,
    )
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded f32 fits strictly in u16"
)]
fn quantize_linear_rec2020_chunk_simd(src: &[[f32; 3]], dst: &mut [u16], mat: &[[f32; 3]; 3]) {
    let (src_blocks, src_rem) = src.as_chunks::<SIMD_LANES>();
    let (dst_px, _) = dst.as_chunks_mut::<3>();
    let (dst_blocks, dst_rem) = dst_px.as_chunks_mut::<SIMD_LANES>();
    let scale = f32x8::splat(U16_MAX_F32);
    let half = f32x8::splat(ROUND_HALF);

    for (s_blk, d_blk) in src_blocks.iter().zip(dst_blocks.iter_mut()) {
        let vr = f32x8::from(s_blk.map(|p| if p[0].is_finite() { p[0] } else { 0.0 }));
        let vg = f32x8::from(s_blk.map(|p| if p[1].is_finite() { p[1] } else { 0.0 }));
        let vb = f32x8::from(s_blk.map(|p| if p[2].is_finite() { p[2] } else { 0.0 }));
        let (or, og, ob) = mat3_mul_simd(mat, vr, vg, vb);
        let qr = (srgb_oetf_unit_simd(or) * scale + half).to_array();
        let qg = (srgb_oetf_unit_simd(og) * scale + half).to_array();
        let qb = (srgb_oetf_unit_simd(ob) * scale + half).to_array();
        for lane in 0..SIMD_LANES {
            d_blk[lane] = [qr[lane] as u16, qg[lane] as u16, qb[lane] as u16];
        }
    }
    for (&[r, g, b], out_px) in src_rem.iter().zip(dst_rem.iter_mut()) {
        let rc = if r.is_finite() { r } else { 0.0 };
        let gc = if g.is_finite() { g } else { 0.0 };
        let bc = if b.is_finite() { b } else { 0.0 };
        for (ch, row) in mat.iter().enumerate() {
            let lin = (row[0] * rc + row[1] * gc + row[2] * bc).clamp(0.0, 1.0);
            out_px[ch] = (iec_61966_2_1_oetf(lin) * U16_MAX_F32)
                .round()
                .clamp(0.0, U16_MAX_F32) as u16;
        }
    }
}

/// Quantizes `Linear Rec.2020 (D65)` pixels into full 16-bit (`0..=65535`) `sRGB` or `Display P3`
/// samples using `wide::f32x8` SIMD + `rayon` with zero 8-bit intermediate rounding.
#[must_use]
pub fn quantize_linear_rec2020_to_rgb16(
    linear_rec2020: &[[f32; 3]],
    color_space: OutputColorSpace,
) -> Vec<u16> {
    let mat = match color_space {
        OutputColorSpace::Srgb => &REC2020_TO_SRGB,
        OutputColorSpace::DisplayP3 => &REC2020_TO_DISPLAY_P3,
    };
    let mut out = vec![0_u16; linear_rec2020.len().saturating_mul(3)];
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if linear_rec2020.len() >= MIN_PARALLEL_TRANSFER_PIXELS {
        linear_rec2020
            .par_chunks(PARALLEL_TRANSFER_CHUNK_PIXELS)
            .zip(out.par_chunks_mut(PARALLEL_TRANSFER_CHUNK_PIXELS * 3))
            .for_each(|(s, d)| quantize_linear_rec2020_chunk_simd(s, d, mat));
        return out;
    }
    quantize_linear_rec2020_chunk_simd(linear_rec2020, &mut out, mat);
    out
}

/// Widens packed 8-bit `RGB8` bytes losslessly to 16-bit `RGB16` (`(b << 8) | b`).
#[must_use]
pub fn widen_rgb8_to_rgb16(rgb8: &[u8]) -> Vec<u16> {
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if rgb8.len() >= MIN_PARALLEL_TRANSFER_PIXELS * 3 {
        return rgb8
            .par_iter()
            .map(|&b| (u16::from(b) << 8) | u16::from(b))
            .collect();
    }
    rgb8.iter()
        .map(|&b| (u16::from(b) << 8) | u16::from(b))
        .collect()
}

#[inline]
fn mul3(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

#[cfg(feature = "png")]
fn finalize_png_with_metadata(
    raw_png: &[u8],
    color_space: OutputColorSpace,
    metadata: &PhotoMetadataPayloads<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    let default_icc = match color_space {
        OutputColorSpace::Srgb => SRGB_ICC_PROFILE,
        OutputColorSpace::DisplayP3 => DISPLAY_P3_ICC_PROFILE,
    };
    let icc = metadata
        .icc_profile
        .filter(|b| !b.is_empty())
        .unwrap_or(default_icc);
    let icc_name = match color_space {
        OutputColorSpace::Srgb => "sRGB IEC61966-2.1",
        OutputColorSpace::DisplayP3 => "Display P3",
    };
    let xmp_str = match metadata.xmp_packet.map(trim_trailing_nuls) {
        Some(bytes) if !bytes.is_empty() => Some(std::str::from_utf8(bytes).map_err(|err| {
            PhotoEncodeError::Png(format!("PNG XMP packet is not valid UTF-8: {err}"))
        })?),
        _ => None,
    };
    inject_png_ancillary_chunks(raw_png, icc_name, icc, metadata.exif_tiff, xmp_str)
}

/// Encodes an 8-bit `RGB8` PNG with embedded `iCCP` profile (`sRGB` or `Display P3`), optional
/// `eXIf` TIFF metadata, and optional `iTXt` Adobe XMP packet.
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] on invalid dimensions/buffer length or PNG encoder failure.
#[cfg(feature = "png")]
pub fn encode_rgb8_png(
    image: Rgb8Image<'_>,
    color_space: OutputColorSpace,
    metadata: &PhotoMetadataPayloads<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    image.validate()?;
    let mut raw_png = Vec::with_capacity(image.pixels.len() / 2 + 1024);
    {
        let mut enc = png::Encoder::new(&mut raw_png, image.width, image.height);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Balanced);
        let mut writer = enc
            .write_header()
            .map_err(|e| PhotoEncodeError::Png(format!("PNG8 header encode: {e}")))?;
        writer
            .write_image_data(image.pixels)
            .map_err(|e| PhotoEncodeError::Png(format!("PNG8 data encode: {e}")))?;
    }
    finalize_png_with_metadata(&raw_png, color_space, metadata)
}

/// Encodes a genuine 16-bit `RGB16` PNG with embedded `iCCP` profile (`sRGB` or `Display P3`),
/// optional `eXIf` TIFF metadata, and optional `iTXt` Adobe XMP packet.
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] on invalid dimensions/buffer length or PNG encoder failure.
#[cfg(feature = "png")]
pub fn encode_rgb16_png(
    image: Rgb16Image<'_>,
    color_space: OutputColorSpace,
    metadata: &PhotoMetadataPayloads<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    image.validate()?;
    let mut be_bytes = Vec::with_capacity(image.samples.len() * 2);
    for &s in image.samples {
        be_bytes.extend_from_slice(&s.to_be_bytes());
    }
    let mut raw_png = Vec::with_capacity(be_bytes.len() / 2 + 1024);
    {
        let mut enc = png::Encoder::new(&mut raw_png, image.width, image.height);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Sixteen);
        enc.set_compression(png::Compression::Balanced);
        let mut writer = enc
            .write_header()
            .map_err(|e| PhotoEncodeError::Png(format!("PNG16 header encode: {e}")))?;
        writer
            .write_image_data(&be_bytes)
            .map_err(|e| PhotoEncodeError::Png(format!("PNG16 data encode: {e}")))?;
    }
    finalize_png_with_metadata(&raw_png, color_space, metadata)
}

fn extract_png_cicp(png_bytes: &[u8]) -> Option<[u8; 4]> {
    if !png_bytes.starts_with(&PNG_MAGIC) {
        return None;
    }
    let mut cur = PNG_MAGIC.len();
    while cur.saturating_add(12) <= png_bytes.len() {
        let len = u32::from_be_bytes([
            png_bytes[cur],
            png_bytes[cur + 1],
            png_bytes[cur + 2],
            png_bytes[cur + 3],
        ]) as usize;
        let ctype = &png_bytes[cur + 4..cur + 8];
        let data_end = cur.checked_add(8)?.checked_add(len)?;
        let chunk_end = data_end.checked_add(4)?;
        if chunk_end > png_bytes.len() {
            break;
        }
        if ctype == b"cICP" && len == 4 {
            let d = &png_bytes[cur + 8..data_end];
            return Some([d[0], d[1], d[2], d[3]]);
        }
        if ctype == b"IDAT" || ctype == b"IEND" {
            break;
        }
        cur = chunk_end;
    }
    None
}

fn decode_pq_scalar(e: f32) -> f32 {
    const INV_M2: f32 = 32.0 / 2523.0;
    const INV_M1: f32 = 16_384.0 / 2610.0;
    const C1: f32 = 3424.0 / 4096.0;
    const C2: f32 = 2413.0 / 128.0;
    const C3: f32 = 2392.0 / 128.0;
    let ep = e.clamp(0.0, 1.0).powf(INV_M2);
    let num = (ep - C1).max(0.0);
    let den = (C2 - C3 * ep).max(1.0e-6);
    ((num / den).powf(INV_M1) * (10_000.0 / 203.0)).min(MAX_SCENE_HDR_IMPORT_LINEAR)
}

fn decode_hlg_ootf_triplet(enc: [f32; 3], luma_w: [f32; 3]) -> [f32; 3] {
    let inv_oetf = |v: f32| {
        let x = v.clamp(0.0, 1.0);
        if x <= 0.5 {
            (x * x) / 3.0
        } else {
            (((x - 0.559_910_7) / 0.178_832_77).exp() + 0.284_668_92) / 12.0
        }
    };
    let scene = enc.map(inv_oetf);
    let ys = (luma_w[0] * scene[0] + luma_w[1] * scene[1] + luma_w[2] * scene[2]).max(0.0);
    if ys <= 0.0 {
        return [0.0; 3];
    }
    let gain = ys.powf(HLG_REF_GAMMA - 1.0) * HLG_WHITE_NORM_INV;
    scene.map(|c| (c * gain).min(MAX_SCENE_HDR_IMPORT_LINEAR))
}

fn apply_cicp_rgba_to_rec2020(
    rgba_norm: &[[f32; 4]],
    cicp: [u8; 4],
) -> (Vec<[f32; 3]>, bool, bool) {
    let [prim, trc, _, _] = cicp;
    let is_hdr = matches!(trc, CICP_TRANSFER_PQ | CICP_TRANSFER_HLG);
    let is_wide = is_hdr || matches!(prim, CICP_PRIMARIES_BT2020 | CICP_PRIMARIES_P3_D65);
    let luma_w = match prim {
        CICP_PRIMARIES_BT2020 => [0.2627, 0.6780, 0.0593],
        CICP_PRIMARIES_P3_D65 => [0.228_97, 0.691_74, 0.079_29],
        _ => [0.2126, 0.7152, 0.0722],
    };
    let pixels = rgba_norm
        .iter()
        .map(|&[r, g, b, a]| {
            let alpha = a.clamp(0.0, 1.0);
            let lin = match trc {
                CICP_TRANSFER_LINEAR => {
                    [r, g, b].map(|c| c.clamp(0.0, MAX_SCENE_HDR_IMPORT_LINEAR))
                }
                CICP_TRANSFER_PQ => [r, g, b].map(decode_pq_scalar),
                CICP_TRANSFER_HLG => decode_hlg_ootf_triplet([r, g, b], luma_w),
                _ => [r, g, b].map(iec_61966_2_1_eotf),
            };
            // Premultiply straight alpha in linear light (never gamma-encoded space).
            let premul = lin.map(|c| c * alpha);
            match prim {
                CICP_PRIMARIES_BT2020 => premul,
                CICP_PRIMARIES_P3_D65 => mul3(&DISPLAY_P3_TO_REC2020, premul),
                _ => mul3(&SRGB_TO_REC2020, premul),
            }
        })
        .collect();
    (pixels, is_wide, is_hdr)
}

fn unpack_png_rows_to_rgba16(
    buf: &[u8],
    color: png::ColorType,
    depth: png::BitDepth,
    px_count: usize,
) -> Result<(Vec<u16>, Vec<f32>, bool), PhotoEncodeError> {
    let mut rgb16 = Vec::with_capacity(px_count * 3);
    let mut alphas = Vec::with_capacity(px_count);
    let mut has_alpha = false;
    match (color, depth) {
        (png::ColorType::Rgb, png::BitDepth::Sixteen) => {
            for c in buf.as_chunks::<6>().0.iter().take(px_count) {
                rgb16.push(u16::from_be_bytes([c[0], c[1]]));
                rgb16.push(u16::from_be_bytes([c[2], c[3]]));
                rgb16.push(u16::from_be_bytes([c[4], c[5]]));
            }
        }
        (png::ColorType::Rgba, png::BitDepth::Sixteen) => {
            has_alpha = true;
            for c in buf.as_chunks::<8>().0.iter().take(px_count) {
                rgb16.push(u16::from_be_bytes([c[0], c[1]]));
                rgb16.push(u16::from_be_bytes([c[2], c[3]]));
                rgb16.push(u16::from_be_bytes([c[4], c[5]]));
                alphas.push(f32::from(u16::from_be_bytes([c[6], c[7]])) * U16_INV);
            }
        }
        (png::ColorType::Grayscale, png::BitDepth::Sixteen) => {
            for c in buf.as_chunks::<2>().0.iter().take(px_count) {
                let v = u16::from_be_bytes([c[0], c[1]]);
                rgb16.extend_from_slice(&[v, v, v]);
            }
        }
        (png::ColorType::GrayscaleAlpha, png::BitDepth::Sixteen) => {
            has_alpha = true;
            for c in buf.as_chunks::<4>().0.iter().take(px_count) {
                let v = u16::from_be_bytes([c[0], c[1]]);
                rgb16.extend_from_slice(&[v, v, v]);
                alphas.push(f32::from(u16::from_be_bytes([c[2], c[3]])) * U16_INV);
            }
        }
        (png::ColorType::Rgb, _) => {
            for &[r, g, b] in buf.as_chunks::<3>().0.iter().take(px_count) {
                rgb16.extend_from_slice(&[
                    (u16::from(r) << 8) | u16::from(r),
                    (u16::from(g) << 8) | u16::from(g),
                    (u16::from(b) << 8) | u16::from(b),
                ]);
            }
        }
        (png::ColorType::Rgba, _) => {
            has_alpha = true;
            for &[r, g, b, a] in buf.as_chunks::<4>().0.iter().take(px_count) {
                rgb16.extend_from_slice(&[
                    (u16::from(r) << 8) | u16::from(r),
                    (u16::from(g) << 8) | u16::from(g),
                    (u16::from(b) << 8) | u16::from(b),
                ]);
                alphas.push(f32::from(a) * U8_INV);
            }
        }
        (png::ColorType::Grayscale, _) => {
            for &g in buf.iter().take(px_count) {
                let w = (u16::from(g) << 8) | u16::from(g);
                rgb16.extend_from_slice(&[w, w, w]);
            }
        }
        (png::ColorType::GrayscaleAlpha, _) => {
            has_alpha = true;
            for &[g, a] in buf.as_chunks::<2>().0.iter().take(px_count) {
                let w = (u16::from(g) << 8) | u16::from(g);
                rgb16.extend_from_slice(&[w, w, w]);
                alphas.push(f32::from(a) * U8_INV);
            }
        }
        (png::ColorType::Indexed, _) => {
            return Err(PhotoEncodeError::Png(
                "unexpected unexpanded Indexed PNG output".to_owned(),
            ));
        }
    }
    if rgb16.len() != px_count * 3 {
        return Err(PhotoEncodeError::Png(
            "truncated PNG pixel payload".to_owned(),
        ));
    }
    Ok((rgb16, alphas, has_alpha))
}

#[cfg(feature = "png")]
fn decode_srgb_rgb16_chunk_to_rec2020_simd(
    src_px: &[[u16; 3]],
    dst: &mut [[f32; 3]],
    lut: &[f32; U16_LUT_LEN],
) {
    let (s_blocks, s_rem) = src_px.as_chunks::<SIMD_LANES>();
    let (d_blocks, d_rem) = dst.as_chunks_mut::<SIMD_LANES>();
    for (sb, db) in s_blocks.iter().zip(d_blocks.iter_mut()) {
        let vr = f32x8::from(sb.map(|p| lut[usize::from(p[0])]));
        let vg = f32x8::from(sb.map(|p| lut[usize::from(p[1])]));
        let vb = f32x8::from(sb.map(|p| lut[usize::from(p[2])]));
        let (or, og, ob) = mat3_mul_simd(&SRGB_TO_REC2020, vr, vg, vb);
        let (ar, ag, ab) = (or.to_array(), og.to_array(), ob.to_array());
        for lane in 0..SIMD_LANES {
            db[lane] = [ar[lane], ag[lane], ab[lane]];
        }
    }
    for (&[r, g, b], out) in s_rem.iter().zip(d_rem.iter_mut()) {
        *out = mul3(
            &SRGB_TO_REC2020,
            [
                lut[usize::from(r)],
                lut[usize::from(g)],
                lut[usize::from(b)],
            ],
        );
    }
}

#[cfg(feature = "png")]
fn decode_srgb_rgb16_to_linear_rec2020_simd(rgb16: &[u16]) -> Vec<[f32; 3]> {
    let src_px = rgb16.as_chunks::<3>().0;
    let lut = srgb_u16_to_linear_lut();
    let mut out = vec![[0.0_f32; 3]; src_px.len()];
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if src_px.len() >= MIN_PARALLEL_TRANSFER_PIXELS {
        src_px
            .par_chunks(PARALLEL_TRANSFER_CHUNK_PIXELS)
            .zip(out.par_chunks_mut(PARALLEL_TRANSFER_CHUNK_PIXELS))
            .for_each(|(s, d)| decode_srgb_rgb16_chunk_to_rec2020_simd(s, d, lut));
        return out;
    }
    decode_srgb_rgb16_chunk_to_rec2020_simd(src_px, &mut out, lut);
    out
}

#[cfg(feature = "png")]
fn validate_and_alloc_png_output(
    hdr_w: u32,
    hdr_h: u32,
    output_buffer_size: Option<usize>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    if hdr_w == 0 || hdr_h == 0 {
        return Err(PhotoEncodeError::Png(
            "PNG image has zero dimensions".to_owned(),
        ));
    }
    if hdr_w > MAX_PNG_DIMENSION || hdr_h > MAX_PNG_DIMENSION {
        return Err(PhotoEncodeError::DimensionsTooLarge {
            width: hdr_w,
            height: hdr_h,
        });
    }
    let hdr_pixels = (hdr_w as usize)
        .checked_mul(hdr_h as usize)
        .filter(|&px| px <= MAX_PNG_PIXELS)
        .ok_or(PhotoEncodeError::DimensionsTooLarge {
            width: hdr_w,
            height: hdr_h,
        })?;
    let buf_len = output_buffer_size
        .ok_or_else(|| PhotoEncodeError::Png("PNG output buffer size overflow".to_owned()))?;
    if buf_len > MAX_PNG_DECODED_BYTES {
        return Err(PhotoEncodeError::Png(format!(
            "PNG decoded buffer size {buf_len} exceeds limit {MAX_PNG_DECODED_BYTES} ({hdr_pixels} px)"
        )));
    }
    let mut buf = Vec::new();
    buf.try_reserve_exact(buf_len).map_err(|err| {
        PhotoEncodeError::Png(format!("PNG output allocation failed ({buf_len} B): {err}"))
    })?;
    buf.resize(buf_len, 0);
    Ok(buf)
}

/// Decodes an 8-bit or 16-bit PNG directly into full-precision `Linear Rec.2020 (D65)`, honoring
/// `PNGv3` `cICP` (`PQ`/`HLG`/`BT.2020`/`Display P3`), `iCCP` ICC v2/v4 profiles (`moxcms`), and
/// strictly linear-light straight-alpha premultiplication.
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] if `png_bytes` is malformed, ICC conversion fails, or allocation
/// limits are exceeded.
#[cfg(feature = "png")]
pub fn decode_png_to_linear_rec2020(
    png_bytes: &[u8],
) -> Result<DecodedLinearImage, PhotoEncodeError> {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16.complement(),
    );
    let mut reader = decoder
        .read_info()
        .map_err(|e| PhotoEncodeError::Png(format!("PNG header decode failed: {e}")))?;
    let (hdr_w, hdr_h) = (reader.info().width, reader.info().height);
    let mut buf = validate_and_alloc_png_output(hdr_w, hdr_h, reader.output_buffer_size())?;
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| PhotoEncodeError::Png(format!("PNG frame decode failed: {e}")))?;
    let (width, height) = (info.width, info.height);
    if width > MAX_PNG_DIMENSION || height > MAX_PNG_DIMENSION {
        return Err(PhotoEncodeError::DimensionsTooLarge { width, height });
    }
    let px_count = (width as usize)
        .checked_mul(height as usize)
        .filter(|&px| px <= MAX_PNG_PIXELS)
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    let bit_depth = if info.bit_depth == png::BitDepth::Sixteen {
        16
    } else {
        8
    };
    let (rgb16, alphas, has_alpha) = unpack_png_rows_to_rgba16(
        &buf[..info.buffer_size()],
        info.color_type,
        info.bit_depth,
        px_count,
    )?;
    drop(buf);

    if let Some(cicp) = extract_png_cicp(png_bytes) {
        let rgba_norm: Vec<[f32; 4]> = rgb16
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .map(|(i, &[r, g, b])| {
                let a = if has_alpha { alphas[i] } else { 1.0 };
                [
                    f32::from(r) * U16_INV,
                    f32::from(g) * U16_INV,
                    f32::from(b) * U16_INV,
                    a,
                ]
            })
            .collect();
        drop(rgb16);
        let (pixels, is_wide_gamut, is_hdr) = apply_cicp_rgba_to_rec2020(&rgba_norm, cicp);
        drop(rgba_norm);
        return Ok(DecodedLinearImage {
            width,
            height,
            bit_depth,
            is_wide_gamut,
            is_hdr,
            pixels,
        });
    }

    let (mut pixels, is_wide_gamut) = if let Some((_, icc)) = extract_png_icc_profile(png_bytes) {
        let (lin, space) = transform_icc_rgb16_to_linear_rec2020(&rgb16, &icc)?;
        (lin, space.is_wide_gamut())
    } else {
        (decode_srgb_rgb16_to_linear_rec2020_simd(&rgb16), false)
    };
    drop(rgb16);

    // Premultiply straight alpha strictly in linear Rec.2020 after inverse EOTF + ICC CMM.
    if has_alpha {
        for (px, &a) in pixels.iter_mut().zip(&alphas) {
            let ac = a.clamp(0.0, 1.0);
            *px = [px[0] * ac, px[1] * ac, px[2] * ac];
        }
    }
    let is_hdr = pixels
        .iter()
        .any(|p| p[0] > 1.001 || p[1] > 1.001 || p[2] > 1.001);
    Ok(DecodedLinearImage {
        width,
        height,
        bit_depth,
        is_wide_gamut,
        is_hdr,
        pixels,
    })
}

/// Encodes a genuine 16-bit lossless Deflate `RGB16` TIFF with embedded `InterColorProfile`
/// (`0x8773`) ICC profile and optional `XMP` (`0x02BC`) packet.
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] on invalid dimensions/buffer length or TIFF encoder failure.
#[cfg(feature = "tiff")]
pub fn encode_rgb16_tiff(
    image: Rgb16Image<'_>,
    color_space: OutputColorSpace,
    metadata: &PhotoMetadataPayloads<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    use tiff::encoder::{Compression, DeflateLevel, TiffEncoder, colortype::RGB16};
    use tiff::tags::Tag;

    image.validate()?;
    let default_icc = match color_space {
        OutputColorSpace::Srgb => SRGB_ICC_PROFILE,
        OutputColorSpace::DisplayP3 => DISPLAY_P3_ICC_PROFILE,
    };
    let icc = metadata
        .icc_profile
        .filter(|b| !b.is_empty())
        .unwrap_or(default_icc);
    let mut cursor = Cursor::new(Vec::with_capacity(image.samples.len() * 2 + 1024));
    {
        let mut encoder = TiffEncoder::new(&mut cursor)
            .map_err(|e| PhotoEncodeError::Tiff(format!("TIFF16 init: {e}")))?
            .with_compression(Compression::Deflate(DeflateLevel::Balanced));
        let mut img_enc = encoder
            .new_image::<RGB16>(image.width, image.height)
            .map_err(|e| PhotoEncodeError::Tiff(format!("TIFF16 IFD init: {e}")))?;
        if !icc.is_empty() {
            img_enc
                .encoder()
                .write_tag(Tag::Unknown(TIFF_TAG_ICC_PROFILE), icc)
                .map_err(|e| PhotoEncodeError::Tiff(format!("TIFF16 ICC tag: {e}")))?;
        }
        if let Some(xmp) = metadata
            .xmp_packet
            .map(trim_trailing_nuls)
            .filter(|b| !b.is_empty())
        {
            img_enc
                .encoder()
                .write_tag(Tag::Unknown(TIFF_TAG_XMP), xmp)
                .map_err(|e| PhotoEncodeError::Tiff(format!("TIFF16 XMP tag: {e}")))?;
        }
        img_enc
            .write_data(image.samples)
            .map_err(|e| PhotoEncodeError::Tiff(format!("TIFF16 pixel encode: {e}")))?;
    }
    let raw_tiff = cursor.into_inner();
    if let Some(exif) = metadata.exif_tiff.filter(|b| !b.is_empty()) {
        crate::tiff_exif::merge_exif_tiff_into_tiff(raw_tiff, exif)
    } else {
        Ok(raw_tiff)
    }
}

#[cfg(feature = "tiff")]
fn cached_linear_rec2020_icc() -> &'static [u8] {
    static ICC: OnceLock<Vec<u8>> = OnceLock::new();
    ICC.get_or_init(build_linear_rec2020_icc_v4)
}

/// Encodes an unbounded `Linear Rec.2020 (D65)` IEEE-754 32-bit floating-point 3-channel RGB TIFF
/// (`SampleFormat = 3` / `IEEEFP`, `BitsPerSample = [32, 32, 32]`, lossless Deflate) preserving
/// super-white HDR values (`> 1.0`) without `[0, 1]` clamping. Embeds a `Linear Rec.2020` ICC v4
/// profile (`0x8773`) by default unless `metadata.icc_profile` overrides it, plus optional XMP
/// (`0x02BC`). Non-finite (`NaN`/`Inf`) samples are sanitized to `0.0`.
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] on zero/overflow dimensions, buffer length mismatch, or TIFF
/// encoder failure.
#[cfg(feature = "tiff")]
pub fn encode_linear_rec2020_tiff_f32(
    linear_rec2020: &[[f32; 3]],
    width: u32,
    height: u32,
    metadata: &PhotoMetadataPayloads<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    use tiff::encoder::{Compression, DeflateLevel, TiffEncoder, colortype::RGB32Float};
    use tiff::tags::Tag;

    if width == 0 || height == 0 {
        return Err(PhotoEncodeError::BufferMismatch {
            width,
            height,
            expected: 1,
            actual: linear_rec2020.len(),
        });
    }
    let expected_px = (width as usize)
        .checked_mul(height as usize)
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    if linear_rec2020.len() != expected_px {
        return Err(PhotoEncodeError::BufferMismatch {
            width,
            height,
            expected: expected_px,
            actual: linear_rec2020.len(),
        });
    }
    let flat_len = expected_px
        .checked_mul(3)
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    let mut flat = Vec::with_capacity(flat_len);
    for &[r, g, b] in linear_rec2020 {
        flat.push(if r.is_finite() { r } else { 0.0 });
        flat.push(if g.is_finite() { g } else { 0.0 });
        flat.push(if b.is_finite() { b } else { 0.0 });
    }
    let icc = match metadata.icc_profile.filter(|b| !b.is_empty()) {
        Some(custom) => custom,
        None => cached_linear_rec2020_icc(),
    };
    let mut cursor = Cursor::new(Vec::with_capacity(flat.len() * 4 + 1024));
    {
        let mut encoder = TiffEncoder::new(&mut cursor)
            .map_err(|e| PhotoEncodeError::Tiff(format!("TIFF32F init: {e}")))?
            .with_compression(Compression::Deflate(DeflateLevel::Balanced));
        let mut img_enc = encoder
            .new_image::<RGB32Float>(width, height)
            .map_err(|e| PhotoEncodeError::Tiff(format!("TIFF32F IFD init: {e}")))?;
        if !icc.is_empty() {
            img_enc
                .encoder()
                .write_tag(Tag::Unknown(TIFF_TAG_ICC_PROFILE), icc)
                .map_err(|e| PhotoEncodeError::Tiff(format!("TIFF32F ICC tag: {e}")))?;
        }
        if let Some(xmp) = metadata
            .xmp_packet
            .map(trim_trailing_nuls)
            .filter(|b| !b.is_empty())
        {
            img_enc
                .encoder()
                .write_tag(Tag::Unknown(TIFF_TAG_XMP), xmp)
                .map_err(|e| PhotoEncodeError::Tiff(format!("TIFF32F XMP tag: {e}")))?;
        }
        img_enc
            .write_data(&flat)
            .map_err(|e| PhotoEncodeError::Tiff(format!("TIFF32F pixel encode: {e}")))?;
    }
    let raw_tiff = cursor.into_inner();
    if let Some(exif) = metadata.exif_tiff.filter(|b| !b.is_empty()) {
        crate::tiff_exif::merge_exif_tiff_into_tiff(raw_tiff, exif)
    } else {
        Ok(raw_tiff)
    }
}

fn expand_channels_to_rgb_and_alpha<T: Copy>(
    src: &[T],
    color_type: tiff::ColorType,
    px_count: usize,
    to_f32: impl Fn(T) -> f32,
) -> Result<(Vec<f32>, Vec<f32>, bool), PhotoEncodeError> {
    let mut rgb = Vec::with_capacity(px_count * 3);
    let mut alpha = Vec::with_capacity(px_count);
    let mut has_alpha = false;
    match color_type {
        tiff::ColorType::RGB(_) => {
            for &[r, g, b] in src.as_chunks::<3>().0.iter().take(px_count) {
                rgb.extend_from_slice(&[to_f32(r), to_f32(g), to_f32(b)]);
            }
        }
        tiff::ColorType::RGBA(_) => {
            has_alpha = true;
            for &[r, g, b, a] in src.as_chunks::<4>().0.iter().take(px_count) {
                rgb.extend_from_slice(&[to_f32(r), to_f32(g), to_f32(b)]);
                alpha.push(to_f32(a));
            }
        }
        tiff::ColorType::Gray(_) => {
            for &g in src.iter().take(px_count) {
                let v = to_f32(g);
                rgb.extend_from_slice(&[v, v, v]);
            }
        }
        tiff::ColorType::GrayA(_) => {
            has_alpha = true;
            for &[g, a] in src.as_chunks::<2>().0.iter().take(px_count) {
                let v = to_f32(g);
                rgb.extend_from_slice(&[v, v, v]);
                alpha.push(to_f32(a));
            }
        }
        other => {
            return Err(PhotoEncodeError::Tiff(format!(
                "unsupported TIFF color type: {other:?}"
            )));
        }
    }
    if rgb.len() != px_count * 3 {
        return Err(PhotoEncodeError::Tiff(
            "truncated TIFF sample buffer".to_owned(),
        ));
    }
    Ok((rgb, alpha, has_alpha))
}

#[cfg(feature = "tiff")]
struct UnpackedTiffSamples {
    rgb_f32: Vec<f32>,
    alphas: Vec<f32>,
    has_alpha: bool,
    bit_depth: u8,
    is_linear_float: bool,
}

#[cfg(feature = "tiff")]
fn unpack_tiff_decoding_result(
    image_data: tiff::decoder::DecodingResult,
    color_type: tiff::ColorType,
    px_count: usize,
) -> Result<UnpackedTiffSamples, PhotoEncodeError> {
    use tiff::decoder::DecodingResult;

    let (rgb_f32, alphas, has_alpha, bit_depth, is_linear_float) = match image_data {
        DecodingResult::U8(v) => {
            let (r, a, ha) = expand_channels_to_rgb_and_alpha(&v, color_type, px_count, |x| {
                f32::from(x) * U8_INV
            })?;
            (r, a, ha, 8_u8, false)
        }
        DecodingResult::U16(v) => {
            let (r, a, ha) = expand_channels_to_rgb_and_alpha(&v, color_type, px_count, |x| {
                f32::from(x) * U16_INV
            })?;
            (r, a, ha, 16_u8, false)
        }
        DecodingResult::F32(v) => {
            let (r, a, ha) = expand_channels_to_rgb_and_alpha(&v, color_type, px_count, |x| {
                if x.is_finite() {
                    x.clamp(0.0, MAX_SCENE_HDR_IMPORT_LINEAR)
                } else {
                    0.0
                }
            })?;
            (r, a, ha, 32_u8, true)
        }
        DecodingResult::F64(v) => {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "clamped [0, 64] f64 fits f32"
            )]
            let (r, a, ha) = expand_channels_to_rgb_and_alpha(&v, color_type, px_count, |x| {
                if x.is_finite() {
                    x.clamp(0.0, f64::from(MAX_SCENE_HDR_IMPORT_LINEAR)) as f32
                } else {
                    0.0
                }
            })?;
            (r, a, ha, 32_u8, true)
        }
        other => {
            return Err(PhotoEncodeError::Tiff(format!(
                "unsupported TIFF sample format: {other:?}"
            )));
        }
    };
    Ok(UnpackedTiffSamples {
        rgb_f32,
        alphas,
        has_alpha,
        bit_depth,
        is_linear_float,
    })
}

#[cfg(feature = "tiff")]
fn decode_unprofiled_tiff_rgb_f32_chunk_simd(
    src: &[[f32; 3]],
    dst: &mut [[f32; 3]],
    is_linear_float: bool,
) {
    let (s_blocks, s_rem) = src.as_chunks::<SIMD_LANES>();
    let (d_blocks, d_rem) = dst.as_chunks_mut::<SIMD_LANES>();
    let max_hdr = f32x8::splat(MAX_SCENE_HDR_IMPORT_LINEAR);
    for (sb, db) in s_blocks.iter().zip(d_blocks.iter_mut()) {
        let mut vr = f32x8::from(sb.map(|p| p[0]));
        let mut vg = f32x8::from(sb.map(|p| p[1]));
        let mut vb = f32x8::from(sb.map(|p| p[2]));
        if !is_linear_float {
            vr = srgb_eotf_unit_simd(vr);
            vg = srgb_eotf_unit_simd(vg);
            vb = srgb_eotf_unit_simd(vb);
        }
        let (mut or, mut og, mut ob) = mat3_mul_simd(&SRGB_TO_REC2020, vr, vg, vb);
        if is_linear_float {
            or = or.max(f32x8::ZERO).min(max_hdr);
            og = og.max(f32x8::ZERO).min(max_hdr);
            ob = ob.max(f32x8::ZERO).min(max_hdr);
        }
        let (ar, ag, ab) = (or.to_array(), og.to_array(), ob.to_array());
        for lane in 0..SIMD_LANES {
            db[lane] = [ar[lane], ag[lane], ab[lane]];
        }
    }
    for (&s, out) in s_rem.iter().zip(d_rem.iter_mut()) {
        *out = if is_linear_float {
            mul3(&SRGB_TO_REC2020, s).map(|c| c.clamp(0.0, MAX_SCENE_HDR_IMPORT_LINEAR))
        } else {
            mul3(&SRGB_TO_REC2020, s.map(iec_61966_2_1_eotf))
        };
    }
}

#[cfg(feature = "tiff")]
fn decode_unprofiled_tiff_rgb_f32_to_rec2020_simd(
    rgb_f32: &[f32],
    is_linear_float: bool,
) -> Vec<[f32; 3]> {
    let src = rgb_f32.as_chunks::<3>().0;
    let mut out = vec![[0.0_f32; 3]; src.len()];
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if src.len() >= MIN_PARALLEL_TRANSFER_PIXELS {
        src.par_chunks(PARALLEL_TRANSFER_CHUNK_PIXELS)
            .zip(out.par_chunks_mut(PARALLEL_TRANSFER_CHUNK_PIXELS))
            .for_each(|(s, d)| decode_unprofiled_tiff_rgb_f32_chunk_simd(s, d, is_linear_float));
        return out;
    }
    decode_unprofiled_tiff_rgb_f32_chunk_simd(src, &mut out, is_linear_float);
    out
}

/// Decodes an 8-bit, 16-bit, or unbounded `f32`/`f64` HDR TIFF directly into `Linear Rec.2020 (D65)`
/// (`[0.0..=64.0]`), honoring embedded `0x8773` ICC v2/v4 profiles (`moxcms`) and strictly
/// linear-light straight-alpha premultiplication.
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] if `tiff_bytes` is malformed, ICC conversion fails, or an
/// unsupported non-RGB/Gray photometric is used.
#[cfg(feature = "tiff")]
pub fn decode_tiff_to_linear_rec2020(
    tiff_bytes: &[u8],
) -> Result<DecodedLinearImage, PhotoEncodeError> {
    use tiff::decoder::{Decoder, Limits};

    let mut limits = Limits::default();
    limits.decoding_buffer_size = MAX_TIFF_DECODED_BYTES;
    limits.intermediate_buffer_size = MAX_TIFF_DECODED_BYTES;
    limits.ifd_value_size = MAX_TIFF_DECODED_BYTES;
    let mut decoder = Decoder::new(Cursor::new(tiff_bytes))
        .map_err(|e| PhotoEncodeError::Tiff(format!("TIFF open failed: {e}")))?
        .with_limits(limits);
    let (width, height) = decoder
        .dimensions()
        .map_err(|e| PhotoEncodeError::Tiff(format!("TIFF dimensions failed: {e}")))?;
    if width == 0 || height == 0 {
        return Err(PhotoEncodeError::Tiff(
            "TIFF image has zero dimensions".to_owned(),
        ));
    }
    if width > MAX_TIFF_DIMENSION || height > MAX_TIFF_DIMENSION {
        return Err(PhotoEncodeError::DimensionsTooLarge { width, height });
    }
    let color_type = decoder
        .colortype()
        .map_err(|e| PhotoEncodeError::Tiff(format!("TIFF colortype failed: {e}")))?;
    let px_count = (width as usize)
        .checked_mul(height as usize)
        .filter(|&px| px <= MAX_TIFF_PIXELS)
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    let image_data = decoder
        .read_image()
        .map_err(|e| PhotoEncodeError::Tiff(format!("TIFF decode failed: {e}")))?;
    let UnpackedTiffSamples {
        rgb_f32,
        alphas,
        has_alpha,
        bit_depth,
        is_linear_float,
    } = unpack_tiff_decoding_result(image_data, color_type, px_count)?;

    let icc = extract_tiff_icc_profile(tiff_bytes);
    let (mut pixels, is_wide_gamut) = if let Some(ref icc_bytes) = icc {
        let (lin, space) = transform_icc_rgb_f32_to_linear_rec2020(&rgb_f32, icc_bytes)?;
        (lin, space.is_wide_gamut())
    } else {
        (
            decode_unprofiled_tiff_rgb_f32_to_rec2020_simd(&rgb_f32, is_linear_float),
            false,
        )
    };
    drop(rgb_f32);

    if has_alpha {
        for (px, &a) in pixels.iter_mut().zip(&alphas) {
            let ac = if a.is_finite() {
                a.clamp(0.0, 1.0)
            } else {
                0.0
            };
            *px = [px[0] * ac, px[1] * ac, px[2] * ac];
        }
    }
    let is_hdr = is_linear_float
        || pixels
            .iter()
            .any(|p| p[0] > 1.001 || p[1] > 1.001 || p[2] > 1.001);
    Ok(DecodedLinearImage {
        width,
        height,
        bit_depth,
        is_wide_gamut,
        is_hdr,
        pixels,
    })
}
