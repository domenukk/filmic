//! Hardware-SIMD `WebP` encoding (`libwebp` on native, `image-webp` lossless `VP8L` on `wasm32`),
//! RIFF `VP8X` extended-container wrapping (`ICCP`, `EXIF`, `XMP `), and lossless zero-reencode
//! metadata inspection and replacement.

use crate::types::{
    PhotoEncodeError, PhotoMetadataPayloads, Rgb8Image, trim_trailing_nuls, validate_quality,
};

/// Maximum canvas edge permitted by the 14-bit `VP8`/`VP8L` bitstream header (`16,383` px).
pub const WEBP_MAX_DIMENSION: u32 = 16_383;
/// Quality threshold (`100`) at and above which WebP encodes losslessly (`VP8L`, 0-LSB fidelity).
pub const WEBP_LOSSLESS_QUALITY_THRESHOLD: u8 = 100;

const VP8X_FLAG_ICC: u8 = 0x20;
const VP8X_FLAG_ALPHA: u8 = 0x10;
const VP8X_FLAG_EXIF: u8 = 0x08;
const VP8X_FLAG_XMP: u8 = 0x04;
const MAX_U24_EDGE: u32 = 1 << 24;

/// Metadata payloads embedded into an extended RIFF `VP8X` WebP container.
#[derive(Debug, Clone, Copy, Default)]
pub struct WebpMetadata<'a> {
    /// Optional ICC color profile (`ICCP` chunk).
    pub icc_profile: Option<&'a [u8]>,
    /// Optional raw TIFF EXIF payload (`II*\0...` or `MM\0*...`, `EXIF` chunk).
    pub exif_tiff: Option<&'a [u8]>,
    /// Optional UTF-8 Adobe XMP XML packet (`XMP ` chunk).
    pub xmp: Option<&'a [u8]>,
}

#[cfg(not(target_arch = "wasm32"))]
mod webp_ffi {
    use std::mem::MaybeUninit;

    use libwebp_sys as sys;

    use crate::types::{
        CHROMA_444_MIN_QUALITY, MAX_ENCODE_QUALITY, MIN_ENCODE_QUALITY, PhotoEncodeError,
    };

    pub(super) fn encode_libwebp(
        pixels: &[u8],
        width: u32,
        height: u32,
        quality: u8,
    ) -> Result<Vec<u8>, PhotoEncodeError> {
        let wi = i32::try_from(width)
            .map_err(|_| PhotoEncodeError::Webp("WebP width overflows i32".to_owned()))?;
        let hi = i32::try_from(height)
            .map_err(|_| PhotoEncodeError::Webp("WebP height overflows i32".to_owned()))?;
        let stride = wi
            .checked_mul(3)
            .ok_or_else(|| PhotoEncodeError::Webp("WebP stride overflows i32".to_owned()))?;
        let abi = i32::try_from(sys::WEBP_ENCODER_ABI_VERSION)
            .map_err(|_| PhotoEncodeError::Webp("libwebp ABI overflow".to_owned()))?;
        let q = quality.clamp(MIN_ENCODE_QUALITY, MAX_ENCODE_QUALITY);
        let mut cfg = MaybeUninit::<sys::WebPConfig>::uninit();
        // SAFETY: `WebPConfigInitInternal` initializes `cfg` when it returns non-zero.
        let ok = unsafe {
            sys::WebPConfigInitInternal(
                cfg.as_mut_ptr(),
                sys::WebPPreset::WEBP_PRESET_PHOTO,
                f32::from(q),
                abi,
            )
        };
        if ok == 0 {
            return Err(PhotoEncodeError::Webp(
                "libwebp rejected encoder config".to_owned(),
            ));
        }
        // SAFETY: Initialized by `WebPConfigInitInternal` above.
        let mut cfg = unsafe { cfg.assume_init() };
        let archival = q >= CHROMA_444_MIN_QUALITY;
        cfg.method = if archival { 3 } else { 2 };
        cfg.use_sharp_yuv = i32::from(archival);
        cfg.segments = 4;
        cfg.thread_level = 1;
        cfg.sns_strength = 50;
        cfg.filter_strength = 30;
        cfg.preprocessing = 0;
        // SAFETY: `cfg` is a fully initialized `WebPConfig`.
        if unsafe { sys::WebPValidateConfig(&raw const cfg) } == 0 {
            return Err(PhotoEncodeError::Webp(
                "libwebp encoder config invalid".to_owned(),
            ));
        }

        let mut pic = MaybeUninit::<sys::WebPPicture>::uninit();
        // SAFETY: `WebPPictureInitInternal` initializes `pic` when it returns non-zero.
        if unsafe { sys::WebPPictureInitInternal(pic.as_mut_ptr(), abi) } == 0 {
            return Err(PhotoEncodeError::Webp(
                "libwebp picture init failed".to_owned(),
            ));
        }
        // SAFETY: Initialized above.
        let mut pic = unsafe { pic.assume_init() };
        pic.width = wi;
        pic.height = hi;
        pic.use_argb = cfg.use_sharp_yuv;

        let mut writer = MaybeUninit::<sys::WebPMemoryWriter>::uninit();
        // SAFETY: `WebPMemoryWriterInit` initializes all fields of `writer`.
        unsafe { sys::WebPMemoryWriterInit(writer.as_mut_ptr()) };
        // SAFETY: Initialized above.
        let mut writer = unsafe { writer.assume_init() };
        pic.writer = Some(sys::WebPMemoryWrite);
        pic.custom_ptr = (&raw mut writer).cast();

        // SAFETY: Caller verified `pixels.len() == width * height * 3 == hi * stride`.
        let imported = unsafe { sys::WebPPictureImportRGB(&raw mut pic, pixels.as_ptr(), stride) };
        // SAFETY: `cfg` is validated and `pic` owns imported planes and a live `writer`.
        let encoded =
            imported != 0 && unsafe { sys::WebPEncode(&raw const cfg, &raw mut pic) } != 0;
        let err = pic.error_code;
        let res = if encoded && !writer.mem.is_null() {
            // SAFETY: On success `writer` owns `writer.size` initialized bytes at `writer.mem`.
            Ok(unsafe { std::slice::from_raw_parts(writer.mem, writer.size) }.to_vec())
        } else {
            Err(PhotoEncodeError::Webp(format!(
                "libwebp encoding failed: {err:?}"
            )))
        };
        // SAFETY: Both structs were initialized above and are freed exactly once.
        unsafe {
            sys::WebPPictureFree(&raw mut pic);
            sys::WebPMemoryWriterClear(&raw mut writer);
        }
        res
    }
}

/// Encodes packed `RGB8` bytes as pure-Rust lossless `VP8L` WebP (with optional `VP8X` metadata).
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] if dimensions exceed `16,383`, buffer size mismatches, or
/// encoding fails.
pub fn encode_rgb8_webp_lossless(
    pixels: &[u8],
    width: u32,
    height: u32,
    metadata: WebpMetadata<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    validate_webp_input(pixels, width, height)?;
    let mut simple = Vec::with_capacity(pixels.len());
    image::codecs::webp::WebPEncoder::new_lossless(&mut simple)
        .encode(pixels, width, height, image::ExtendedColorType::Rgb8)
        .map_err(|e| PhotoEncodeError::Webp(format!("WebP lossless encoding failed: {e}")))?;
    wrap_webp_extended_container(&simple, width, height, metadata)
}

fn validate_webp_input(pixels: &[u8], width: u32, height: u32) -> Result<(), PhotoEncodeError> {
    if width == 0 || height == 0 {
        return Err(PhotoEncodeError::Webp(format!(
            "WebP dimensions {width}x{height} outside 1..={WEBP_MAX_DIMENSION}"
        )));
    }
    if width > WEBP_MAX_DIMENSION || height > WEBP_MAX_DIMENSION {
        return Err(PhotoEncodeError::DimensionsTooLarge { width, height });
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(3))
        .ok_or(PhotoEncodeError::DimensionsTooLarge { width, height })?;
    if expected != pixels.len() {
        return Err(PhotoEncodeError::BufferMismatch {
            width,
            height,
            expected,
            actual: pixels.len(),
        });
    }
    Ok(())
}

/// Encodes packed `RGB8` pixels as WebP at `quality` (`1..=99` lossy `libwebp` VP8 on native,
/// `quality >= 100` exact 0-LSB lossless `VP8L`, lossless `VP8L` on `wasm32`) wrapped in a RIFF
/// `VP8X` container carrying `ICCP`, `EXIF`, and `XMP ` chunks.
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] if dimensions/buffer length are invalid or encoding fails.
pub fn encode_rgb8_webp_slice(
    pixels: &[u8],
    width: u32,
    height: u32,
    quality: u8,
    metadata: WebpMetadata<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    if quality >= WEBP_LOSSLESS_QUALITY_THRESHOLD {
        return encode_rgb8_webp_lossless(pixels, width, height, metadata);
    }
    validate_webp_input(pixels, width, height)?;
    #[cfg(not(target_arch = "wasm32"))]
    let simple = webp_ffi::encode_libwebp(pixels, width, height, quality)?;
    #[cfg(target_arch = "wasm32")]
    let simple = {
        let clamped_q = quality.clamp(1, 100);
        let mut out = Vec::with_capacity(pixels.len() + usize::from(clamped_q));
        image::codecs::webp::WebPEncoder::new_lossless(&mut out)
            .encode(pixels, width, height, image::ExtendedColorType::Rgb8)
            .map_err(|e| PhotoEncodeError::Webp(format!("WebP encoding failed: {e}")))?;
        out
    };
    wrap_webp_extended_container(&simple, width, height, metadata)
}

/// Encodes [`Rgb8Image`] as WebP at `quality` (`1..=100`) with [`PhotoMetadataPayloads`].
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] on invalid quality, buffer mismatch, or encoder errors.
pub fn encode_rgb8_webp(
    image: Rgb8Image<'_>,
    quality: u8,
    metadata: &PhotoMetadataPayloads<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    let q = validate_quality(quality)?;
    image.validate()?;
    encode_rgb8_webp_slice(
        image.pixels,
        image.width,
        image.height,
        q,
        WebpMetadata {
            icc_profile: metadata.icc_profile,
            exif_tiff: metadata.exif_tiff,
            xmp: metadata.xmp_packet,
        },
    )
}

fn push_chunk(out: &mut Vec<u8>, fourcc: [u8; 4], payload: &[u8]) -> Result<(), PhotoEncodeError> {
    let len = u32::try_from(payload.len())
        .map_err(|_| PhotoEncodeError::Webp("WebP chunk exceeds 4 GiB".to_owned()))?;
    out.extend_from_slice(&fourcc);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(payload);
    if !payload.len().is_multiple_of(2) {
        out.push(0);
    }
    Ok(())
}

/// Wraps a simple `RIFF/WEBP` (`VP8 ` or `VP8L`) stream in a spec-ordered `VP8X` container
/// (`VP8X`, `ICCP`, image, `EXIF`, `XMP `).
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Webp`] if `simple` is not a valid simple `VP8 `/`VP8L` WebP or
/// exceeds `4 GiB`.
pub fn wrap_webp_extended_container(
    simple: &[u8],
    width: u32,
    height: u32,
    metadata: WebpMetadata<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    if width == 0 || height == 0 || width > MAX_U24_EDGE || height > MAX_U24_EDGE {
        return Err(PhotoEncodeError::Webp(format!(
            "WebP dimensions {width}x{height} out of VP8X range"
        )));
    }
    if !is_webp(simple) || simple.len() < 20 {
        return Err(PhotoEncodeError::Webp(
            "invalid simple RIFF/WEBP stream".to_owned(),
        ));
    }
    let img = &simple[12..];
    if !img.starts_with(b"VP8 ") && !img.starts_with(b"VP8L") {
        return Err(PhotoEncodeError::Webp(
            "input is neither a simple VP8 nor VP8L stream".to_owned(),
        ));
    }
    let icc = metadata.icc_profile.filter(|b| !b.is_empty());
    let exif = metadata.exif_tiff.filter(|b| !b.is_empty());
    let xmp = metadata
        .xmp
        .map(trim_trailing_nuls)
        .filter(|b| !b.is_empty());
    let flags = (if icc.is_some() { VP8X_FLAG_ICC } else { 0 })
        | (if exif.is_some() { VP8X_FLAG_EXIF } else { 0 })
        | (if xmp.is_some() { VP8X_FLAG_XMP } else { 0 });
    let mut out = Vec::with_capacity(30 + img.len() + 128);
    out.extend_from_slice(b"RIFF\0\0\0\0WEBP");
    let (wm, hm) = ((width - 1).to_le_bytes(), (height - 1).to_le_bytes());
    let vp8x = [flags, 0, 0, 0, wm[0], wm[1], wm[2], hm[0], hm[1], hm[2]];
    push_chunk(&mut out, *b"VP8X", &vp8x)?;
    if let Some(p) = icc {
        push_chunk(&mut out, *b"ICCP", p)?;
    }
    out.extend_from_slice(img);
    if !img.len().is_multiple_of(2) {
        out.push(0);
    }
    if let Some(e) = exif {
        push_chunk(&mut out, *b"EXIF", e)?;
    }
    if let Some(x) = xmp {
        push_chunk(&mut out, *b"XMP ", x)?;
    }
    let riff_len = u32::try_from(out.len() - 8)
        .map_err(|_| PhotoEncodeError::Webp("WebP exceeds 4 GiB".to_owned()))?;
    out[4..8].copy_from_slice(&riff_len.to_le_bytes());
    Ok(out)
}

/// Returns `true` when `bytes` begins with a `RIFF....WEBP` header.
#[must_use]
pub fn is_webp(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
}

fn find_chunk(bytes: &[u8], target: [u8; 4]) -> Option<&[u8]> {
    if !is_webp(bytes) {
        return None;
    }
    let decl = usize::try_from(u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]))
        .unwrap_or(usize::MAX)
        .saturating_add(8);
    let end = bytes.len().min(decl);
    let mut cur = 12_usize;
    while let Some(he) = cur.checked_add(8) {
        if he > end {
            break;
        }
        let len = u32::from_le_bytes([
            bytes[cur + 4],
            bytes[cur + 5],
            bytes[cur + 6],
            bytes[cur + 7],
        ]) as usize;
        let pe = he.checked_add(len)?;
        if pe > end {
            return None;
        }
        if bytes[cur..cur + 4] == target {
            return Some(&bytes[he..pe]);
        }
        cur = pe.saturating_add(len & 1);
    }
    None
}

/// Extracts the UTF-8 Adobe XMP XML packet from a WebP `XMP ` chunk without decoding pixels.
#[must_use]
pub fn extract_webp_xmp_packet(bytes: &[u8]) -> Option<Vec<u8>> {
    find_chunk(bytes, *b"XMP ").map(<[u8]>::to_vec)
}

/// Extracts the raw TIFF EXIF payload from a WebP `EXIF` chunk (stripping any `Exif\0\0` prefix).
#[must_use]
pub fn extract_webp_exif_tiff(bytes: &[u8]) -> Option<Vec<u8>> {
    let c = find_chunk(bytes, *b"EXIF")?;
    Some(c.strip_prefix(b"Exif\0\0").unwrap_or(c).to_vec())
}

fn simple_canvas(fourcc: [u8; 4], p: &[u8]) -> Result<(u32, u32, bool), PhotoEncodeError> {
    if fourcc == *b"VP8 " {
        if p.len() < 10 || (p[0] & 1) != 0 || p[3..6] != [0x9D, 0x01, 0x2A] {
            return Err(PhotoEncodeError::Webp(
                "invalid WebP VP8 keyframe header".to_owned(),
            ));
        }
        let w = u32::from(u16::from_le_bytes([p[6], p[7]]) & 0x3FFF);
        let h = u32::from(u16::from_le_bytes([p[8], p[9]]) & 0x3FFF);
        if w == 0 || h == 0 {
            return Err(PhotoEncodeError::Webp(
                "WebP VP8 zero canvas dimension".to_owned(),
            ));
        }
        return Ok((w, h, false));
    }
    if fourcc == *b"VP8L" {
        if p.len() < 5 || p[0] != 0x2F {
            return Err(PhotoEncodeError::Webp(
                "invalid WebP VP8L header".to_owned(),
            ));
        }
        let bits = u32::from_le_bytes([p[1], p[2], p[3], p[4]]);
        return Ok((
            (bits & 0x3FFF) + 1,
            ((bits >> 14) & 0x3FFF) + 1,
            ((bits >> 28) & 1) != 0,
        ));
    }
    Err(PhotoEncodeError::Webp(
        "WebP lacks VP8X and VP8/VP8L header".to_owned(),
    ))
}

#[derive(Default)]
struct SplitWebp<'a> {
    vp8x: Option<(u8, u32, u32)>,
    iccp: Option<&'a [u8]>,
    alph: Option<&'a [u8]>,
    img: Option<([u8; 4], &'a [u8])>,
    anim: Vec<([u8; 4], &'a [u8])>,
    tail: Vec<([u8; 4], &'a [u8])>,
}

fn split_webp_chunks(webp_bytes: &[u8]) -> Result<SplitWebp<'_>, PhotoEncodeError> {
    if !is_webp(webp_bytes) {
        return Err(PhotoEncodeError::Webp(
            "input is not a valid RIFF/WebP container".to_owned(),
        ));
    }
    let decl = usize::try_from(u32::from_le_bytes([
        webp_bytes[4],
        webp_bytes[5],
        webp_bytes[6],
        webp_bytes[7],
    ]))
    .map_err(|_| PhotoEncodeError::Webp("RIFF size overflow".to_owned()))?
    .checked_add(8)
    .ok_or_else(|| PhotoEncodeError::Webp("RIFF end overflow".to_owned()))?;
    if decl > webp_bytes.len() {
        return Err(PhotoEncodeError::Webp(
            "truncated RIFF/WebP container".to_owned(),
        ));
    }
    let mut s = SplitWebp::default();
    let mut cur = 12_usize;
    while cur < decl {
        let he = cur
            .checked_add(8)
            .filter(|&e| e <= decl)
            .ok_or_else(|| PhotoEncodeError::Webp("truncated chunk header".to_owned()))?;
        let fc = [
            webp_bytes[cur],
            webp_bytes[cur + 1],
            webp_bytes[cur + 2],
            webp_bytes[cur + 3],
        ];
        let len = usize::try_from(u32::from_le_bytes([
            webp_bytes[cur + 4],
            webp_bytes[cur + 5],
            webp_bytes[cur + 6],
            webp_bytes[cur + 7],
        ]))
        .map_err(|_| PhotoEncodeError::Webp("chunk size overflow".to_owned()))?;
        let pe = he
            .checked_add(len)
            .filter(|&e| e <= decl)
            .ok_or_else(|| PhotoEncodeError::Webp("truncated chunk payload".to_owned()))?;
        let p = &webp_bytes[he..pe];
        match &fc {
            b"VP8X" if s.vp8x.is_none() => {
                if p.len() < 10 {
                    return Err(PhotoEncodeError::Webp(
                        "VP8X payload shorter than 10 bytes".to_owned(),
                    ));
                }
                let w = (u32::from(p[4]) | (u32::from(p[5]) << 8) | (u32::from(p[6]) << 16)) + 1;
                let h = (u32::from(p[7]) | (u32::from(p[8]) << 8) | (u32::from(p[9]) << 16)) + 1;
                s.vp8x = Some((p[0], w, h));
            }
            b"ICCP" if s.iccp.is_none() => s.iccp = Some(p),
            b"ALPH" if s.alph.is_none() => s.alph = Some(p),
            b"VP8 " | b"VP8L" if s.img.is_none() => s.img = Some((fc, p)),
            b"ANIM" | b"ANMF" => s.anim.push((fc, p)),
            b"EXIF" | b"XMP " => {}
            _ => s.tail.push((fc, p)),
        }
        cur = pe.saturating_add(len & 1);
    }
    Ok(s)
}

/// Replaces `EXIF` and `XMP ` chunks of a simple or `VP8X` WebP container without re-encoding,
/// preserving `ICCP`, `ALPH`, `ANIM`/`ANMF`, and `VP8 `/`VP8L` chunks byte-for-byte.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Webp`] if `webp_bytes` is corrupt, lacks an image chunk, or XMP
/// has interior NULs.
pub fn replace_webp_exif_and_xmp(
    webp_bytes: &[u8],
    exif_tiff: &[u8],
    xmp_packet: &[u8],
) -> Result<Vec<u8>, PhotoEncodeError> {
    let clean_xmp = trim_trailing_nuls(xmp_packet);
    if clean_xmp.contains(&0) {
        return Err(PhotoEncodeError::Webp(
            "WebP XMP packet contains interior NUL byte".to_owned(),
        ));
    }
    let clean_exif = exif_tiff.strip_prefix(b"Exif\0\0").unwrap_or(exif_tiff);
    let SplitWebp {
        vp8x,
        iccp,
        alph,
        img,
        anim,
        tail,
    } = split_webp_chunks(webp_bytes)?;
    let (mut flags, w, h) = if let Some((f, w, h)) = vp8x {
        (f & !(VP8X_FLAG_ICC | VP8X_FLAG_EXIF | VP8X_FLAG_XMP), w, h)
    } else if let Some((fc, p)) = img {
        let (w, h, a) = simple_canvas(fc, p)?;
        (if a { VP8X_FLAG_ALPHA } else { 0 }, w, h)
    } else {
        return Err(PhotoEncodeError::Webp(
            "WebP contains no image bitstream".to_owned(),
        ));
    };
    if w == 0 || h == 0 || w > MAX_U24_EDGE || h > MAX_U24_EDGE {
        return Err(PhotoEncodeError::Webp(format!(
            "WebP dimensions {w}x{h} out of VP8X range"
        )));
    }
    if alph.is_some() || matches!(img, Some((fc, p)) if fc == *b"VP8L" && simple_canvas(fc, p)?.2) {
        flags |= VP8X_FLAG_ALPHA;
    }
    if iccp.is_some_and(|b| !b.is_empty()) {
        flags |= VP8X_FLAG_ICC;
    }
    if !clean_exif.is_empty() {
        flags |= VP8X_FLAG_EXIF;
    }
    if !clean_xmp.is_empty() {
        flags |= VP8X_FLAG_XMP;
    }
    let mut out = Vec::with_capacity(webp_bytes.len() + clean_exif.len() + clean_xmp.len() + 32);
    out.extend_from_slice(b"RIFF\0\0\0\0WEBP");
    let (wm, hm) = ((w - 1).to_le_bytes(), (h - 1).to_le_bytes());
    push_chunk(
        &mut out,
        *b"VP8X",
        &[flags, 0, 0, 0, wm[0], wm[1], wm[2], hm[0], hm[1], hm[2]],
    )?;
    if let Some(p) = iccp.filter(|b| !b.is_empty()) {
        push_chunk(&mut out, *b"ICCP", p)?;
    }
    for (fc, p) in anim {
        push_chunk(&mut out, fc, p)?;
    }
    if let Some(a) = alph {
        push_chunk(&mut out, *b"ALPH", a)?;
    }
    if let Some((fc, p)) = img {
        push_chunk(&mut out, fc, p)?;
    }
    if !clean_exif.is_empty() {
        push_chunk(&mut out, *b"EXIF", clean_exif)?;
    }
    if !clean_xmp.is_empty() {
        push_chunk(&mut out, *b"XMP ", clean_xmp)?;
    }
    for (fc, p) in tail {
        push_chunk(&mut out, fc, p)?;
    }
    let riff_len = u32::try_from(out.len() - 8)
        .map_err(|_| PhotoEncodeError::Webp("WebP exceeds 4 GiB".to_owned()))?;
    out[4..8].copy_from_slice(&riff_len.to_le_bytes());
    Ok(out)
}
