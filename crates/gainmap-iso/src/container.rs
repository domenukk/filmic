//! Ultra HDR JPEG (`MPF` + `APP2` `urn:iso:std:iso:ts:21496:-1` + primary `Container:Directory`
//! & `hdrgm:Version="1.0"` XMP) container muxing and detection.

use crate::{
    GainMapError, ISO_GAIN_MAP_OFFSET, SynthesizedGainMap,
    decode::{ISO_21496_NAMESPACE, MPF_PREFIX, XMP_PREFIX, find_primary_jpeg_end},
};

const JPEG_SOI: [u8; 2] = [0xFF, 0xD8];
const JPEG_APP1: [u8; 2] = [0xFF, 0xE1];
const JPEG_APP2: [u8; 2] = [0xFF, 0xE2];
const GAIN_MAP_JPEG_QUALITY: u8 = 90;

const HDRGM_NS_URI: &str = "http://ns.adobe.com/hdr-gain-map/1.0/";
const GCONTAINER_NS_URI: &str = "http://ns.google.com/photos/1.0/container/";
const GITEM_NS_URI: &str = "http://ns.google.com/photos/1.0/container/item/";
const RDF_NS_URI: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";

fn build_jpeg_segment(marker: [u8; 2], prefix: &[u8], body: &[u8]) -> Option<Vec<u8>> {
    let seg_len =
        u16::try_from(2_usize.checked_add(prefix.len())?.checked_add(body.len())?).ok()?;
    let mut out = Vec::with_capacity(2 + usize::from(seg_len));
    out.extend_from_slice(&marker);
    out.extend_from_slice(&seg_len.to_be_bytes());
    out.extend_from_slice(prefix);
    out.extend_from_slice(body);
    Some(out)
}

/// Formats the Ultra HDR v1.0 primary XMP `<rdf:Description>` block containing
/// `hdrgm:Version="1.0"` and `<Container:Directory>` (`Primary` + `GainMap` with `Item:Length`).
fn build_ultrahdr_rdf_description(gain_map_jpeg_len: usize) -> String {
    format!(
        "<rdf:Description rdf:about=\"\" \
xmlns:hdrgm=\"{HDRGM_NS_URI}\" \
xmlns:Container=\"{GCONTAINER_NS_URI}\" \
xmlns:Item=\"{GITEM_NS_URI}\" \
hdrgm:Version=\"1.0\">\
<Container:Directory><rdf:Seq>\
<rdf:li rdf:parseType=\"Resource\">\
<Container:Item Item:Semantic=\"Primary\" Item:Mime=\"image/jpeg\"/>\
</rdf:li>\
<rdf:li rdf:parseType=\"Resource\">\
<Container:Item Item:Semantic=\"GainMap\" Item:Mime=\"image/jpeg\" Item:Length=\"{gain_map_jpeg_len}\"/>\
</rdf:li>\
</rdf:Seq></Container:Directory>\
</rdf:Description>"
    )
}

fn strip_existing_ultrahdr_description(xmp: &str) -> String {
    // If an earlier Ultra HDR `<rdf:Description ... Container:Directory ... </rdf:Description>`
    // block exists, replace it cleanly so `Item:Length` is always fresh and never duplicated.
    let Some(dir_pos) = xmp.find("<Container:Directory>") else {
        return xmp.to_owned();
    };
    let Some(desc_start) = xmp[..dir_pos].rfind("<rdf:Description") else {
        return xmp.to_owned();
    };
    let close_tag = "</rdf:Description>";
    let Some(rel_end) = xmp[dir_pos..].find(close_tag) else {
        return xmp.to_owned();
    };
    let desc_end = dir_pos + rel_end + close_tag.len();
    // Only strip when that `<rdf:Description>` is dedicated to Ultra HDR (not carrying other tags).
    let block = &xmp[desc_start..desc_end];
    if block.contains("filmic:") || block.contains("exif:") || block.contains("xmp:") {
        let dir_close = "</Container:Directory>";
        if let Some(d_end) = xmp[dir_pos..].find(dir_close) {
            let mut merged = String::with_capacity(xmp.len());
            merged.push_str(&xmp[..dir_pos]);
            merged.push_str(&xmp[dir_pos + d_end + dir_close.len()..]);
            return merged;
        }
        return xmp.to_owned();
    }
    let mut cleaned = String::with_capacity(xmp.len());
    cleaned.push_str(&xmp[..desc_start]);
    cleaned.push_str(&xmp[desc_end..]);
    cleaned
}

/// Builds or merges a spec-valid Google Ultra HDR v1.0 primary XMP packet containing
/// `hdrgm:Version="1.0"`, `Container:Directory`, `Item:Semantic="Primary"`,
/// `Item:Semantic="GainMap"`, and `Item:Length`, while preserving all existing application/EXIF
/// `<rdf:Description>` entries.
#[must_use]
pub fn merge_ultrahdr_directory_into_xmp(
    existing_xmp: Option<&str>,
    gain_map_jpeg_len: usize,
) -> String {
    let desc = build_ultrahdr_rdf_description(gain_map_jpeg_len);
    if let Some(raw) = existing_xmp {
        let cleaned = strip_existing_ultrahdr_description(raw.trim_end_matches('\0'));
        if let Some(rdf_close) = cleaned.rfind("</rdf:RDF>") {
            let mut merged = String::with_capacity(cleaned.len() + desc.len());
            merged.push_str(&cleaned[..rdf_close]);
            merged.push_str(&desc);
            merged.push_str(&cleaned[rdf_close..]);
            return merged;
        }
    }
    format!(
        "<?xpacket begin=\"\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\
<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\
<rdf:RDF xmlns:rdf=\"{RDF_NS_URI}\">{desc}</rdf:RDF>\
</x:xmpmeta><?xpacket end=\"w\"?>"
    )
}

fn encode_gain_map_secondary_jpeg(gain_map: &SynthesizedGainMap) -> Result<Vec<u8>, GainMapError> {
    let iso_bytes = gain_map
        .to_iso_metadata()?
        .to_metadata()
        .map_err(|e| GainMapError::InvalidMetadata(e.to_string()))?;
    let h = gain_map.headroom_stops;
    let gm_xmp = format!(
        "<?xpacket begin=\"\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\
<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"{RDF_NS_URI}\">\
<rdf:Description rdf:about=\"\" xmlns:hdrgm=\"{HDRGM_NS_URI}\" \
hdrgm:Version=\"1.0\" hdrgm:GainMapMin=\"0.0000\" hdrgm:GainMapMax=\"{h:.4}\" \
hdrgm:Gamma=\"1.0000\" hdrgm:OffsetSDR=\"{ISO_GAIN_MAP_OFFSET:.6}\" \
hdrgm:OffsetHDR=\"{ISO_GAIN_MAP_OFFSET:.6}\" hdrgm:HDRCapacityMin=\"0.0000\" \
hdrgm:HDRCapacityMax=\"{h:.4}\" hdrgm:BaseRenditionIsHDR=\"False\"/>\
</rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
    );
    let mut raw_jpg = Vec::new();
    let w_u16 = u16::try_from(gain_map.width)
        .map_err(|_| GainMapError::InvalidDimensions("gain map width exceeds u16".to_owned()))?;
    let h_u16 = u16::try_from(gain_map.height)
        .map_err(|_| GainMapError::InvalidDimensions("gain map height exceeds u16".to_owned()))?;
    jpeg_encoder::Encoder::new(&mut raw_jpg, GAIN_MAP_JPEG_QUALITY)
        .encode(&gain_map.gray8, w_u16, h_u16, jpeg_encoder::ColorType::Luma)
        .map_err(|e| GainMapError::Encoding(e.to_string()))?;
    let xmp_seg = build_jpeg_segment(JPEG_APP1, XMP_PREFIX, gm_xmp.as_bytes())
        .ok_or_else(|| GainMapError::Container("gain map XMP segment overflow".to_owned()))?;
    let iso_seg =
        build_jpeg_segment(JPEG_APP2, ISO_21496_NAMESPACE, &iso_bytes).ok_or_else(|| {
            GainMapError::Container("gain map ISO 21496-1 segment overflow".to_owned())
        })?;
    let mut out = Vec::with_capacity(raw_jpg.len() + xmp_seg.len() + iso_seg.len());
    out.extend_from_slice(&JPEG_SOI);
    out.extend_from_slice(&xmp_seg);
    out.extend_from_slice(&iso_seg);
    out.extend_from_slice(&raw_jpg[JPEG_SOI.len()..]);
    Ok(out)
}

fn build_mpf_payload(
    primary_size: u32,
    secondary_offset_from_tiff: u32,
    secondary_size: u32,
) -> Vec<u8> {
    const MPF_PAYLOAD_LEN: usize = 82;
    const IFD_ENTRY_COUNT: u16 = 3;
    const TAG_MPF_VERSION: u16 = 0xB000;
    const TAG_NUMBER_OF_IMAGES: u16 = 0xB001;
    const TAG_MP_ENTRY: u16 = 0xB002;
    const TIFF_TYPE_LONG: u16 = 4;
    const TIFF_TYPE_UNDEFINED: u16 = 7;
    const MP_ENTRY_TABLE_OFFSET: u32 = 50;
    const MP_ENTRY_TABLE_BYTES: u32 = 32;
    const MP_ATTR_BASELINE_PRIMARY: u32 = 0x0003_0000;

    let mut tiff = Vec::with_capacity(MPF_PAYLOAD_LEN);
    tiff.extend_from_slice(&[b'I', b'I', 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00]);
    tiff.extend_from_slice(&IFD_ENTRY_COUNT.to_le_bytes());
    // Entry 0: MPFVersion = "0100" (UNDEFINED[4]).
    tiff.extend_from_slice(&TAG_MPF_VERSION.to_le_bytes());
    tiff.extend_from_slice(&TIFF_TYPE_UNDEFINED.to_le_bytes());
    tiff.extend_from_slice(&4_u32.to_le_bytes());
    tiff.extend_from_slice(b"0100");
    // Entry 1: NumberOfImages = 2 (LONG[1], CIPA DC-007 §5.2.3.2).
    tiff.extend_from_slice(&TAG_NUMBER_OF_IMAGES.to_le_bytes());
    tiff.extend_from_slice(&TIFF_TYPE_LONG.to_le_bytes());
    tiff.extend_from_slice(&1_u32.to_le_bytes());
    tiff.extend_from_slice(&2_u32.to_le_bytes());
    // Entry 2: MPEntry (UNDEFINED[32] at offset 50).
    tiff.extend_from_slice(&TAG_MP_ENTRY.to_le_bytes());
    tiff.extend_from_slice(&TIFF_TYPE_UNDEFINED.to_le_bytes());
    tiff.extend_from_slice(&MP_ENTRY_TABLE_BYTES.to_le_bytes());
    tiff.extend_from_slice(&MP_ENTRY_TABLE_OFFSET.to_le_bytes());
    // Next IFD offset = 0.
    tiff.extend_from_slice(&0_u32.to_le_bytes());
    // MPEntry[0]: primary SDR JPEG (data_offset must be 0 per CIPA DC-007 §5.2.3.3).
    tiff.extend_from_slice(&MP_ATTR_BASELINE_PRIMARY.to_le_bytes());
    tiff.extend_from_slice(&primary_size.to_le_bytes());
    tiff.extend_from_slice(&0_u32.to_le_bytes());
    tiff.extend_from_slice(&0_u32.to_le_bytes());
    // MPEntry[1]: secondary ISO 21496-1 gain-map JPEG.
    tiff.extend_from_slice(&0_u32.to_le_bytes());
    tiff.extend_from_slice(&secondary_size.to_le_bytes());
    tiff.extend_from_slice(&secondary_offset_from_tiff.to_le_bytes());
    tiff.extend_from_slice(&0_u32.to_le_bytes());
    tiff
}

/// Ensures `primary_jpeg` contains a single primary `APP1` XMP segment carrying Ultra HDR v1.0
/// `hdrgm:Version="1.0"` and `Container:Directory` (`Primary` + `GainMap` `Item:Length`), while
/// stripping any prior `MPF` / ISO 21496-1 `APP2` segments before re-embedding.
fn rewrite_primary_with_ultrahdr_xmp(
    base_jpeg: &[u8],
    gain_map_jpeg_len: usize,
) -> Result<(Vec<u8>, usize), GainMapError> {
    let primary_end = find_primary_jpeg_end(base_jpeg).unwrap_or(base_jpeg.len());
    let primary = &base_jpeg[..primary_end];
    let mut out = Vec::with_capacity(primary.len() + 512);
    out.extend_from_slice(&JPEG_SOI);

    let mut off = JPEG_SOI.len();
    let mut xmp_inserted = false;
    while off + 4 <= primary.len() && primary[off] == 0xFF {
        let marker = primary[off + 1];
        if !(0xE0..=0xEF).contains(&marker) && marker != 0xFE {
            break;
        }
        let seg_len = usize::from(u16::from_be_bytes([primary[off + 2], primary[off + 3]]));
        if seg_len < 2 || off + 2 + seg_len > primary.len() {
            break;
        }
        let next = off + 2 + seg_len;
        let payload = &primary[off + 4..next];
        if marker == JPEG_APP1[1] && payload.starts_with(XMP_PREFIX) {
            if !xmp_inserted {
                let old_xmp = std::str::from_utf8(&payload[XMP_PREFIX.len()..]).ok();
                let merged = merge_ultrahdr_directory_into_xmp(old_xmp, gain_map_jpeg_len);
                let xmp_seg = build_jpeg_segment(JPEG_APP1, XMP_PREFIX, merged.as_bytes())
                    .ok_or_else(|| {
                        GainMapError::Container(
                            "primary Ultra HDR XMP segment exceeds 64 KiB".to_owned(),
                        )
                    })?;
                out.extend_from_slice(&xmp_seg);
                xmp_inserted = true;
            }
        } else if marker == JPEG_APP2[1]
            && (payload.starts_with(MPF_PREFIX) || payload.starts_with(ISO_21496_NAMESPACE))
        {
            // Replaced below with fresh offsets.
        } else {
            out.extend_from_slice(&primary[off..next]);
        }
        off = next;
    }

    if !xmp_inserted {
        let fresh_xmp = merge_ultrahdr_directory_into_xmp(None, gain_map_jpeg_len);
        let xmp_seg =
            build_jpeg_segment(JPEG_APP1, XMP_PREFIX, fresh_xmp.as_bytes()).ok_or_else(|| {
                GainMapError::Container("primary Ultra HDR XMP segment overflow".to_owned())
            })?;
        out.extend_from_slice(&xmp_seg);
    }
    let mpf_insert_at = out.len();
    out.extend_from_slice(&primary[off..]);
    Ok((out, mpf_insert_at))
}

/// Embeds an ISO/TS 21496-1 Ultra HDR secondary gain-map JPEG, primary `Container:Directory` +
/// `hdrgm:Version="1.0"` XMP, and CIPA DC-007 `MPF` directory into `base_jpeg` without altering a
/// single primary DCT coefficient or EXIF/XMP/ICC tag.
///
/// # Errors
///
/// Returns [`GainMapError`] if `base_jpeg` is invalid, encoding fails, or container sizes overflow
/// `u32`.
pub fn embed_iso21496_in_jpeg(
    base_jpeg: &[u8],
    gain_map: &SynthesizedGainMap,
) -> Result<Vec<u8>, GainMapError> {
    if !base_jpeg.starts_with(&JPEG_SOI) {
        return Err(GainMapError::Container(
            "base_jpeg does not start with JPEG SOI".to_owned(),
        ));
    }
    let secondary_jpeg = encode_gain_map_secondary_jpeg(gain_map)?;
    let (primary_with_xmp, insert_at) =
        rewrite_primary_with_ultrahdr_xmp(base_jpeg, secondary_jpeg.len())?;
    let version_iso_seg = build_jpeg_segment(JPEG_APP2, ISO_21496_NAMESPACE, &[0x00, 0x00])
        .ok_or_else(|| {
            GainMapError::Container("primary ISO 21496-1 version segment failed".to_owned())
        })?;
    let dummy_mpf = build_mpf_payload(0, 0, 0);
    let mpf_seg_size = 4 + MPF_PREFIX.len() + dummy_mpf.len();
    let primary_total = primary_with_xmp
        .len()
        .checked_add(version_iso_seg.len())
        .and_then(|n| n.checked_add(mpf_seg_size))
        .ok_or_else(|| {
            GainMapError::Container("primary Ultra HDR JPEG size overflow".to_owned())
        })?;
    let mpf_tiff_start = insert_at + version_iso_seg.len() + 4 + MPF_PREFIX.len();
    let secondary_offset = primary_total
        .checked_sub(mpf_tiff_start)
        .ok_or_else(|| GainMapError::Container("MPF offset underflow".to_owned()))?;

    let mpf_payload = build_mpf_payload(
        u32::try_from(primary_total)
            .map_err(|_| GainMapError::Container("primary JPEG > 4 GiB".to_owned()))?,
        u32::try_from(secondary_offset)
            .map_err(|_| GainMapError::Container("secondary offset > 4 GiB".to_owned()))?,
        u32::try_from(secondary_jpeg.len())
            .map_err(|_| GainMapError::Container("secondary JPEG > 4 GiB".to_owned()))?,
    );
    let mpf_seg = build_jpeg_segment(JPEG_APP2, MPF_PREFIX, &mpf_payload)
        .ok_or_else(|| GainMapError::Container("MPF segment overflow".to_owned()))?;

    let mut out = Vec::with_capacity(primary_total + secondary_jpeg.len());
    out.extend_from_slice(&primary_with_xmp[..insert_at]);
    out.extend_from_slice(&version_iso_seg);
    out.extend_from_slice(&mpf_seg);
    out.extend_from_slice(&primary_with_xmp[insert_at..]);
    out.extend_from_slice(&secondary_jpeg);
    Ok(out)
}

/// Returns `true` if `jpeg_bytes` contains an ISO/TS 21496-1 `APP2` gain-map header.
#[must_use]
pub fn jpeg_has_iso21496_gain_map(jpeg_bytes: &[u8]) -> bool {
    jpeg_bytes
        .windows(ISO_21496_NAMESPACE.len())
        .any(|w| w == ISO_21496_NAMESPACE)
}
