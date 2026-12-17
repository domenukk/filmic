//! Thin `filmic_engine` bridge onto the standalone [`img_meta`] crate plus software exposure &
//! multi-exposure EV fallback helpers exposed via `flutter_rust_bridge`.

use serde::{Deserialize, Serialize};

use super::{
    exif_xmp::{CaptureTimestamp, extract_gps_from_photo_xmp},
    gps::GpsCoordinates,
};
use crate::{
    constants::clamp_ordered_f32,
    pipeline::{
        dng::{CFA_PATTERN_TAG, CFA_REPEAT_PATTERN_DIM_TAG, xmp_update::is_true_adobe_dng},
        dng_inspect::{
            PHOTOMETRIC_CFA, PHOTOMETRIC_LINEAR_RAW, TIFF_TAG_MAKE,
            TIFF_TAG_PHOTOMETRIC_INTERPRETATION,
        },
        multi_exposure::MultiExposureBlendMode,
    },
    recipe::FilmRecipe,
};

const BORDER_COMMENT_PREFIX: &str = "FILMIC-BORDER:";
const FUJI_RAF_MAGIC: &[u8] = b"FUJIFILMCCD-RAW ";
const OLYMPUS_ORF_IIRO_MAGIC: &[u8] = b"IIRO";
const OLYMPUS_ORF_IIRS_MAGIC: &[u8] = b"IIRS";
const OLYMPUS_ORF_MMOR_MAGIC: &[u8] = b"MMOR";
const PANASONIC_RW2_MAGIC: &[u8] = b"IIU\0";
const MINOLTA_MRW_MAGIC: &[u8] = b"\0MRM";
const CANON_CRW_HEA_OFFSET: usize = 6;
const CANON_CRW_HEA_END: usize = 14;
const CANON_CRW_MAGIC: &[u8] = b"HEAPCCDR";
const CANON_CR2_TIFF_LE_PREFIX: &[u8] = b"II*\0";
const CANON_CR2_SIG_OFFSET: usize = 8;
const CANON_CR2_SIG_END: usize = 10;
const CANON_CR2_MAGIC: &[u8] = b"CR";
const ISOBMFF_BRAND_OFFSET: usize = 4;
const ISOBMFF_CR3_END: usize = 12;
const CANON_CR3_FTYP_MAGIC: &[u8] = b"ftypcrx ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RawContainerFormat {
    Dng,
    Cr2,
    Cr3,
    Crw,
    Nef,
    Arw,
    Orf,
    Rw2,
    Raf,
    Pef,
    Srw,
    Mrw,
}

impl RawContainerFormat {
    const fn extension_with_dot(self) -> &'static str {
        match self {
            Self::Dng => ".dng",
            Self::Cr2 => ".cr2",
            Self::Cr3 => ".cr3",
            Self::Crw => ".crw",
            Self::Nef => ".nef",
            Self::Arw => ".arw",
            Self::Orf => ".orf",
            Self::Rw2 => ".rw2",
            Self::Raf => ".raf",
            Self::Pef => ".pef",
            Self::Srw => ".srw",
            Self::Mrw => ".mrw",
        }
    }

    const fn original_suffix(self) -> &'static str {
        match self {
            Self::Dng => "_original.dng",
            Self::Cr2 => "_original.cr2",
            Self::Cr3 => "_original.cr3",
            Self::Crw => "_original.crw",
            Self::Nef => "_original.nef",
            Self::Arw => "_original.arw",
            Self::Orf => "_original.orf",
            Self::Rw2 => "_original.rw2",
            Self::Raf => "_original.raf",
            Self::Pef => "_original.pef",
            Self::Srw => "_original.srw",
            Self::Mrw => "_original.mrw",
        }
    }

    const fn mime_type(self) -> &'static str {
        match self {
            Self::Dng => "image/x-adobe-dng",
            Self::Cr2 => "image/x-canon-cr2",
            Self::Cr3 => "image/x-canon-cr3",
            Self::Crw => "image/x-canon-crw",
            Self::Nef => "image/x-nikon-nef",
            Self::Arw => "image/x-sony-arw",
            Self::Orf => "image/x-olympus-orf",
            Self::Rw2 => "image/x-panasonic-rw2",
            Self::Raf => "image/x-fuji-raf",
            Self::Pef => "image/x-pentax-pef",
            Self::Srw => "image/x-samsung-srw",
            Self::Mrw => "image/x-minolta-mrw",
        }
    }
}

fn sniff_tiff_vendor_raw(bytes: &[u8]) -> Option<RawContainerFormat> {
    if is_true_adobe_dng(bytes) {
        return Some(RawContainerFormat::Dng);
    }
    let tags = img_meta::parse_tiff_ifd_tags(bytes).ok()?;
    let mut has_raw_sensor_ifd = false;
    let mut make_upper = String::new();
    for tag in &tags {
        match tag.tag {
            TIFF_TAG_PHOTOMETRIC_INTERPRETATION => {
                if tag
                    .value
                    .first_uint()
                    .is_some_and(|v| v == PHOTOMETRIC_CFA || v == PHOTOMETRIC_LINEAR_RAW)
                {
                    has_raw_sensor_ifd = true;
                }
            }
            CFA_PATTERN_TAG | CFA_REPEAT_PATTERN_DIM_TAG => {
                has_raw_sensor_ifd = true;
            }
            TIFF_TAG_MAKE if make_upper.is_empty() => {
                if let img_meta::TiffTagValue::Ascii(s) = &tag.value {
                    make_upper = s.trim().to_ascii_uppercase();
                }
            }
            _ => {}
        }
    }
    if !has_raw_sensor_ifd {
        return None;
    }
    if make_upper.contains("NIKON") {
        Some(RawContainerFormat::Nef)
    } else if make_upper.contains("SONY") {
        Some(RawContainerFormat::Arw)
    } else if make_upper.contains("PENTAX") || make_upper.contains("RICOH") {
        Some(RawContainerFormat::Pef)
    } else if make_upper.contains("SAMSUNG") {
        Some(RawContainerFormat::Srw)
    } else if make_upper.contains("CANON") {
        Some(RawContainerFormat::Cr2)
    } else if make_upper.contains("OLYMPUS") || make_upper.contains("OM DIGITAL") {
        Some(RawContainerFormat::Orf)
    } else if make_upper.contains("PANASONIC") {
        Some(RawContainerFormat::Rw2)
    } else {
        Some(RawContainerFormat::Dng)
    }
}

fn sniff_raw_container(bytes: &[u8]) -> Option<RawContainerFormat> {
    if bytes.starts_with(FUJI_RAF_MAGIC) {
        return Some(RawContainerFormat::Raf);
    }
    if bytes.starts_with(OLYMPUS_ORF_IIRO_MAGIC)
        || bytes.starts_with(OLYMPUS_ORF_IIRS_MAGIC)
        || bytes.starts_with(OLYMPUS_ORF_MMOR_MAGIC)
    {
        return Some(RawContainerFormat::Orf);
    }
    if bytes.starts_with(PANASONIC_RW2_MAGIC) {
        return Some(RawContainerFormat::Rw2);
    }
    if bytes.starts_with(MINOLTA_MRW_MAGIC) {
        return Some(RawContainerFormat::Mrw);
    }
    if bytes.len() >= CANON_CRW_HEA_END
        && &bytes[0..2] == b"II"
        && &bytes[CANON_CRW_HEA_OFFSET..CANON_CRW_HEA_END] == CANON_CRW_MAGIC
    {
        return Some(RawContainerFormat::Crw);
    }
    if bytes.len() >= ISOBMFF_CR3_END
        && &bytes[ISOBMFF_BRAND_OFFSET..ISOBMFF_CR3_END] == CANON_CR3_FTYP_MAGIC
    {
        return Some(RawContainerFormat::Cr3);
    }
    if bytes.len() >= CANON_CR2_SIG_END
        && bytes.starts_with(CANON_CR2_TIFF_LE_PREFIX)
        && &bytes[CANON_CR2_SIG_OFFSET..CANON_CR2_SIG_END] == CANON_CR2_MAGIC
    {
        return Some(RawContainerFormat::Cr2);
    }
    if img_meta::inspect_container(bytes).kind == img_meta::ContainerKind::Tiff {
        return sniff_tiff_vendor_raw(bytes);
    }
    None
}

/// Strongly-typed camera EXIF fields extracted solely from tags physically present in an image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ParsedPhotoExifInfo {
    /// Camera manufacturer (`Make = 0x010F`), when non-empty.
    pub make: Option<String>,
    /// Camera model (`Model = 0x0110`), when non-empty.
    pub model: Option<String>,
    /// Lens model (`LensModel = 0xA434`), when non-empty.
    pub lens_model: Option<String>,
    /// Aperture f-number (`FNumber = 0x829D` or `ApertureValue = 0x9202`).
    pub aperture_f_number: Option<f64>,
    /// Positive ISO speed (`ISOSpeedRatings = 0x8827` or `RecommendedExposureIndex = 0x8832`).
    pub iso: Option<u32>,
    /// Exposure duration in seconds (`ExposureTime = 0x829A`).
    pub shutter_speed_s: Option<f64>,
    /// Physical focal length in millimeters (`FocalLength = 0x920A`).
    pub focal_length_mm: Option<f64>,
    /// 35mm-equivalent focal length in millimeters (`FocalLengthIn35mmFilm = 0xA405`).
    pub focal_length_35mm_equiv: Option<f64>,
    /// Effective focal length preferring `focal_length_35mm_equiv` over `focal_length_mm`.
    pub effective_focal_length_mm: Option<f64>,
    /// Civil capture timestamp (`DateTimeOriginal` + `OffsetTimeOriginal` + `SubSecTimeOriginal`).
    pub capture_timestamp: Option<CaptureTimestamp>,
    /// Geographic coordinates from EXIF GPS IFD or embedded Filmic XMP.
    pub gps: Option<GpsCoordinates>,
}

/// Zero-decode container identity and pixel dimensions parsed via [`img_meta`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncodedImageHeaderInfo {
    /// Canonical dot-prefixed file extension (`".jpg"`, `".webp"`, `".jxl"`, `".png"`, `".tif"`, `".bmp"`).
    pub ext: String,
    /// Suffix used for sidecar ungraded originals (`"_original.jpg"`, `"_original.jxl"`, etc.).
    pub original_suffix: String,
    /// Canonical IANA MIME type (`"image/jpeg"`, `"image/webp"`, `"image/jxl"`, etc.).
    pub mime_type: String,
    /// Header pixel width (`0` when dimensions cannot be determined from header bytes).
    pub width: u32,
    /// Header pixel height (`0` when dimensions cannot be determined from header bytes).
    pub height: u32,
    /// True iff `bytes` begins with the JPEG `0xFFD8` Start-of-Image marker.
    pub is_jpeg: bool,
}

/// Inspects EXIF optical, exposure, camera identity, civil timestamp, and GPS metadata via [`img_meta`].
#[must_use]
pub fn inspect_photo_exif_bytes(bytes: &[u8]) -> ParsedPhotoExifInfo {
    let parsed = img_meta::inspect_exif(bytes);
    let capture_timestamp = parsed.timestamp.map(|ts| CaptureTimestamp {
        unix_epoch_ms: ts.unix_epoch_ms,
        utc_offset_minutes: ts.utc_offset_minutes,
    });
    let gps = parsed
        .gps
        .and_then(|g| GpsCoordinates::new(g.latitude_deg, g.longitude_deg, g.altitude_m).ok())
        .or_else(|| extract_gps_from_photo_xmp(bytes));
    ParsedPhotoExifInfo {
        make: parsed.make,
        model: parsed.model,
        lens_model: parsed.lens_model,
        aperture_f_number: parsed.aperture_f_number,
        iso: parsed.iso,
        shutter_speed_s: parsed.shutter_speed_s,
        focal_length_mm: parsed.focal_length_mm,
        focal_length_35mm_equiv: parsed.focal_length_35mm_equiv,
        effective_focal_length_mm: parsed.effective_focal_length_mm,
        capture_timestamp,
        gps,
    }
}

/// Sniffs image container magic bytes and header pixel dimensions `(width, height)` via [`img_meta`].
#[must_use]
pub fn inspect_encoded_image_header(bytes: &[u8]) -> EncodedImageHeaderInfo {
    let hdr = img_meta::inspect_container(bytes);
    if let Some(raw_fmt) = sniff_raw_container(bytes) {
        return EncodedImageHeaderInfo {
            ext: raw_fmt.extension_with_dot().to_owned(),
            original_suffix: raw_fmt.original_suffix().to_owned(),
            mime_type: raw_fmt.mime_type().to_owned(),
            width: hdr.width,
            height: hdr.height,
            is_jpeg: false,
        };
    }
    EncodedImageHeaderInfo {
        ext: hdr.kind.extension_with_dot().to_owned(),
        original_suffix: hdr.kind.original_suffix().to_owned(),
        mime_type: hdr.kind.mime_type().to_owned(),
        width: hdr.width,
        height: hdr.height,
        is_jpeg: hdr.is_jpeg(),
    }
}

/// Splices a `FILMIC-BORDER:<stock>|ROLL #<n>|<dx>` JPEG `COM` (`0xFFFE`) segment via [`img_meta`].
#[must_use]
pub fn inject_jpeg_border_comment_for_roll(
    jpeg_bytes: &[u8],
    stock_name: &str,
    roll_number: u32,
    dx_frame_label: &str,
) -> Vec<u8> {
    let comment =
        format!("{BORDER_COMMENT_PREFIX}{stock_name}|ROLL #{roll_number}|{dx_frame_label}");
    img_meta::inject_jpeg_comment(jpeg_bytes, &comment)
}

/// Applies software shutter/ISO EV and high-ISO grain compensation in Rust when camera hardware
/// lacks manual control over one or both exposure axes.
#[must_use]
pub fn apply_software_manual_exposure_fallback(
    mut target: FilmRecipe,
    hw_handles_shutter: bool,
    hw_handles_iso: bool,
    native_stock_iso: u32,
    shutter_speed_s: f64,
) -> FilmRecipe {
    const BASE_SHUTTER_S: f64 = 1.0 / 125.0;
    const MIN_SAFE_ISO: u32 = 25;
    const MAX_SAFE_ISO: u32 = 25_600;
    const MIN_SHUTTER_S: f64 = 1.0 / 32_000.0;
    const MAX_SHUTTER_S: f64 = 30.0;
    const ISO_AXIS_WEIGHT: f64 = 0.5;
    const MANUAL_EV_DAMPING: f64 = 0.65;
    const HIGH_ISO_GRAIN_PER_STOP: f64 = 0.04;
    const MAX_HIGH_ISO_GRAIN_BOOST: f64 = 0.25;
    const MIN_EXPOSURE_EV: f32 = -4.0;
    const MAX_EXPOSURE_EV: f32 = 4.0;

    if hw_handles_shutter && hw_handles_iso {
        return target;
    }

    let base_iso = f64::from(native_stock_iso.clamp(MIN_SAFE_ISO, MAX_SAFE_ISO));
    let safe_shutter = if shutter_speed_s.is_finite() {
        shutter_speed_s.clamp(MIN_SHUTTER_S, MAX_SHUTTER_S)
    } else {
        BASE_SHUTTER_S
    };
    let safe_iso = f64::from(target.iso.clamp(MIN_SAFE_ISO, MAX_SAFE_ISO));
    let shutter_ev = if hw_handles_shutter {
        0.0
    } else {
        (safe_shutter / BASE_SHUTTER_S).log2()
    };
    let iso_ev = if hw_handles_iso {
        0.0
    } else {
        (safe_iso / base_iso).log2()
    };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded EV offset fits f32"
    )]
    let manual_ev_offset = ((shutter_ev + iso_ev * ISO_AXIS_WEIGHT) * MANUAL_EV_DAMPING) as f32;
    target.exposure_compensation = clamp_ordered_f32(
        target.exposure_compensation + manual_ev_offset,
        MIN_EXPOSURE_EV,
        MAX_EXPOSURE_EV,
    );
    if !hw_handles_iso && safe_iso > base_iso {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "[0.0, 0.25] grain boost fits f32"
        )]
        let boost = ((safe_iso / base_iso).log2() * HIGH_ISO_GRAIN_PER_STOP)
            .clamp(0.0, MAX_HIGH_ISO_GRAIN_BOOST) as f32;
        target.grain_amount = clamp_ordered_f32(target.grain_amount + boost, 0.0, 1.0);
    }
    target
}

/// Computes the EV energy-conservation offset for a `frame_count` multi-exposure stack.
#[must_use]
pub fn compute_multi_exposure_ev_offset(
    frame_count: u32,
    auto_ev: bool,
    blend_mode: MultiExposureBlendMode,
) -> f64 {
    let log2_n = f64::from(frame_count.max(1)).log2();
    match blend_mode {
        MultiExposureBlendMode::Average => -log2_n,
        MultiExposureBlendMode::Additive => {
            if auto_ev {
                -log2_n
            } else {
                0.0
            }
        }
        MultiExposureBlendMode::Screen => -0.5 * log2_n,
        MultiExposureBlendMode::Darken => 0.35 * log2_n,
        MultiExposureBlendMode::Multiply => 0.45 * log2_n,
        MultiExposureBlendMode::Lighten | MultiExposureBlendMode::Photometric => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::{api::export_synthetic_raw_dng, scopes::SyntheticScenePreset};

    fn make_minimal_rgb_tiff() -> Vec<u8> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        let mut enc = tiff::encoder::TiffEncoder::new(&mut cursor).expect("tiff encoder");
        enc.write_image::<tiff::encoder::colortype::RGB8>(4, 3, &[128_u8; 36])
            .expect("write rgb8 tiff");
        cursor.into_inner()
    }

    #[test]
    fn sniffs_dng_and_proprietary_raw_headers_without_misclassifying_rgb_tiff() {
        let dng = export_synthetic_raw_dng(
            SyntheticScenePreset::ColorCheckerStudio,
            32,
            24,
            200,
            1.0 / 125.0,
            1.2,
        )
        .expect("synthetic dng");
        let dng_hdr = inspect_encoded_image_header(&dng);
        assert_eq!(dng_hdr.ext, ".dng");
        assert_eq!(dng_hdr.mime_type, "image/x-adobe-dng");
        assert!(!dng_hdr.is_jpeg);

        let rgb_tiff = make_minimal_rgb_tiff();
        let tiff_hdr = inspect_encoded_image_header(&rgb_tiff);
        assert_eq!(tiff_hdr.ext, ".tif");
        assert_eq!(tiff_hdr.mime_type, "image/tiff");

        let raf = b"FUJIFILMCCD-RAW 0201FF393501X-T4";
        let raf_hdr = inspect_encoded_image_header(raf);
        assert_eq!(raf_hdr.ext, ".raf");
        assert_eq!(raf_hdr.mime_type, "image/x-fuji-raf");

        let orf = b"IIRO\x08\x00\x00\x00\x00\x00";
        let orf_hdr = inspect_encoded_image_header(orf);
        assert_eq!(orf_hdr.ext, ".orf");
        assert_eq!(orf_hdr.mime_type, "image/x-olympus-orf");

        let rw2 = b"IIU\x00\x18\x00\x00\x00\x88\xE7\x74\xD8";
        let rw2_hdr = inspect_encoded_image_header(rw2);
        assert_eq!(rw2_hdr.ext, ".rw2");
        assert_eq!(rw2_hdr.mime_type, "image/x-panasonic-rw2");

        let cr2 = b"II*\x00\x10\x00\x00\x00CR\x02\x00\x00\x00\x00\x00";
        let cr2_hdr = inspect_encoded_image_header(cr2);
        assert_eq!(cr2_hdr.ext, ".cr2");
        assert_eq!(cr2_hdr.mime_type, "image/x-canon-cr2");

        let cr3 = b"\x00\x00\x00\x18ftypcrx \x00\x00\x00\x01crx isom";
        let cr3_hdr = inspect_encoded_image_header(cr3);
        assert_eq!(cr3_hdr.ext, ".cr3");
        assert_eq!(cr3_hdr.mime_type, "image/x-canon-cr3");
    }

    #[test]
    fn sniffs_real_multi_vendor_raw_corpus_when_present() {
        let corpus_dir =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../captures/raw_corpus");
        if !corpus_dir.is_dir() {
            return;
        }
        let cases = [
            ("canon_eos_6d.cr2", ".cr2", "image/x-canon-cr2"),
            ("playraw_birthday_lowlight.nef", ".nef", "image/x-nikon-nef"),
            ("sony_a7s.arw", ".arw", "image/x-sony-arw"),
            ("olympus_em10.orf", ".orf", "image/x-olympus-orf"),
            (
                "playraw_sunset_portrait_rw2.rw2",
                ".rw2",
                "image/x-panasonic-rw2",
            ),
            ("ricoh_gr_ii.dng", ".dng", "image/x-adobe-dng"),
        ];
        for (filename, expected_ext, expected_mime) in cases {
            let path = corpus_dir.join(filename);
            if !path.is_file() {
                continue;
            }
            let bytes = std::fs::read(&path).expect("read corpus raw");
            let hdr = inspect_encoded_image_header(&bytes);
            assert_eq!(hdr.ext, expected_ext, "wrong ext for {filename}");
            assert_eq!(hdr.mime_type, expected_mime, "wrong mime for {filename}");
        }
    }
}
