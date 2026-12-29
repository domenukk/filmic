//! Baseline `SOF0` JPEG encoding (`jpeg-encoder` with `4:4:4` / `4:2:0` chroma + optimized Huffman)
//! and lossless zero-reencode `APP1` EXIF, `APP1` XMP, and multi-chunk `APP2` ICC splicing.

#![forbid(unsafe_code)]

use jpeg_encoder::{ColorType, Encoder, SamplingFactor};

use crate::{
    jpeg_xmp_ext::{
        XMP_APP1_HEADER, XMP_EXT_APP1_HEADER, append_jpeg_xmp_app1_segments,
        extract_jpeg_xmp_packets_with_extended,
    },
    types::{
        CHROMA_444_MIN_QUALITY, PREVIEW_THUMBNAIL_JPEG_QUALITY, PhotoEncodeError,
        PhotoMetadataPayloads, Rgb8Image, trim_trailing_nuls, validate_quality,
    },
};

const EXIF_HEADER: &[u8; 6] = b"Exif\0\0";
const ICC_HEADER: &[u8; 12] = b"ICC_PROFILE\0";
const MAX_APP1_PAYLOAD: usize = 65_533;
const ICC_CHUNK_MAX: usize = 65_519;

/// Returns `4:4:4` chroma sampling for archival quality (`>= 95`) and `4:2:0` below it.
#[must_use]
pub const fn jpeg_sampling_for_quality(quality: u8) -> SamplingFactor {
    if quality >= CHROMA_444_MIN_QUALITY {
        SamplingFactor::R_4_4_4
    } else {
        SamplingFactor::R_4_2_0
    }
}

fn push_segment(out: &mut Vec<u8>, marker: u8, parts: &[&[u8]]) -> Result<(), PhotoEncodeError> {
    let payload_len: usize = parts.iter().map(|p| p.len()).sum();
    if payload_len > MAX_APP1_PAYLOAD {
        return Err(PhotoEncodeError::Jpeg(format!(
            "JPEG APP{n} payload ({payload_len} B) exceeds 65533 B",
            n = marker.saturating_sub(0xE0)
        )));
    }
    let seg_len = u16::try_from(payload_len + 2)
        .map_err(|_| PhotoEncodeError::Jpeg("segment length overflow".to_owned()))?;
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&seg_len.to_be_bytes());
    for p in parts {
        out.extend_from_slice(p);
    }
    Ok(())
}

fn push_icc_segments(out: &mut Vec<u8>, icc: &[u8]) -> Result<(), PhotoEncodeError> {
    if icc.is_empty() {
        return Ok(());
    }
    let chunks: Vec<&[u8]> = icc.chunks(ICC_CHUNK_MAX).collect();
    let total = u8::try_from(chunks.len())
        .map_err(|_| PhotoEncodeError::Jpeg("ICC profile exceeds 255 JPEG chunks".to_owned()))?;
    for (i, chunk) in chunks.iter().enumerate() {
        let seq = [u8::try_from(i + 1).unwrap_or(1), total];
        push_segment(out, 0xE2, &[ICC_HEADER, &seq, chunk])?;
    }
    Ok(())
}

/// Splices `APP1` `Exif`, `APP1` XMP, and multi-chunk `APP2` `ICC_PROFILE` into a JPEG without
/// touching or re-encoding compressed DCT scan data. Replaces any prior `Exif`/`XMP` segments, and
/// replaces `ICC_PROFILE` segments when `metadata.icc_profile` is `Some`.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Jpeg`] if `jpeg_bytes` is not a valid JPEG or metadata exceeds
/// segment limits.
pub fn splice_jpeg_metadata(
    jpeg_bytes: &[u8],
    metadata: &PhotoMetadataPayloads<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    if jpeg_bytes.len() < 4 || !jpeg_bytes.starts_with(&[0xFF, 0xD8]) {
        return Err(PhotoEncodeError::Jpeg(
            "input is not a valid JPEG stream".to_owned(),
        ));
    }
    let exif = metadata.exif_tiff.filter(|b| !b.is_empty());
    let xmp = metadata
        .xmp_packet
        .map(trim_trailing_nuls)
        .filter(|b| !b.is_empty());
    let icc = metadata.icc_profile.filter(|b| !b.is_empty());
    let mut out = Vec::with_capacity(jpeg_bytes.len() + 256);
    out.extend_from_slice(&[0xFF, 0xD8]);

    let mut off = 2_usize;
    // Preserve leading APP0 JFIF if present right after SOI.
    if jpeg_bytes.get(off..off + 2) == Some(&[0xFF, 0xE0])
        && let (Some(&hi), Some(&lo)) = (jpeg_bytes.get(off + 2), jpeg_bytes.get(off + 3))
    {
        let end = (off + 2).saturating_add(usize::from(u16::from_be_bytes([hi, lo])));
        if end <= jpeg_bytes.len() {
            out.extend_from_slice(&jpeg_bytes[off..end]);
            off = end;
        }
    }
    if let Some(e) = exif {
        push_segment(&mut out, 0xE1, &[EXIF_HEADER, e])?;
    }
    #[cfg(feature = "gainmap")]
    let merged_uhdr_xmp: Option<String> = match xmp {
        Some(raw_xmp) => match gainmap_iso::extract_jpeg_gain_map(jpeg_bytes) {
            Some(gm) => {
                let raw_str = core::str::from_utf8(raw_xmp).map_err(|err| {
                    PhotoEncodeError::Jpeg(format!("JPEG XMP packet is not valid UTF-8: {err}"))
                })?;
                Some(gainmap_iso::merge_ultrahdr_directory_into_xmp(
                    Some(raw_str),
                    gm.secondary_jpeg.len(),
                ))
            }
            None => None,
        },
        None => None,
    };
    #[cfg(feature = "gainmap")]
    let effective_xmp = merged_uhdr_xmp.as_deref().map(str::as_bytes).or(xmp);
    #[cfg(not(feature = "gainmap"))]
    let effective_xmp = xmp;
    if let Some(x) = effective_xmp {
        append_jpeg_xmp_app1_segments(&mut out, x)?;
    }
    if let Some(profile) = icc {
        push_icc_segments(&mut out, profile)?;
    }

    while off < jpeg_bytes.len() && jpeg_bytes[off] == 0xFF {
        let mut mp = off + 1;
        while mp < jpeg_bytes.len() && jpeg_bytes[mp] == 0xFF {
            mp += 1;
        }
        if mp >= jpeg_bytes.len() {
            break;
        }
        let marker = jpeg_bytes[mp];
        if marker == 0xDA || marker == 0xD9 || marker == 0x00 {
            break;
        }
        let after = mp + 1;
        if marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            out.extend_from_slice(&jpeg_bytes[off..after]);
            off = after;
            continue;
        }
        let Some(&hi) = jpeg_bytes.get(after) else {
            break;
        };
        let Some(&lo) = jpeg_bytes.get(after + 1) else {
            break;
        };
        let len = usize::from(u16::from_be_bytes([hi, lo]));
        if len < 2 || after.saturating_add(len) > jpeg_bytes.len() {
            break;
        }
        let next = after + len;
        let payload = &jpeg_bytes[after + 2..next];
        let drop_exif = marker == 0xE1 && payload.starts_with(EXIF_HEADER);
        let drop_xmp = marker == 0xE1
            && (payload.starts_with(XMP_APP1_HEADER) || payload.starts_with(XMP_EXT_APP1_HEADER));
        let drop_icc = icc.is_some() && marker == 0xE2 && payload.starts_with(ICC_HEADER);
        if !drop_exif && !drop_xmp && !drop_icc {
            out.extend_from_slice(&jpeg_bytes[off..next]);
        }
        off = next;
    }
    out.extend_from_slice(&jpeg_bytes[off..]);
    #[cfg(feature = "gainmap")]
    {
        let _mpf_recomputed = gainmap_iso::recompute_mpf_offsets_in_place(&mut out);
    }
    Ok(out)
}

/// Losslessly replaces `APP1` `Exif` and `APP1` Adobe XMP segments while keeping `ICC_PROFILE`,
/// ISO 21496-1 `MPF`/gain-map segments, and compressed image scan bytes untouched.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Jpeg`] if `jpeg_bytes` is invalid or metadata exceeds `64 KiB`
/// segment bounds.
pub fn replace_jpeg_exif_and_xmp(
    jpeg_bytes: &[u8],
    exif_tiff: &[u8],
    xmp_packet: &[u8],
) -> Result<Vec<u8>, PhotoEncodeError> {
    splice_jpeg_metadata(
        jpeg_bytes,
        &PhotoMetadataPayloads {
            exif_tiff: (!exif_tiff.is_empty()).then_some(exif_tiff),
            xmp_packet: (!xmp_packet.is_empty()).then_some(xmp_packet),
            icc_profile: None,
        },
    )
}

fn find_jpeg_app1<'a>(jpeg_bytes: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    if !jpeg_bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut off = 2_usize;
    while off < jpeg_bytes.len() && jpeg_bytes[off] == 0xFF {
        let mut mp = off + 1;
        while mp < jpeg_bytes.len() && jpeg_bytes[mp] == 0xFF {
            mp += 1;
        }
        let &m = jpeg_bytes.get(mp)?;
        if m == 0xDA || m == 0xD9 || m == 0x00 {
            break;
        }
        let after = mp + 1;
        if m == 0x01 || (0xD0..=0xD8).contains(&m) {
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
        if m == 0xE1
            && let Some(body) = payload.strip_prefix(prefix)
        {
            return Some(body);
        }
        off = next;
    }
    None
}

/// Extracts the raw TIFF EXIF body from a JPEG's `APP1` `Exif\0\0` segment without decoding pixels.
#[must_use]
pub fn extract_jpeg_exif_tiff(jpeg_bytes: &[u8]) -> Option<Vec<u8>> {
    find_jpeg_app1(jpeg_bytes, EXIF_HEADER).map(<[u8]>::to_vec)
}

/// Extracts the UTF-8 Adobe XMP packet from a JPEG's `APP1` XMP segment without decoding pixels,
/// transparently reassembling `ExtendedXMP` (`http://ns.adobe.com/xmp/extension/\0`) chunks when
/// declared via `xmpNote:HasExtendedXMP`.
#[must_use]
pub fn extract_jpeg_xmp_packet(jpeg_bytes: &[u8]) -> Option<Vec<u8>> {
    extract_jpeg_xmp_packets_with_extended(jpeg_bytes)
        .into_iter()
        .next()
}

/// Encodes `image` as baseline `SOF0` JPEG (`4:4:4` at `quality >= 95`, `4:2:0` below, optimized
/// Huffman) with optional `APP1` EXIF, `APP1` XMP, and multi-chunk `APP2` ICC segments.
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] for invalid quality, mismatched buffer size, dimensions `> 65535`,
/// or encoder/metadata errors.
pub fn encode_rgb8_jpeg(
    image: Rgb8Image<'_>,
    quality: u8,
    metadata: &PhotoMetadataPayloads<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    let q = validate_quality(quality)?;
    image.validate()?;
    let (Ok(w16), Ok(h16)) = (u16::try_from(image.width), u16::try_from(image.height)) else {
        return Err(PhotoEncodeError::DimensionsTooLarge {
            width: image.width,
            height: image.height,
        });
    };
    let mut raw = Vec::with_capacity(image.pixels.len() / 4 + 1024);
    let mut enc = Encoder::new(&mut raw, q);
    enc.set_sampling_factor(jpeg_sampling_for_quality(q));
    enc.set_optimized_huffman_tables(true);
    enc.encode(image.pixels, w16, h16, ColorType::Rgb)
        .map_err(|e| PhotoEncodeError::Jpeg(e.to_string()))?;
    if metadata.exif_tiff.is_none_or(<[u8]>::is_empty)
        && metadata.xmp_packet.is_none_or(<[u8]>::is_empty)
        && metadata.icc_profile.is_none_or(<[u8]>::is_empty)
    {
        return Ok(raw);
    }
    splice_jpeg_metadata(&raw, metadata)
}

/// Encodes a compact metadata-free UI preview thumbnail JPEG (`quality = 82`, `4:2:0`).
///
/// # Errors
///
/// See [`encode_rgb8_jpeg`].
pub fn encode_preview_thumbnail_jpeg(image: Rgb8Image<'_>) -> Result<Vec<u8>, PhotoEncodeError> {
    encode_rgb8_jpeg(
        image,
        PREVIEW_THUMBNAIL_JPEG_QUALITY,
        &PhotoMetadataPayloads::default(),
    )
}

#[cfg(feature = "gainmap")]
fn decode_jpeg_bounded(bytes: &[u8]) -> Result<image::DynamicImage, image::ImageError> {
    #[cfg(target_os = "android")]
    const MAX_JPEG_DECODE_ALLOC_BYTES: u64 = 256 * 1024 * 1024;
    #[cfg(not(target_os = "android"))]
    const MAX_JPEG_DECODE_ALLOC_BYTES: u64 = 512 * 1024 * 1024;
    const MAX_JPEG_DECODE_DIMENSION: u32 = 32_768;

    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_JPEG_DECODE_DIMENSION);
    limits.max_image_height = Some(MAX_JPEG_DECODE_DIMENSION);
    limits.max_alloc = Some(MAX_JPEG_DECODE_ALLOC_BYTES);
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Jpeg);
    reader.limits(limits);
    reader.decode()
}

/// Decoded Ultra HDR JPEG reconstructed into unbounded `Linear Rec.2020 (D65)` HDR pixels.
#[cfg(feature = "gainmap")]
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedUltraHdrJpeg {
    /// Stored width in pixels.
    pub width: u32,
    /// Stored height in pixels.
    pub height: u32,
    /// `true` when the primary JPEG carries a wide-gamut ICC profile.
    pub is_wide_gamut: bool,
    /// Row-major `Linear Rec.2020 (D65)` HDR float triples.
    pub pixels: Vec<[f32; 3]>,
}

/// Decodes an Ultra HDR JPEG (`MPF` + ISO 21496-1 `APP2` secondary gain-map image) directly into
/// unbounded `Linear Rec.2020 (D65)` HDR pixels (`Ok(None)` when `jpeg_bytes` has no gain map).
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Jpeg`] if the primary or secondary gain-map JPEG fails to decode
/// or gain-map HDR reconstruction fails.
#[cfg(feature = "gainmap")]
pub fn decode_ultrahdr_jpeg_to_linear_rec2020(
    jpeg_bytes: &[u8],
) -> Result<Option<DecodedUltraHdrJpeg>, PhotoEncodeError> {
    let Some(extracted) = gainmap_iso::extract_jpeg_gain_map(jpeg_bytes) else {
        return Ok(None);
    };
    let primary_slice = &jpeg_bytes[..extracted.primary_end];
    let primary_img = decode_jpeg_bounded(primary_slice)
        .map_err(|e| PhotoEncodeError::Jpeg(format!("Ultra HDR primary JPEG decode failed: {e}")))?
        .to_rgb8();
    let (width, height) = primary_img.dimensions();
    let primary_rgb8 = primary_img.into_raw();

    let (mut linear_rec2020, is_wide) = if let Some(icc) =
        crate::icc::extract_jpeg_icc_profile(primary_slice)
        && let Ok((lin, space)) =
            crate::icc_cmm::transform_icc_rgb8_to_linear_rec2020(&primary_rgb8, &icc)
    {
        (lin, space.is_wide_gamut())
    } else {
        let lut = crate::icc::srgb_u8_to_linear_lut();
        let lin = primary_rgb8
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&[r, g, b]| {
                let s = [
                    lut[usize::from(r)],
                    lut[usize::from(g)],
                    lut[usize::from(b)],
                ];
                let m = &crate::icc::SRGB_TO_REC2020;
                [
                    m[0][0] * s[0] + m[0][1] * s[1] + m[0][2] * s[2],
                    m[1][0] * s[0] + m[1][1] * s[1] + m[1][2] * s[2],
                    m[2][0] * s[0] + m[2][1] * s[1] + m[2][2] * s[2],
                ]
            })
            .collect();
        (lin, false)
    };

    let gm_img = decode_jpeg_bounded(extracted.secondary_jpeg)
        .map_err(|e| PhotoEncodeError::Jpeg(format!("Ultra HDR gain-map JPEG decode failed: {e}")))?
        .to_luma8();
    let (gm_w, gm_h) = gm_img.dimensions();
    let decoded_gm = gainmap_iso::DecodedGainMap {
        width: gm_w,
        height: gm_h,
        channels: 1,
        samples: gm_img
            .into_raw()
            .into_iter()
            .map(|b| f32::from(b) / 255.0)
            .collect(),
        params: extracted.params,
    };
    let max_headroom = extracted
        .params
        .alternate_hdr_headroom
        .max(extracted.params.base_hdr_headroom)
        .max(0.0);
    if max_headroom > gainmap_iso::HEADROOM_ACTIVE_EPSILON {
        linear_rec2020 = gainmap_iso::reconstruct_hdr_linear_rgb(
            &linear_rec2020,
            width,
            height,
            &decoded_gm,
            Some(max_headroom),
        )
        .map_err(|err| PhotoEncodeError::Jpeg(err.to_string()))?;
    }
    Ok(Some(DecodedUltraHdrJpeg {
        width,
        height,
        is_wide_gamut: is_wide,
        pixels: linear_rec2020,
    }))
}
