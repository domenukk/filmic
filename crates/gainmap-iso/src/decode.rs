//! ISO/TS 21496-1 metadata & container decoding (Ultra HDR JPEG `MPF` + `APP2` + `hdrgm` XMP and
//! JPEG XL `jhgm` bundles) and bilinear `wide::f32x8` + Rayon scene-linear HDR reconstruction.

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;

use crate::{GainMapError, ISO_GAIN_MAP_OFFSET};

const JPEG_SOI: [u8; 2] = [0xFF, 0xD8];
const JPEG_MARKER_PREFIX: u8 = 0xFF;
const JPEG_TEM_MARKER: u8 = 0x01;
const JPEG_RST0_MARKER: u8 = 0xD0;
const JPEG_RST7_MARKER: u8 = 0xD7;
const JPEG_EOI_MARKER: u8 = 0xD9;
const JPEG_SOS_MARKER: u8 = 0xDA;
const JPEG_APP1_MARKER: u8 = 0xE1;
const JPEG_APP2_MARKER: u8 = 0xE2;

pub(crate) const XMP_PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
pub(crate) const ISO_21496_NAMESPACE: &[u8] = b"urn:iso:std:iso:ts:21496:-1\0";
pub(crate) const MPF_PREFIX: &[u8] = b"MPF\0";

const TIFF_LE_MAGIC: [u8; 4] = [b'I', b'I', 0x2A, 0x00];
const TIFF_BE_MAGIC: [u8; 4] = [b'M', b'M', 0x00, 0x2A];
const TIFF_HEADER_BYTES: usize = 8;
const TIFF_IFD_ENTRY_BYTES: usize = 12;
const MPF_TAG_NUMBER_OF_IMAGES: u16 = 0xB001;
const MPF_TAG_MP_ENTRY: u16 = 0xB002;
const MPF_ENTRY_BYTES: usize = 16;
const MPF_ENTRY_SIZE_OFF: usize = 4;
const MPF_ENTRY_DATA_OFF: usize = 8;
const MPF_MAX_IMAGES: usize = 32;
const ISO_21496_MIN_FULL_PAYLOAD: usize = 5;
const JHGM_SUPPORTED_VERSION: u8 = 0;
const JXL_BARE_CODESTREAM_MAGIC: [u8; 2] = [0xFF, 0x0A];
const MIN_GAMMA: f32 = 1.0e-4;
const MAX_ABS_HEADROOM_STOPS: f32 = 16.0;
const HEADROOM_SPAN_EPSILON: f32 = 1.0e-5;

/// Decoded floating-point ISO/TS 21496-1 gain-map reconstruction parameters (3 RGB channels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IsoGainMapParams {
    /// Per-channel minimum log2 gain (`G == 0`).
    pub gain_map_min: [f32; 3],
    /// Per-channel maximum log2 gain (`G == 1`).
    pub gain_map_max: [f32; 3],
    /// Per-channel encoding gamma (`> 0.0`, `1.0` for linear log2 maps).
    pub gamma: [f32; 3],
    /// Per-channel additive black offset for the base rendition (`1/64` default).
    pub base_offset: [f32; 3],
    /// Per-channel additive black offset for the alternate rendition (`1/64` default).
    pub alternate_offset: [f32; 3],
    /// Base rendition log2 HDR headroom (`0.0` for SDR base).
    pub base_hdr_headroom: f32,
    /// Alternate rendition log2 HDR headroom (`> 0.0` for HDR alternate).
    pub alternate_hdr_headroom: f32,
    /// When `true`, gain map transforms HDR base toward SDR alternate.
    pub backward_direction: bool,
    /// When `true`, gain map applies in base rendition primaries (`false` = alternate primaries).
    pub use_base_color_space: bool,
}

impl IsoGainMapParams {
    /// Parses a binary ISO/TS 21496-1 metadata payload (from JPEG `APP2` or JXL `jhgm`).
    ///
    /// # Errors
    ///
    /// Returns [`GainMapError::InvalidMetadata`] if the payload is truncated, unsupported version,
    /// or has zero denominators.
    pub fn from_iso21496_bytes(bytes: &[u8]) -> Result<Self, GainMapError> {
        let parsed = jixel::IsoGainMap::from_metadata(bytes)
            .map_err(|e| GainMapError::InvalidMetadata(e.to_string()))?;
        let floats = parsed.to_floats();
        let sanitize_stops = |v: f32| {
            if v.is_finite() {
                v.clamp(-MAX_ABS_HEADROOM_STOPS, MAX_ABS_HEADROOM_STOPS)
            } else {
                0.0
            }
        };
        let gamma = floats.gamma.map(|g| {
            if g.is_finite() && g >= MIN_GAMMA {
                g
            } else {
                1.0
            }
        });
        let sanitize_off = |o: f32| {
            if o.is_finite() {
                o.clamp(-1.0, 1.0)
            } else {
                ISO_GAIN_MAP_OFFSET
            }
        };
        Ok(Self {
            gain_map_min: floats.min.map(sanitize_stops),
            gain_map_max: floats.max.map(sanitize_stops),
            gamma,
            base_offset: floats.base_offset.map(sanitize_off),
            alternate_offset: floats.alternate_offset.map(sanitize_off),
            base_hdr_headroom: sanitize_stops(floats.base_hdr_headroom).max(0.0),
            alternate_hdr_headroom: sanitize_stops(floats.alternate_hdr_headroom).max(0.0),
            backward_direction: parsed.backward_direction,
            use_base_color_space: parsed.use_base_color_space,
        })
    }

    /// Parses Adobe Ultra HDR `hdrgm:*` XMP gain-map metadata (both scalar attributes and 3-item
    /// `<rdf:Seq><rdf:li>` channel lists).
    #[must_use]
    pub fn from_hdrgm_xmp(xmp: &str) -> Option<Self> {
        let gain_map_max = parse_hdrgm_triple(xmp, "GainMapMax")?;
        let gain_map_min = parse_hdrgm_triple(xmp, "GainMapMin").unwrap_or([0.0; 3]);
        let gamma = parse_hdrgm_triple(xmp, "Gamma")
            .unwrap_or([1.0; 3])
            .map(|g| {
                if g.is_finite() && g >= MIN_GAMMA {
                    g
                } else {
                    1.0
                }
            });
        let sdr_offset = parse_hdrgm_triple(xmp, "OffsetSDR").unwrap_or([ISO_GAIN_MAP_OFFSET; 3]);
        let hdr_offset = parse_hdrgm_triple(xmp, "OffsetHDR").unwrap_or([ISO_GAIN_MAP_OFFSET; 3]);
        let cap_min = parse_hdrgm_scalar(xmp, "HDRCapacityMin")
            .unwrap_or(0.0)
            .max(0.0);
        let default_cap_max = gain_map_max[0]
            .max(gain_map_max[1])
            .max(gain_map_max[2])
            .max(cap_min);
        let cap_max = parse_hdrgm_scalar(xmp, "HDRCapacityMax")
            .unwrap_or(default_cap_max)
            .max(cap_min);
        let base_is_hdr = parse_hdrgm_attr_str(xmp, "BaseRenditionIsHDR")
            .is_some_and(|v| v.eq_ignore_ascii_case("true"));
        let (base_offset, alternate_offset, base_hdr_headroom, alternate_hdr_headroom) =
            if base_is_hdr {
                (hdr_offset, sdr_offset, cap_max, cap_min)
            } else {
                (sdr_offset, hdr_offset, cap_min, cap_max)
            };
        Some(Self {
            gain_map_min,
            gain_map_max,
            gamma,
            base_offset,
            alternate_offset,
            base_hdr_headroom,
            alternate_hdr_headroom,
            backward_direction: base_is_hdr,
            use_base_color_space: true,
        })
    }

    /// Computes the signed ISO/TS 21496-1 interpolation weight for `target_headroom_stops` (`None`
    /// selects the full HDR peak headroom `max(base_hdr_headroom, alternate_hdr_headroom)`).
    #[must_use]
    pub fn weight_for_target_headroom(&self, target_headroom_stops: Option<f32>) -> f32 {
        let full_hdr = self.alternate_hdr_headroom.max(self.base_hdr_headroom).max(
            self.gain_map_max[0]
                .max(self.gain_map_max[1])
                .max(self.gain_map_max[2])
                .max(0.0),
        );
        let target = target_headroom_stops
            .filter(|h| h.is_finite())
            .unwrap_or(full_hdr)
            .max(0.0);
        let denom = self.alternate_hdr_headroom - self.base_hdr_headroom;
        if denom.abs() <= HEADROOM_SPAN_EPSILON {
            return if self.backward_direction { 0.0 } else { 1.0 };
        }
        let factor = ((target - self.base_hdr_headroom) / denom).clamp(0.0, 1.0);
        if self.backward_direction {
            -factor
        } else {
            factor
        }
    }
}

fn parse_hdrgm_attr_str<'a>(xmp: &'a str, field: &str) -> Option<&'a str> {
    let key = format!("hdrgm:{field}=\"");
    let start = xmp.find(&key)? + key.len();
    let end = xmp[start..].find('"')?;
    Some(xmp[start..start + end].trim())
}

fn parse_hdrgm_scalar(xmp: &str, field: &str) -> Option<f32> {
    if let Some(val_s) = parse_hdrgm_attr_str(xmp, field) {
        return val_s.parse::<f32>().ok().filter(|v| v.is_finite());
    }
    let open = format!("<hdrgm:{field}>");
    let close = format!("</hdrgm:{field}>");
    let start = xmp.find(&open)? + open.len();
    let end = xmp[start..].find(&close)?;
    xmp[start..start + end]
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
}

fn parse_hdrgm_triple(xmp: &str, field: &str) -> Option<[f32; 3]> {
    if let Some(s) = parse_hdrgm_scalar(xmp, field) {
        return Some([s; 3]);
    }
    let open = format!("<hdrgm:{field}>");
    let close = format!("</hdrgm:{field}>");
    let start = xmp.find(&open)? + open.len();
    let inner = &xmp[start..start + xmp[start..].find(&close)?];
    let mut vals = Vec::with_capacity(3);
    let mut rest = inner;
    while let Some(li) = rest.find("<rdf:li>") {
        let after = &rest[li + "<rdf:li>".len()..];
        let stop = after.find("</rdf:li>")?;
        let v = after[..stop].trim().parse::<f32>().ok()?;
        if !v.is_finite() {
            return None;
        }
        vals.push(v);
        rest = &after[stop + "</rdf:li>".len()..];
    }
    match vals.as_slice() {
        [v] => Some([*v; 3]),
        [r, g, b, ..] => Some([*r, *g, *b]),
        [] | [_, _] => None,
    }
}

/// Decoded normalized `[0.0, 1.0]` gain-map raster (1-channel luma or 3-channel RGB) plus ISO metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedGainMap {
    /// Gain-map width in pixels (`>= 1`).
    pub width: u32,
    /// Gain-map height in pixels (`>= 1`).
    pub height: u32,
    /// Channel count (`1` for single-channel luma, `3` for RGB).
    pub channels: u8,
    /// Row-major normalized `[0.0, 1.0]` gain-map samples (`width * height * channels`).
    pub samples: Vec<f32>,
    /// ISO/TS 21496-1 reconstruction parameters.
    pub params: IsoGainMapParams,
}

/// Borrowed secondary gain-map JPEG and parsed ISO 21496-1 parameters extracted from an Ultra HDR JPEG.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtractedJpegGainMap<'a> {
    /// Byte offset where the primary JPEG ends (`EOI` inclusive).
    pub primary_end: usize,
    /// Complete secondary gain-map JPEG stream (`0xFFD8 .. 0xFFD9`).
    pub secondary_jpeg: &'a [u8],
    /// Parsed ISO/TS 21496-1 (or `hdrgm` XMP fallback) gain-map metadata.
    pub params: IsoGainMapParams,
}

/// Parsed JPEG XL `jhgm` gain-map bundle (`JxlGainMapBundle` layout).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParsedJhgmBundle<'a> {
    /// Bundle format version (`0`).
    pub version: u8,
    /// Parsed ISO/TS 21496-1 gain-map metadata.
    pub params: IsoGainMapParams,
    /// Optional serialized JXL `ColorEncoding` of the alternate rendition.
    pub alternate_color_encoding: &'a [u8],
    /// Optional JXL-compressed ICC profile of the alternate rendition.
    pub alternate_icc_compressed: &'a [u8],
    /// Naked JPEG XL codestream (`0xFF 0x0A ...`) of the gain-map image.
    pub codestream: &'a [u8],
}

/// Parses a JPEG XL `jhgm` box payload into its ISO 21496-1 metadata and bare gain-map codestream.
///
/// # Errors
///
/// Returns [`GainMapError`] if the bundle is truncated, has an unsupported version, carries invalid
/// ISO 21496-1 metadata, or has an empty/invalid gain-map codestream.
pub fn parse_jhgm_bundle(payload: &[u8]) -> Result<ParsedJhgmBundle<'_>, GainMapError> {
    let &version = payload
        .first()
        .ok_or_else(|| GainMapError::Container("empty jhgm box".to_owned()))?;
    if version != JHGM_SUPPORTED_VERSION {
        return Err(GainMapError::Container(format!(
            "unsupported jhgm version {version}"
        )));
    }
    let mut pos = 1_usize;
    let md_b = payload
        .get(pos..pos + 2)
        .ok_or_else(|| GainMapError::Container("truncated jhgm metadata_size".to_owned()))?;
    let md_len = usize::from(u16::from_be_bytes([md_b[0], md_b[1]]));
    pos += 2;
    let md_end = pos
        .checked_add(md_len)
        .ok_or_else(|| GainMapError::Container("jhgm metadata overflow".to_owned()))?;
    let md_slice = payload
        .get(pos..md_end)
        .ok_or_else(|| GainMapError::Container("truncated jhgm metadata".to_owned()))?;
    pos = md_end;
    let ce_len =
        usize::from(*payload.get(pos).ok_or_else(|| {
            GainMapError::Container("truncated jhgm color_encoding_size".to_owned())
        })?);
    pos += 1;
    let ce_end = pos
        .checked_add(ce_len)
        .ok_or_else(|| GainMapError::Container("jhgm color_encoding overflow".to_owned()))?;
    let alt_ce = payload
        .get(pos..ce_end)
        .ok_or_else(|| GainMapError::Container("truncated jhgm color_encoding".to_owned()))?;
    pos = ce_end;
    let icc_b = payload
        .get(pos..pos + 4)
        .ok_or_else(|| GainMapError::Container("truncated jhgm alt_icc_size".to_owned()))?;
    let icc_len = usize::try_from(u32::from_be_bytes([icc_b[0], icc_b[1], icc_b[2], icc_b[3]]))
        .map_err(|_| GainMapError::Container("jhgm alt_icc_size exceeds usize".to_owned()))?;
    pos += 4;
    let icc_end = pos
        .checked_add(icc_len)
        .ok_or_else(|| GainMapError::Container("jhgm alt_icc overflow".to_owned()))?;
    let alt_icc = payload
        .get(pos..icc_end)
        .ok_or_else(|| GainMapError::Container("truncated jhgm alt_icc".to_owned()))?;
    pos = icc_end;
    let codestream = payload
        .get(pos..)
        .ok_or_else(|| GainMapError::Container("missing jhgm codestream".to_owned()))?;
    if !codestream.starts_with(&JXL_BARE_CODESTREAM_MAGIC) {
        return Err(GainMapError::Container(
            "jhgm gain-map codestream lacks 0xFF0A signature".to_owned(),
        ));
    }
    let params = IsoGainMapParams::from_iso21496_bytes(md_slice)?;
    Ok(ParsedJhgmBundle {
        version,
        params,
        alternate_color_encoding: alt_ce,
        alternate_icc_compressed: alt_icc,
        codestream,
    })
}

/// Locates the exact byte offset immediately following the primary JPEG's `EOI` (`0xFFD9`),
/// traversing baseline and progressive entropy scans without confusing `0xFF00` or `RST0..=RST7`.
#[must_use]
pub fn find_primary_jpeg_end(jpeg_bytes: &[u8]) -> Option<usize> {
    if !jpeg_bytes.starts_with(&JPEG_SOI) {
        return None;
    }
    let mut pos = JPEG_SOI.len();
    while pos < jpeg_bytes.len() {
        if jpeg_bytes[pos] != JPEG_MARKER_PREFIX {
            pos += 1;
            continue;
        }
        while pos < jpeg_bytes.len() && jpeg_bytes[pos] == JPEG_MARKER_PREFIX {
            pos += 1;
        }
        let &marker = jpeg_bytes.get(pos)?;
        pos += 1;
        if marker == JPEG_EOI_MARKER {
            return Some(pos);
        }
        if marker == 0x00
            || marker == JPEG_TEM_MARKER
            || (JPEG_RST0_MARKER..=JPEG_RST7_MARKER).contains(&marker)
        {
            continue;
        }
        let len_b = jpeg_bytes.get(pos..pos + 2)?;
        let seg_len = usize::from(u16::from_be_bytes([len_b[0], len_b[1]]));
        if seg_len < 2 {
            return None;
        }
        pos = pos.checked_add(seg_len)?;
        if pos > jpeg_bytes.len() {
            return None;
        }
        if marker == JPEG_SOS_MARKER {
            while pos < jpeg_bytes.len() {
                if jpeg_bytes[pos] != JPEG_MARKER_PREFIX {
                    pos += 1;
                    continue;
                }
                let start = pos;
                while pos < jpeg_bytes.len() && jpeg_bytes[pos] == JPEG_MARKER_PREFIX {
                    pos += 1;
                }
                let &next = jpeg_bytes.get(pos)?;
                if next == 0x00 || (JPEG_RST0_MARKER..=JPEG_RST7_MARKER).contains(&next) {
                    pos += 1;
                    continue;
                }
                pos = start;
                break;
            }
        }
    }
    None
}

#[inline]
fn tiff_u16(buf: &[u8], off: usize, le: bool) -> Option<u16> {
    let b = buf.get(off..off + 2)?;
    Some(if le {
        u16::from_le_bytes([b[0], b[1]])
    } else {
        u16::from_be_bytes([b[0], b[1]])
    })
}

#[inline]
fn tiff_u32(buf: &[u8], off: usize, le: bool) -> Option<u32> {
    let b = buf.get(off..off + 4)?;
    Some(if le {
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    } else {
        u32::from_be_bytes([b[0], b[1], b[2], b[3]])
    })
}

#[inline]
fn write_tiff_u32(buf: &mut [u8], off: usize, val: u32, le: bool) {
    let b = if le {
        val.to_le_bytes()
    } else {
        val.to_be_bytes()
    };
    buf[off..off + 4].copy_from_slice(&b);
}

/// Parsed CIPA DC-007 `MPF` primary & first secondary image byte extents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MpfDirectorySummary {
    /// Declared primary JPEG byte length (`MPEntry[0].size`).
    pub primary_size: u32,
    /// Absolute stream byte offset of the first secondary image (`tiff_start + MPEntry[1].offset`).
    pub secondary_offset: usize,
    /// Declared first secondary image byte length (`MPEntry[1].size`).
    pub secondary_size: usize,
    /// Declared `NumberOfImages` (`0xB001`).
    pub image_count: usize,
}

fn locate_mpf_entries(tiff: &[u8]) -> Option<(bool, usize, usize)> {
    if tiff.len() < TIFF_HEADER_BYTES {
        return None;
    }
    let le = if tiff[..4] == TIFF_LE_MAGIC {
        true
    } else if tiff[..4] == TIFF_BE_MAGIC {
        false
    } else {
        return None;
    };
    let ifd_off = tiff_u32(tiff, 4, le)? as usize;
    let count = usize::from(tiff_u16(tiff, ifd_off, le)?);
    let mut num_images: Option<usize> = None;
    let mut entry_span: Option<(usize, usize)> = None;
    for i in 0..count {
        let e = ifd_off
            .checked_add(2)?
            .checked_add(i.checked_mul(TIFF_IFD_ENTRY_BYTES)?)?;
        if e.checked_add(TIFF_IFD_ENTRY_BYTES)? > tiff.len() {
            return None;
        }
        let tag = tiff_u16(tiff, e, le)?;
        let cnt = tiff_u32(tiff, e + 4, le)?;
        let val = tiff_u32(tiff, e + 8, le)?;
        if tag == MPF_TAG_NUMBER_OF_IMAGES && cnt == 1 {
            num_images = Some((val as usize).min(MPF_MAX_IMAGES));
        } else if tag == MPF_TAG_MP_ENTRY {
            let blen = cnt as usize;
            let start = val as usize;
            if blen >= MPF_ENTRY_BYTES
                && blen.is_multiple_of(MPF_ENTRY_BYTES)
                && start.checked_add(blen)? <= tiff.len()
            {
                entry_span = Some((start, blen / MPF_ENTRY_BYTES));
            }
        }
    }
    let (start, entry_imgs) = entry_span?;
    let imgs = num_images.map_or(entry_imgs, |n| n.min(entry_imgs));
    (imgs >= 1).then_some((le, start, imgs))
}

/// Inspects the CIPA DC-007 `MPF` (`APP2` `MPF\0`) directory inside a JPEG header.
#[must_use]
pub fn inspect_jpeg_mpf(jpeg_bytes: &[u8]) -> Option<MpfDirectorySummary> {
    if !jpeg_bytes.starts_with(&JPEG_SOI) {
        return None;
    }
    let mut pos = JPEG_SOI.len();
    while pos + 4 <= jpeg_bytes.len() {
        if jpeg_bytes[pos] != JPEG_MARKER_PREFIX {
            pos += 1;
            continue;
        }
        while pos < jpeg_bytes.len() && jpeg_bytes[pos] == JPEG_MARKER_PREFIX {
            pos += 1;
        }
        let &marker = jpeg_bytes.get(pos)?;
        pos += 1;
        if marker == JPEG_SOS_MARKER || marker == JPEG_EOI_MARKER {
            break;
        }
        if marker == 0x00
            || marker == JPEG_TEM_MARKER
            || (JPEG_RST0_MARKER..=JPEG_RST7_MARKER).contains(&marker)
        {
            continue;
        }
        let seg_b = jpeg_bytes.get(pos..pos + 2)?;
        let seg_len = usize::from(u16::from_be_bytes([seg_b[0], seg_b[1]]));
        if seg_len < 2 || pos + seg_len > jpeg_bytes.len() {
            break;
        }
        let p_start = pos + 2;
        let p_end = pos + seg_len;
        if marker == JPEG_APP2_MARKER
            && let Some(tiff) = jpeg_bytes[p_start..p_end].strip_prefix(MPF_PREFIX)
        {
            let tiff_abs = p_start + MPF_PREFIX.len();
            if let Some((le, entry_start, image_count)) = locate_mpf_entries(tiff)
                && image_count >= 2
            {
                let primary_size = tiff_u32(tiff, entry_start + MPF_ENTRY_SIZE_OFF, le)?;
                let sec_base = entry_start + MPF_ENTRY_BYTES;
                let secondary_size = tiff_u32(tiff, sec_base + MPF_ENTRY_SIZE_OFF, le)? as usize;
                let rel_off = tiff_u32(tiff, sec_base + MPF_ENTRY_DATA_OFF, le)? as usize;
                return Some(MpfDirectorySummary {
                    primary_size,
                    secondary_offset: tiff_abs.checked_add(rel_off)?,
                    secondary_size,
                    image_count,
                });
            }
        }
        pos = p_end;
    }
    None
}

/// Recomputes CIPA DC-007 `MPF` (`APP2` `MPF\0`) `primary_size` and secondary image data offsets
/// in place after primary JPEG header modifications (`EXIF`, `XMP`, `ICC`, `COM`).
pub fn recompute_mpf_offsets_in_place(jpeg_bytes: &mut [u8]) -> bool {
    let total_len = jpeg_bytes.len();
    let Some(primary_end) = find_primary_jpeg_end(jpeg_bytes) else {
        return false;
    };
    let Ok(new_primary_u32) = u32::try_from(primary_end) else {
        return false;
    };
    let mut pos = JPEG_SOI.len();
    let mut updated = false;
    while pos + 4 <= primary_end {
        if jpeg_bytes[pos] != JPEG_MARKER_PREFIX {
            pos += 1;
            continue;
        }
        while pos < primary_end && jpeg_bytes[pos] == JPEG_MARKER_PREFIX {
            pos += 1;
        }
        let Some(&marker) = jpeg_bytes.get(pos) else {
            break;
        };
        pos += 1;
        if marker == JPEG_SOS_MARKER || marker == JPEG_EOI_MARKER {
            break;
        }
        if marker == 0x00
            || marker == JPEG_TEM_MARKER
            || (JPEG_RST0_MARKER..=JPEG_RST7_MARKER).contains(&marker)
        {
            continue;
        }
        let Some(seg_b) = jpeg_bytes.get(pos..pos + 2) else {
            break;
        };
        let seg_len = usize::from(u16::from_be_bytes([seg_b[0], seg_b[1]]));
        if seg_len < 2 || pos + seg_len > primary_end {
            break;
        }
        let p_start = pos + 2;
        let p_end = pos + seg_len;
        if marker == JPEG_APP2_MARKER
            && p_end >= p_start + MPF_PREFIX.len() + TIFF_HEADER_BYTES
            && &jpeg_bytes[p_start..p_start + MPF_PREFIX.len()] == MPF_PREFIX
        {
            let tiff_abs = p_start + MPF_PREFIX.len();
            let tiff = &mut jpeg_bytes[tiff_abs..p_end];
            if let Some((le, entry_start, imgs)) = locate_mpf_entries(tiff)
                && let Some(old_primary) = tiff_u32(tiff, entry_start + MPF_ENTRY_SIZE_OFF, le)
            {
                write_tiff_u32(tiff, entry_start + MPF_ENTRY_SIZE_OFF, new_primary_u32, le);
                let trailing = total_len.saturating_sub(primary_end);
                if imgs == 2 && trailing > JPEG_SOI.len() {
                    if let (Some(rel), Ok(sec_sz)) =
                        (primary_end.checked_sub(tiff_abs), u32::try_from(trailing))
                        && let Ok(rel_u32) = u32::try_from(rel)
                    {
                        let sec = entry_start + MPF_ENTRY_BYTES;
                        write_tiff_u32(tiff, sec + MPF_ENTRY_SIZE_OFF, sec_sz, le);
                        write_tiff_u32(tiff, sec + MPF_ENTRY_DATA_OFF, rel_u32, le);
                        updated = true;
                    }
                } else {
                    let delta = i64::from(new_primary_u32) - i64::from(old_primary);
                    let mut all_ok = true;
                    for i in 1..imgs {
                        let field = entry_start + i * MPF_ENTRY_BYTES + MPF_ENTRY_DATA_OFF;
                        if let Some(old_off) = tiff_u32(tiff, field, le)
                            && old_off > 0
                        {
                            if let Ok(new_off) = u32::try_from(i64::from(old_off) + delta) {
                                write_tiff_u32(tiff, field, new_off, le);
                            } else {
                                all_ok = false;
                            }
                        }
                    }
                    updated |= all_ok;
                }
            }
        }
        pos = p_end;
    }
    updated
}

fn extract_gain_map_metadata_from_jpeg(secondary_jpeg: &[u8]) -> Option<IsoGainMapParams> {
    if !secondary_jpeg.starts_with(&JPEG_SOI) {
        return None;
    }
    let mut xmp_fallback: Option<IsoGainMapParams> = None;
    let mut pos = JPEG_SOI.len();
    while pos + 4 <= secondary_jpeg.len() {
        if secondary_jpeg[pos] != JPEG_MARKER_PREFIX {
            pos += 1;
            continue;
        }
        while pos < secondary_jpeg.len() && secondary_jpeg[pos] == JPEG_MARKER_PREFIX {
            pos += 1;
        }
        let &marker = secondary_jpeg.get(pos)?;
        pos += 1;
        if marker == JPEG_SOS_MARKER || marker == JPEG_EOI_MARKER {
            break;
        }
        if marker == 0x00
            || marker == JPEG_TEM_MARKER
            || (JPEG_RST0_MARKER..=JPEG_RST7_MARKER).contains(&marker)
        {
            continue;
        }
        let seg_b = secondary_jpeg.get(pos..pos + 2)?;
        let seg_len = usize::from(u16::from_be_bytes([seg_b[0], seg_b[1]]));
        if seg_len < 2 || pos + seg_len > secondary_jpeg.len() {
            break;
        }
        let payload = &secondary_jpeg[pos + 2..pos + seg_len];
        if marker == JPEG_APP2_MARKER
            && let Some(iso_body) = payload.strip_prefix(ISO_21496_NAMESPACE)
            && iso_body.len() >= ISO_21496_MIN_FULL_PAYLOAD
            && let Ok(params) = IsoGainMapParams::from_iso21496_bytes(iso_body)
        {
            return Some(params);
        }
        if marker == JPEG_APP1_MARKER
            && xmp_fallback.is_none()
            && let Some(xmp_body) = payload.strip_prefix(XMP_PREFIX)
            && let Ok(xmp_str) = std::str::from_utf8(xmp_body)
        {
            xmp_fallback = IsoGainMapParams::from_hdrgm_xmp(xmp_str);
        }
        pos += seg_len;
    }
    xmp_fallback
}

/// Extracts the secondary gain-map JPEG slice and ISO/TS 21496-1 (or `hdrgm` XMP) metadata from
/// an Ultra HDR JPEG (`MPF` multi-picture stream).
#[must_use]
pub fn extract_jpeg_gain_map(jpeg_bytes: &[u8]) -> Option<ExtractedJpegGainMap<'_>> {
    let primary_end = find_primary_jpeg_end(jpeg_bytes)?;
    let secondary_slice = if let Some(mpf) = inspect_jpeg_mpf(jpeg_bytes) {
        let end = mpf.secondary_offset.checked_add(mpf.secondary_size)?;
        jpeg_bytes
            .get(mpf.secondary_offset..end)
            .filter(|s| s.starts_with(&JPEG_SOI))
            .or_else(|| {
                let tail = jpeg_bytes.get(primary_end..)?;
                let sec_end = find_primary_jpeg_end(tail)?;
                Some(&tail[..sec_end])
            })?
    } else {
        let tail = jpeg_bytes.get(primary_end..)?;
        let sec_end = find_primary_jpeg_end(tail)?;
        &tail[..sec_end]
    };
    let params = extract_gain_map_metadata_from_jpeg(secondary_slice)?;
    Some(ExtractedJpegGainMap {
        primary_end,
        secondary_jpeg: secondary_slice,
        params,
    })
}

#[inline]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded image dimensions fit in f32 and non-negative clamped indices fit in usize"
)]
fn sample_gain_map_bilinear(gm: &DecodedGainMap, u: f32, v: f32) -> [f32; 3] {
    let (gw, gh) = (gm.width as usize, gm.height as usize);
    let gx = (u * (gw as f32) - 0.5).clamp(0.0, (gw - 1) as f32);
    let gy = (v * (gh as f32) - 0.5).clamp(0.0, (gh - 1) as f32);
    let x0 = (gx.floor() as usize).min(gw - 1);
    let y0 = (gy.floor() as usize).min(gh - 1);
    let x1 = (x0 + 1).min(gw - 1);
    let y1 = (y0 + 1).min(gh - 1);
    let (fx, fy) = (gx - (x0 as f32), gy - (y0 as f32));
    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;
    if gm.channels == 1 {
        let g = w00 * gm.samples[y0 * gw + x0]
            + w10 * gm.samples[y0 * gw + x1]
            + w01 * gm.samples[y1 * gw + x0]
            + w11 * gm.samples[y1 * gw + x1];
        [g; 3]
    } else {
        let fetch = |x: usize, y: usize, c: usize| gm.samples[(y * gw + x) * 3 + c];
        std::array::from_fn(|c| {
            w00 * fetch(x0, y0, c)
                + w10 * fetch(x1, y0, c)
                + w01 * fetch(x0, y1, c)
                + w11 * fetch(x1, y1, c)
        })
    }
}

/// Reconstructs scene-linear HDR RGB pixels from linear base-rendition RGB and an ISO/TS 21496-1
/// [`DecodedGainMap`] (`C_hdr = (C_base + k_base) * 2^(w * log2_gain) - k_alt`).
///
/// # Errors
///
/// Returns an error if dimensions are zero, channel count is not `1` or `3`, or buffer lengths mismatch.
#[expect(
    clippy::cast_precision_loss,
    reason = "pixel coordinates fit in f32 for bilinear normalized UV sampling"
)]
pub fn reconstruct_hdr_linear_rgb(
    base_linear: &[[f32; 3]],
    base_width: u32,
    base_height: u32,
    gain_map: &DecodedGainMap,
    target_headroom_stops: Option<f32>,
) -> Result<Vec<[f32; 3]>, GainMapError> {
    if base_width == 0 || base_height == 0 || gain_map.width == 0 || gain_map.height == 0 {
        return Err(GainMapError::InvalidDimensions(
            "HDR gain-map reconstruction dimensions must be positive".to_owned(),
        ));
    }
    if !matches!(gain_map.channels, 1 | 3) {
        return Err(GainMapError::InvalidDimensions(format!(
            "unsupported gain-map channel count {} (expected 1 or 3)",
            gain_map.channels
        )));
    }
    let (bw, bh) = (base_width as usize, base_height as usize);
    let expected_base = bw
        .checked_mul(bh)
        .ok_or_else(|| GainMapError::InvalidDimensions("base pixel count overflow".to_owned()))?;
    if base_linear.len() != expected_base {
        return Err(GainMapError::InvalidDimensions(
            "base_linear pixel count does not match base_width × base_height".to_owned(),
        ));
    }
    let expected_gm = (gain_map.width as usize)
        .checked_mul(gain_map.height as usize)
        .and_then(|px| px.checked_mul(usize::from(gain_map.channels)))
        .ok_or_else(|| {
            GainMapError::InvalidDimensions("gain-map sample count overflow".to_owned())
        })?;
    if gain_map.samples.len() != expected_gm {
        return Err(GainMapError::InvalidDimensions(
            "gain_map sample count mismatch".to_owned(),
        ));
    }

    let p = &gain_map.params;
    let weight = p.weight_for_target_headroom(target_headroom_stops);
    let inv_gamma = p.gamma.map(|g| 1.0 / g.max(MIN_GAMMA));
    let span = std::array::from_fn::<f32, 3, _>(|c| p.gain_map_max[c] - p.gain_map_min[c]);
    let unit_gamma = inv_gamma.iter().all(|&ig| (ig - 1.0).abs() <= 1.0e-5);
    let inv_w = 1.0 / (bw as f32);
    let inv_h = 1.0 / (bh as f32);

    let mut out = vec![[0.0_f32; 3]; bw * bh];
    let eval_row = |(py, dst_row): (usize, &mut [[f32; 3]])| {
        let v = ((py as f32) + 0.5) * inv_h;
        let src_row = &base_linear[py * bw..(py + 1) * bw];
        for (px, (dst, &base)) in dst_row.iter_mut().zip(src_row).enumerate() {
            let u = ((px as f32) + 0.5) * inv_w;
            let raw_g = sample_gain_map_bilinear(gain_map, u, v);
            *dst = std::array::from_fn(|c| {
                let gc = raw_g[c].clamp(0.0, 1.0);
                let glin = if unit_gamma {
                    gc
                } else {
                    gc.powf(inv_gamma[c])
                };
                let log2_gain = weight * (p.gain_map_min[c] + span[c] * glin);
                let bc = if base[c].is_finite() {
                    base[c].max(0.0)
                } else {
                    0.0
                };
                if log2_gain.abs() <= 1.0e-7
                    && (p.base_offset[c] - p.alternate_offset[c]).abs() <= 1.0e-7
                {
                    bc
                } else {
                    ((bc + p.base_offset[c]) * log2_gain.exp2() - p.alternate_offset[c]).max(0.0)
                }
            });
        }
    };

    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    out.par_chunks_exact_mut(bw).enumerate().for_each(eval_row);
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    for pair in out.chunks_exact_mut(bw).enumerate() {
        eval_row(pair);
    }
    Ok(out)
}
