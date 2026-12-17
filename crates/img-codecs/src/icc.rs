//! Embedded `Display P3` ICC profile detection (JPEG `APP2`, PNG `iCCP`, WebP `ICCP`, raw ICC)
//! and `wide::f32x8` SIMD gamut transforms across `sRGB`, `Display P3`, and `Linear Rec.2020`.

#![forbid(unsafe_code)]

use std::{io::Read as _, sync::OnceLock};

use flate2::read::ZlibDecoder;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

const OETF_LUT_LEN: usize = 4_096;
const OETF_LUT_MAX_IDX_F32: f32 = 4_095.0;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_ICC_BLOCKS: usize = 2_048;

/// Row-major `3×3` matrix from linear `Display P3 (D65)` to linear `sRGB (D65)`.
pub const DISPLAY_P3_TO_SRGB: [[f32; 3]; 3] = [
    [1.224_940_2, -0.224_940_18, 0.0],
    [-0.042_056_95, 1.042_056_9, 0.0],
    [-0.019_637_55, -0.078_636_05, 1.098_273_6],
];

/// Row-major `3×3` matrix from linear `Display P3 (D65)` to linear `ITU-R BT.2020 (D65)`.
pub const DISPLAY_P3_TO_REC2020: [[f32; 3]; 3] = [
    [0.753_833_06, 0.198_597_37, 0.047_569_6],
    [0.045_743_85, 0.941_777_2, 0.012_478_93],
    [-0.001_210_34, 0.017_601_72, 0.983_608_6],
];

/// Row-major `3×3` matrix from linear `ITU-R BT.2020 (D65)` to linear `Display P3 (D65)`.
pub const REC2020_TO_DISPLAY_P3: [[f32; 3]; 3] = [
    [1.343_578_2, -0.282_179_68, -0.061_398_58],
    [-0.065_297_46, 1.075_787_9, -0.010_490_46],
    [0.002_821_79, -0.019_598_5, 1.016_776_7],
];

/// Row-major `3×3` matrix from linear `sRGB (D65)` to linear `ITU-R BT.2020 (D65)`.
pub const SRGB_TO_REC2020: [[f32; 3]; 3] = [
    [0.627_403_9, 0.329_283_04, 0.043_313_07],
    [0.069_097_29, 0.919_540_4, 0.011_362_32],
    [0.016_391_44, 0.088_013_31, 0.895_595_25],
];

const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const ICC_PROFILE_HEADER: &[u8; 12] = b"ICC_PROFILE\0";
const MAX_ICC_BYTES: usize = 4 * 1024 * 1024;
const P3_D50_XYZ: [[f32; 3]; 3] = [
    [0.515_12, 0.241_20, -0.001_05],
    [0.291_98, 0.692_25, 0.041_89],
    [0.157_10, 0.066_57, 0.784_07],
];

/// Detected `Display P3` transfer curve parameterization.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DisplayP3TransferCurve {
    /// Standard IEC 61966-2-1 piecewise `sRGB` transfer curve.
    SrgbPiecewise,
    /// Pure power-law gamma (`curv` count = 1, e.g. `2.2` or `2.6`).
    PureGamma(f32),
}

/// Encodes one linear `[0.0, 1.0]` channel with the IEC 61966-2-1 piecewise `sRGB` OETF.
#[inline]
#[must_use]
pub fn iec_61966_2_1_oetf(linear: f32) -> f32 {
    let c = linear.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        (c * 12.92).clamp(0.0, 1.0)
    } else {
        (1.055 * c.powf(1.0 / 2.4) - 0.055).clamp(0.0, 1.0)
    }
}

/// Decodes one nonlinear `[0.0, 1.0]` IEC 61966-2-1 channel to linear light.
#[inline]
#[must_use]
pub fn iec_61966_2_1_eotf(encoded: f32) -> f32 {
    let c = encoded.clamp(0.0, 1.0);
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Returns the cached 256-entry `u8` `sRGB -> linear` lookup table.
#[must_use]
pub fn srgb_u8_to_linear_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| iec_61966_2_1_eotf(f32::from(u8::try_from(i).unwrap_or(0)) / 255.0))
    })
}

/// Returns the cached 4096-entry O(1) `linear [0.0, 1.0] -> sRGB u8` lookup table.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "4096-entry LUT index fits losslessly in f32 and rounded [0, 255] fits in u8"
)]
pub fn srgb_linear_to_u8_lut_4096() -> &'static [u8; OETF_LUT_LEN] {
    static LUT: OnceLock<[u8; OETF_LUT_LEN]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            let lin = (i as f32) / OETF_LUT_MAX_IDX_F32;
            (iec_61966_2_1_oetf(lin) * 255.0).clamp(0.0, 255.0).round() as u8
        })
    })
}

/// Returns the cached 4096-entry `linear [0.0, 1.0] -> sRGB f32` lookup table for O(1) interpolated
/// OETF evaluation without per-pixel `powf(1.0 / 2.4)`.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "4096-entry LUT index fits losslessly in f32"
)]
pub fn srgb_linear_to_f32_lut_4096() -> &'static [f32; OETF_LUT_LEN] {
    static LUT: OnceLock<[f32; OETF_LUT_LEN]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| iec_61966_2_1_oetf((i as f32) / OETF_LUT_MAX_IDX_F32))
    })
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 4095.0] rounded f32 fits in usize LUT index"
)]
fn lin_to_u8_fast(lin: f32, oetf_lut: &[u8; OETF_LUT_LEN]) -> u8 {
    let clamped = lin.clamp(0.0, 1.0);
    if clamped <= 0.003_130_8 {
        return (clamped * 12.92 * 255.0).round() as u8;
    }
    let idx = (clamped * OETF_LUT_MAX_IDX_F32).round() as usize;
    oetf_lut[idx.min(OETF_LUT_LEN - 1)]
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "clamped [0.0, 4095.0] LUT index fits in usize and f32"
)]
fn lin_to_f32_oetf_fast(lin: f32, oetf_lut: &[f32; OETF_LUT_LEN]) -> f32 {
    let clamped = lin.clamp(0.0, 1.0);
    if clamped <= 0.003_130_8 {
        return (clamped * 12.92).clamp(0.0, 1.0);
    }
    let scaled = clamped * OETF_LUT_MAX_IDX_F32;
    let i0 = (scaled.floor() as usize).min(OETF_LUT_LEN - 2);
    let t = scaled - (i0 as f32);
    let a = oetf_lut[i0];
    let b = oetf_lut[i0 + 1];
    a + (b - a) * t
}

fn p3_lut(trc: DisplayP3TransferCurve) -> [f32; 256] {
    match trc {
        DisplayP3TransferCurve::SrgbPiecewise => *srgb_u8_to_linear_lut(),
        DisplayP3TransferCurve::PureGamma(g) => {
            let cg = g.clamp(1.0, 4.0);
            std::array::from_fn(|i| (f32::from(u8::try_from(i).unwrap_or(0)) / 255.0).powf(cg))
        }
    }
}

/// Detects whether `bytes` (raw ICC profile, JPEG `APP2`, PNG `iCCP`, or WebP `ICCP`) declares a
/// `Display P3` / Apple Wide Color gamut, returning its [`DisplayP3TransferCurve`].
#[must_use]
pub fn detect_embedded_display_p3_profile(bytes: &[u8]) -> Option<DisplayP3TransferCurve> {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        return classify_icc_profile_bytes(&extract_jpeg_icc_profile(bytes)?, None);
    }
    if bytes.starts_with(&PNG_MAGIC) {
        let (name, icc) = extract_png_icc_profile(bytes)?;
        return classify_icc_profile_bytes(&icc, Some(&name));
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return classify_icc_profile_bytes(&extract_webp_icc_profile(bytes)?, None);
    }
    classify_icc_profile_bytes(bytes, None)
}

fn apply_rgb8_matrix_in_place_simd(pixels: &mut [u8], in_lut: &[f32; 256], m: &[[f32; 3]; 3]) {
    let oetf_lut = srgb_linear_to_u8_lut_4096();
    let (blks, rem) = pixels.as_chunks_mut::<3>().0.as_chunks_mut::<8>();
    let run_block = |blk: &mut [[u8; 3]; 8]| {
        let (rp, gp, bp) = (
            f32x8::from(blk.map(|p| in_lut[usize::from(p[0])])),
            f32x8::from(blk.map(|p| in_lut[usize::from(p[1])])),
            f32x8::from(blk.map(|p| in_lut[usize::from(p[2])])),
        );
        let row = |k: usize| {
            (f32x8::splat(m[k][0]) * rp + f32x8::splat(m[k][1]) * gp + f32x8::splat(m[k][2]) * bp)
                .max(f32x8::ZERO)
                .min(f32x8::ONE)
                .to_array()
        };
        let (ra, ga, ba) = (row(0), row(1), row(2));
        for l in 0..8 {
            blk[l] = [
                lin_to_u8_fast(ra[l], oetf_lut),
                lin_to_u8_fast(ga[l], oetf_lut),
                lin_to_u8_fast(ba[l], oetf_lut),
            ];
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if blks.len() >= MIN_PARALLEL_ICC_BLOCKS {
        blks.par_iter_mut().for_each(run_block);
    } else {
        blks.iter_mut().for_each(run_block);
    }
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    blks.iter_mut().for_each(run_block);

    for px in rem {
        let [rp, gp, bp] = px.map(|c| in_lut[usize::from(c)]);
        *px = [0, 1, 2].map(|k| {
            lin_to_u8_fast(
                (m[k][0] * rp + m[k][1] * gp + m[k][2] * bp).clamp(0.0, 1.0),
                oetf_lut,
            )
        });
    }
}

/// Converts packed 8-bit `Display P3` pixels in place to `sRGB` via `wide::f32x8` SIMD + 4096-bin
/// O(1) OETF LUT (+ Rayon when enabled).
pub fn convert_display_p3_rgb8_to_srgb_in_place(pixels: &mut [u8], trc: DisplayP3TransferCurve) {
    let lut = p3_lut(trc);
    apply_rgb8_matrix_in_place_simd(pixels, &lut, &DISPLAY_P3_TO_SRGB);
}

/// Converts packed 8-bit `sRGB` pixels in place to `Display P3` via `wide::f32x8` SIMD + 4096-bin
/// O(1) OETF LUT (+ Rayon when enabled).
pub fn convert_srgb_rgb8_to_display_p3_in_place(pixels: &mut [u8]) {
    let lut = srgb_u8_to_linear_lut();
    let m: [[f32; 3]; 3] = std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            REC2020_TO_DISPLAY_P3[r][0] * SRGB_TO_REC2020[0][c]
                + REC2020_TO_DISPLAY_P3[r][1] * SRGB_TO_REC2020[1][c]
                + REC2020_TO_DISPLAY_P3[r][2] * SRGB_TO_REC2020[2][c]
        })
    });
    apply_rgb8_matrix_in_place_simd(pixels, lut, &m);
}

/// Decodes packed 8-bit `Display P3` pixels into unclipped `Linear Rec.2020 (D65)` via `f32x8` SIMD.
#[must_use]
pub fn decode_display_p3_rgb8_to_linear_rec2020(
    pixels: &[u8],
    trc: DisplayP3TransferCurve,
) -> Vec<[f32; 3]> {
    let lut = p3_lut(trc);
    let m = &DISPLAY_P3_TO_REC2020;
    let src = pixels.as_chunks::<3>().0;
    let mut out = vec![[0.0_f32; 3]; src.len()];
    let (sb, sr) = src.as_chunks::<8>();
    let (db, dr) = out.as_chunks_mut::<8>();
    let run_pair = |(d, s): (&mut [[f32; 3]; 8], &[[u8; 3]; 8])| {
        let (rp, gp, bp) = (
            f32x8::from(s.map(|p| lut[usize::from(p[0])])),
            f32x8::from(s.map(|p| lut[usize::from(p[1])])),
            f32x8::from(s.map(|p| lut[usize::from(p[2])])),
        );
        let row = |k: usize| {
            (f32x8::splat(m[k][0]) * rp + f32x8::splat(m[k][1]) * gp + f32x8::splat(m[k][2]) * bp)
                .max(f32x8::ZERO)
                .to_array()
        };
        let (ra, ga, ba) = (row(0), row(1), row(2));
        *d = std::array::from_fn(|l| [ra[l], ga[l], ba[l]]);
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if db.len() >= MIN_PARALLEL_ICC_BLOCKS {
        db.par_iter_mut().zip(sb.par_iter()).for_each(run_pair);
    } else {
        db.iter_mut().zip(sb.iter()).for_each(run_pair);
    }
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    db.iter_mut().zip(sb.iter()).for_each(run_pair);

    for (d, &s) in dr.iter_mut().zip(sr) {
        let [rp, gp, bp] = s.map(|c| lut[usize::from(c)]);
        *d = [0, 1, 2].map(|k| (m[k][0] * rp + m[k][1] * gp + m[k][2] * bp).max(0.0));
    }
    out
}

/// Decodes packed 8-bit `Display P3` pixels into IEC 61966-2-1 display-encoded `Rec.2020 (D65)`.
#[must_use]
pub fn decode_display_p3_rgb8_to_display_rec2020(
    pixels: &[u8],
    trc: DisplayP3TransferCurve,
) -> Vec<[f32; 3]> {
    let mut plane = decode_display_p3_rgb8_to_linear_rec2020(pixels, trc);
    let oetf_lut = srgb_linear_to_f32_lut_4096();
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if plane.len() >= MIN_PARALLEL_ICC_BLOCKS * 8 {
        plane
            .par_iter_mut()
            .for_each(|px| *px = px.map(|v| lin_to_f32_oetf_fast(v, oetf_lut)));
        return plane;
    }
    for px in &mut plane {
        *px = px.map(|v| lin_to_f32_oetf_fast(v, oetf_lut));
    }
    plane
}

/// Reassembles multi-chunk `APP2` `ICC_PROFILE` segments from a JPEG byte stream.
#[must_use]
pub fn extract_jpeg_icc_profile(jpeg_bytes: &[u8]) -> Option<Vec<u8>> {
    if !jpeg_bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut chunks: Vec<(u8, &[u8])> = Vec::new();
    let mut off = 2_usize;
    while off < jpeg_bytes.len() && jpeg_bytes[off] == 0xFF {
        let mut mp = off + 1;
        while mp < jpeg_bytes.len() && jpeg_bytes[mp] == 0xFF {
            mp += 1;
        }
        let &marker = jpeg_bytes.get(mp)?;
        if marker == 0x00 || marker == 0xDA || marker == 0xD9 {
            break;
        }
        let after = mp + 1;
        if marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            off = after;
            continue;
        }
        let len = usize::from(u16::from_be_bytes([
            *jpeg_bytes.get(after)?,
            *jpeg_bytes.get(after + 1)?,
        ]));
        if len < 2 {
            break;
        }
        let next = after.checked_add(len)?;
        let payload = jpeg_bytes.get(after + 2..next)?;
        if marker == 0xE2
            && let Some(rest) = payload.strip_prefix(ICC_PROFILE_HEADER)
            && rest.len() > 2
        {
            chunks.push((rest[0], &rest[2..]));
        }
        off = next;
    }
    if chunks.is_empty() {
        return None;
    }
    chunks.sort_by_key(|(s, _)| *s);
    let total: usize = chunks.iter().map(|(_, d)| d.len()).sum();
    if total == 0 || total > MAX_ICC_BYTES {
        return None;
    }
    let mut out = Vec::with_capacity(total);
    for (_, d) in chunks {
        out.extend_from_slice(d);
    }
    Some(out)
}

/// Extracts and zlib-inflates the `(profile_name, icc_bytes)` from a PNG `iCCP` chunk.
#[must_use]
pub fn extract_png_icc_profile(png_bytes: &[u8]) -> Option<(String, Vec<u8>)> {
    if !png_bytes.starts_with(&PNG_MAGIC) {
        return None;
    }
    let mut cur = PNG_MAGIC.len();
    while let Some(he) = cur.checked_add(8) {
        if he > png_bytes.len() {
            break;
        }
        let len = u32::from_be_bytes([
            png_bytes[cur],
            png_bytes[cur + 1],
            png_bytes[cur + 2],
            png_bytes[cur + 3],
        ]) as usize;
        let ctype = &png_bytes[cur + 4..he];
        let de = he.checked_add(len)?;
        let ce = de.checked_add(4)?;
        if ce > png_bytes.len() {
            break;
        }
        if ctype == b"iCCP" {
            let data = &png_bytes[he..de];
            let nul = data.iter().position(|&b| b == 0)?;
            if nul + 2 > data.len() || data[nul + 1] != 0 {
                return None;
            }
            let name = String::from_utf8_lossy(&data[..nul]).into_owned();
            let mut dec = Vec::new();
            let max_r = (MAX_ICC_BYTES as u64) + 1;
            if ZlibDecoder::new(&data[nul + 2..])
                .take(max_r)
                .read_to_end(&mut dec)
                .is_err()
                || dec.len() > MAX_ICC_BYTES
            {
                return None;
            }
            return Some((name, dec));
        }
        if ctype == b"IDAT" || ctype == b"IEND" {
            break;
        }
        cur = ce;
    }
    None
}

/// Extracts the raw ICC profile from a RIFF `WebP` `ICCP` chunk.
#[must_use]
pub fn extract_webp_icc_profile(webp_bytes: &[u8]) -> Option<Vec<u8>> {
    if webp_bytes.len() < 12 || &webp_bytes[..4] != b"RIFF" || &webp_bytes[8..12] != b"WEBP" {
        return None;
    }
    let decl = (u32::from_le_bytes([webp_bytes[4], webp_bytes[5], webp_bytes[6], webp_bytes[7]])
        as usize)
        .saturating_add(8);
    let end = webp_bytes.len().min(decl);
    let mut cur = 12_usize;
    while let Some(he) = cur.checked_add(8) {
        if he > end {
            break;
        }
        let len = u32::from_le_bytes([
            webp_bytes[cur + 4],
            webp_bytes[cur + 5],
            webp_bytes[cur + 6],
            webp_bytes[cur + 7],
        ]) as usize;
        let pe = he.checked_add(len)?;
        if pe > end {
            return None;
        }
        if &webp_bytes[cur..cur + 4] == b"ICCP" {
            return (1..=MAX_ICC_BYTES)
                .contains(&len)
                .then(|| webp_bytes[he..pe].to_vec());
        }
        cur = pe.saturating_add(len & 1);
    }
    None
}

pub(crate) fn read_be_u32(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off.checked_add(4)?)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

pub(crate) fn find_icc_tag(icc: &[u8], sig: [u8; 4]) -> Option<&[u8]> {
    if icc.len() < 132 || icc.get(36..40) != Some(b"acsp".as_slice()) {
        return None;
    }
    let count = read_be_u32(icc, 128)? as usize;
    let end = 132_usize.checked_add(count.checked_mul(12)?)?;
    if end > icc.len() {
        return None;
    }
    for i in 0..count {
        let r = 132 + i * 12;
        if icc[r..r + 4] == sig {
            let off = read_be_u32(icc, r + 4)? as usize;
            let sz = read_be_u32(icc, r + 8)? as usize;
            return icc.get(off..off.checked_add(sz)?);
        }
    }
    None
}

#[expect(
    clippy::cast_precision_loss,
    reason = "s15Fixed16Number in [-2, 2] fits f32"
)]
pub(crate) fn parse_xyz(t: &[u8]) -> Option<[f32; 3]> {
    if t.len() < 20 || &t[..4] != b"XYZ " {
        return None;
    }
    Some([8, 12, 16].map(|o| (read_be_u32(t, o).unwrap_or(0).cast_signed() as f32) / 65_536.0))
}

pub(crate) fn parse_desc(t: &[u8]) -> Option<String> {
    if t.len() < 12 {
        return None;
    }
    if &t[..4] == b"desc" {
        let len = read_be_u32(t, 8)? as usize;
        let raw = &t[12..12_usize.checked_add(len)?.min(t.len())];
        let stop = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        return Some(String::from_utf8_lossy(&raw[..stop]).into_owned());
    }
    if &t[..4] == b"mluc" && t.len() >= 28 {
        let rc = read_be_u32(t, 8)? as usize;
        let rs = read_be_u32(t, 12)? as usize;
        if rc == 0 || rs < 12 || t.len() < 16 + rs {
            return None;
        }
        let sl = read_be_u32(t, 20)? as usize;
        let so = read_be_u32(t, 24)? as usize;
        let u16s: Vec<u16> = t
            .get(so..so.checked_add(sl)?)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[h, l]| u16::from_be_bytes([h, l]))
            .take_while(|&u| u != 0)
            .collect();
        return Some(String::from_utf16_lossy(&u16s));
    }
    None
}

fn mentions_display_p3(label: &str) -> bool {
    let mut s = String::with_capacity(label.len());
    for ch in label.chars() {
        if ch.is_ascii_alphanumeric() {
            s.push(ch.to_ascii_lowercase());
        } else if matches!(ch, ' ' | '-' | '_') && !s.ends_with(' ') {
            s.push(' ');
        }
    }
    let c = s.trim();
    // Exclude theatrical DCI-P3 (SMPTE RP 431-2 D63 / gamma 2.6), which requires full ICC CMM
    // adaptation via `icc_cmm` rather than D65 Display P3 matrices.
    let is_theatrical_dci = c.contains("dci p3") || c.contains("dcip3") || c.contains("p3 dci");
    !c.contains("srgb")
        && !is_theatrical_dci
        && (c.contains("display p3")
            || c.contains("displayp3")
            || c.contains("apple wide color")
            || c.contains("p3 d65")
            || c == "p3")
}

/// Classifies raw ICC v2/v4 bytes as `Display P3 (D65)` via Bradford `D50` `XYZ` tags or description
/// (strictly excluding theatrical `DCI-P3` `D63` / `2.6` gamma profiles).
#[must_use]
pub fn classify_icc_profile_bytes(
    icc: &[u8],
    container_profile_name: Option<&str>,
) -> Option<DisplayP3TransferCurve> {
    const DCI_WHITE_XYZ: [f32; 3] = [0.894_59, 1.000_00, 0.954_42];
    let desc = find_icc_tag(icc, *b"desc").and_then(parse_desc);
    let desc_lower = desc.as_deref().unwrap_or("").to_ascii_lowercase();
    if desc_lower.contains("dci-p3")
        || desc_lower.contains("dci p3")
        || desc_lower.contains("dcip3")
    {
        return None;
    }
    if find_icc_tag(icc, *b"wtpt")
        .and_then(parse_xyz)
        .is_some_and(|w| (0..3).all(|i| (w[i] - DCI_WHITE_XYZ[i]).abs() <= 0.022))
    {
        return None;
    }
    let raw_gamma = find_icc_tag(icc, *b"rTRC")
        .filter(|t| t.len() >= 14 && &t[..4] == b"curv" && read_be_u32(t, 8) == Some(1))
        .map(|t| f32::from(u16::from_be_bytes([t[12], t[13]])) / 256.0)
        .filter(|g| (1.0..=4.0).contains(g));
    if raw_gamma.is_some_and(|g| (2.50..=2.70).contains(&g)) {
        return None;
    }
    let trc = raw_gamma.map_or(
        DisplayP3TransferCurve::SrgbPiecewise,
        DisplayP3TransferCurve::PureGamma,
    );
    let xyz_match = [*b"rXYZ", *b"gXYZ", *b"bXYZ"]
        .iter()
        .zip(&P3_D50_XYZ)
        .all(|(&sig, exp)| {
            find_icc_tag(icc, sig)
                .and_then(parse_xyz)
                .is_some_and(|got| (0..3).all(|i| (got[i] - exp[i]).abs() <= 0.018))
        });
    if xyz_match
        || desc.as_deref().is_some_and(mentions_display_p3)
        || container_profile_name.is_some_and(mentions_display_p3)
    {
        Some(trc)
    } else {
        None
    }
}
