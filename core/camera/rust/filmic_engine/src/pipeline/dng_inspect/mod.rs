mod non_bayer;

use std::{collections::BTreeMap, fmt::Write};

pub use dng_io::{
    TAG_PROFILE_GAIN_TABLE_MAP as TIFF_TAG_PROFILE_GAIN_TABLE_MAP,
    TAG_PROFILE_HUE_SAT_MAP_DATA_1 as TIFF_TAG_PROFILE_HUE_SAT_MAP_DATA_1,
    TAG_PROFILE_HUE_SAT_MAP_DATA_2 as TIFF_TAG_PROFILE_HUE_SAT_MAP_DATA_2,
    TAG_PROFILE_HUE_SAT_MAP_DIMS as TIFF_TAG_PROFILE_HUE_SAT_MAP_DIMS,
    TAG_PROFILE_HUE_SAT_MAP_ENCODING as TIFF_TAG_PROFILE_HUE_SAT_MAP_ENCODING,
    TAG_PROFILE_LOOK_TABLE_DATA as TIFF_TAG_PROFILE_LOOK_TABLE_DATA,
    TAG_PROFILE_LOOK_TABLE_DIMS as TIFF_TAG_PROFILE_LOOK_TABLE_DIMS,
    TAG_PROFILE_LOOK_TABLE_ENCODING as TIFF_TAG_PROFILE_LOOK_TABLE_ENCODING,
    TAG_PROFILE_NAME as TIFF_TAG_PROFILE_NAME,
    TAG_PROFILE_TONE_CURVE as TIFF_TAG_PROFILE_TONE_CURVE,
};
use img_meta::{TiffIfdScope, TiffParsedTag, TiffTagValue};
use serde::{Deserialize, Serialize};

use super::{
    cfa::BayerCfa,
    dng::{
        BLACK_LEVEL_TAG, CFA_PATTERN_TAG, CFA_REPEAT_PATTERN_DIM_TAG, DEFAULT_CROP_ORIGIN_TAG,
        DEFAULT_CROP_SIZE_TAG, DNG_CAMERA_MAKE, DNG_CAMERA_MODEL, DNG_VERSION_TAG,
        UNIQUE_CAMERA_MODEL_TAG, WHITE_LEVEL_TAG,
    },
    raw::RawWhiteBalance,
};
use crate::capture::{
    error::{CaptureError, CaptureErrorKind},
    transform::{PixelRect, PixelSize, TiffOrientation},
};

pub const DNG_DEFAULT_VERSION: [u8; 4] = [1, 4, 0, 0];
const DNG_DEFAULT_BIT_DEPTH: u16 = 16;
const DNG_CFA_REPEAT_DIM: [u16; 2] = [2, 2];
pub const DNG_XTRANS_REPEAT_DIM: [u16; 2] = [6, 6];
pub const DNG_LINEAR_RAW_REPEAT_DIM: [u16; 2] = [1, 1];
pub const CFA_PATTERN_XTRANS_6X6: &str = "X-Trans (6x6)";
pub const CFA_PATTERN_LINEAR_RAW: &str = "LinearRaw";

pub const CFA_COLOR_RED: u8 = 0;
pub const CFA_COLOR_GREEN: u8 = 1;
pub const CFA_COLOR_BLUE: u8 = 2;
pub const CFA_COLOR_CYAN: u8 = 3;
pub const CFA_COLOR_MAGENTA: u8 = 4;
pub const CFA_COLOR_YELLOW: u8 = 5;
pub const CFA_COLOR_WHITE: u8 = 6;
pub const CFA_QUAD_LEN: usize = 4;
pub const CROP_AXIS_X: usize = 0;
pub const CROP_AXIS_Y: usize = 1;
pub const DNG_VERSION_BYTE_LEN: usize = 4;
pub const IFD_TAG_NAME_COL_WIDTH: usize = 24;

pub use crate::constants::{
    RAW_CHANNEL_B, RAW_CHANNEL_G1, RAW_CHANNEL_G2, RAW_CHANNEL_R, RGB_CHANNELS,
};

/// Standard TIFF tags for DNG inspection.
pub const TIFF_TAG_IMAGE_WIDTH: u16 = 0x0100;
pub const TIFF_TAG_IMAGE_LENGTH: u16 = 0x0101;
pub const TIFF_TAG_BITS_PER_SAMPLE: u16 = 0x0102;
pub const TIFF_TAG_COMPRESSION: u16 = 0x0103;
pub const TIFF_TAG_PHOTOMETRIC_INTERPRETATION: u16 = 0x0106;
pub const TIFF_TAG_MAKE: u16 = 0x010F;
pub const TIFF_TAG_MODEL: u16 = 0x0110;
pub const TIFF_TAG_ORIENTATION: u16 = 0x0112;
pub const TIFF_TAG_BLACK_LEVEL_REPEAT_DIM: u16 = 0xC619;
pub const TIFF_TAG_ACTIVE_AREA: u16 = 0xC68D;
pub const TIFF_TAG_UNIQUE_CAMERA_MODEL: u16 = UNIQUE_CAMERA_MODEL_TAG;
pub const TIFF_TAG_BLACK_LEVEL: u16 = BLACK_LEVEL_TAG;
pub const TIFF_TAG_COLOR_MATRIX_1: u16 = 0xC621;
pub const TIFF_TAG_COLOR_MATRIX_2: u16 = 0xC622;
pub const TIFF_TAG_CALIBRATION_ILLUMINANT_1: u16 = 0xC65A;
pub const TIFF_TAG_CALIBRATION_ILLUMINANT_2: u16 = 0xC65B;
pub const TIFF_TAG_AS_SHOT_NEUTRAL: u16 = 0xC628;
pub const TIFF_TAG_FORWARD_MATRIX_1: u16 = 0xC714;
pub const TIFF_TAG_FORWARD_MATRIX_2: u16 = 0xC715;
pub const TIFF_TAG_OPCODE_LIST_1: u16 = 0xC740;
pub const TIFF_TAG_OPCODE_LIST_2: u16 = 0xC741;
pub const TIFF_TAG_OPCODE_LIST_3: u16 = 0xC74E;
pub const TIFF_TAG_NOISE_PROFILE: u16 = 0xC761;

/// Standard TIFF compression scheme identifiers.
pub const TIFF_COMPRESSION_UNCOMPRESSED: u32 = 1;
pub const TIFF_COMPRESSION_LZW: u32 = 5;
pub const TIFF_COMPRESSION_JPEG: u32 = 7;
pub const TIFF_COMPRESSION_DEFLATE: u32 = 8;
pub const TIFF_COMPRESSION_PACKBITS: u32 = 32773;
pub const TIFF_COMPRESSION_ADOBE_DEFLATE: u32 = 32946;
pub const TIFF_COMPRESSION_JPEG_2000: u32 = 34712;
pub const TIFF_COMPRESSION_LOSSY_JPEG: u32 = 34892;
pub const TIFF_COMPRESSION_JPEG_XL_50000: u32 = 50000;
pub const TIFF_COMPRESSION_JPEG_XL_52546: u32 = 52546;

/// Standard TIFF `PhotometricInterpretation` identifiers.
pub const PHOTOMETRIC_WHITE_IS_ZERO: u32 = 0;
pub const PHOTOMETRIC_BLACK_IS_ZERO: u32 = 1;
pub const PHOTOMETRIC_RGB: u32 = 2;
pub const PHOTOMETRIC_PALETTE_COLOR: u32 = 3;
pub const PHOTOMETRIC_TRANSPARENCY_MASK: u32 = 4;
pub const PHOTOMETRIC_CMYK: u32 = 5;
pub const PHOTOMETRIC_YCBCR: u32 = 6;
pub const PHOTOMETRIC_CIELAB: u32 = 8;
pub const PHOTOMETRIC_CFA: u32 = 32803;
pub const PHOTOMETRIC_LINEAR_RAW: u32 = 34892;

/// Standard EXIF/TIFF/DNG calibration illuminant identifiers.
pub const ILLUMINANT_DAYLIGHT: u32 = 1;
pub const ILLUMINANT_FLUORESCENT: u32 = 2;
pub const ILLUMINANT_TUNGSTEN: u32 = 3;
pub const ILLUMINANT_FLASH: u32 = 4;
pub const ILLUMINANT_FINE_WEATHER: u32 = 9;
pub const ILLUMINANT_CLOUDY_WEATHER: u32 = 10;
pub const ILLUMINANT_SHADE: u32 = 11;
pub const ILLUMINANT_DAYLIGHT_FLUORESCENT: u32 = 12;
pub const ILLUMINANT_DAY_WHITE_FLUORESCENT: u32 = 13;
pub const ILLUMINANT_COOL_WHITE_FLUORESCENT: u32 = 14;
pub const ILLUMINANT_WHITE_FLUORESCENT: u32 = 15;
pub const ILLUMINANT_WARM_WHITE_FLUORESCENT: u32 = 16;
pub const ILLUMINANT_STANDARD_LIGHT_A: u32 = 17;
pub const ILLUMINANT_STANDARD_LIGHT_B: u32 = 18;
pub const ILLUMINANT_STANDARD_LIGHT_C: u32 = 19;
pub const ILLUMINANT_D55: u32 = 20;
pub const ILLUMINANT_D65: u32 = 21;
pub const ILLUMINANT_D75: u32 = 22;
pub const ILLUMINANT_D50: u32 = 23;
pub const ILLUMINANT_ISO_STUDIO_TUNGSTEN: u32 = 24;
pub const ILLUMINANT_OTHER: u32 = 255;

/// Summarizes one TIFF/DNG IFD tag for diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DngTagSummary {
    /// Tag ID (e.g. `0xC612` for `DNGVersion`).
    pub tag_hex: u16,
    /// Standard tag name.
    pub name: String,
    /// Human-readable value.
    pub value_repr: String,
}

/// Comprehensive inspection report for a DNG Bayer container.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DngMetadataReport {
    /// Camera make (`0x010F`).
    pub make: String,
    /// Camera model (`0x0110`).
    pub model: String,
    /// DNG version (`0xC612`).
    pub dng_version: [u8; DNG_VERSION_BYTE_LEN],
    /// Sensor width in pixels.
    pub width: u32,
    /// Sensor height in pixels.
    pub height: u32,
    /// Bits per sample (`0x0102`).
    pub bit_depth: u16,
    /// Sensor mount orientation (`0x0112`).
    pub orientation: TiffOrientation,
    /// Bayer Color Filter Array layout (defaults to `RGGB` placeholder for X-Trans / `LinearRaw`).
    pub cfa_layout: BayerCfa,
    /// Canonical sensor CFA / sampling pattern label (`"RGGB"`, `"X-Trans (6x6)"`, `"LinearRaw"`).
    #[serde(default)]
    pub cfa_pattern: String,
    /// CFA repeat dimension (`0x828D`, `[2, 2]` Bayer, `[6, 6]` X-Trans, `[1, 1]` `LinearRaw`).
    pub cfa_repeat_dim: [u16; 2],
    /// Per-channel black levels (`0xC61A`).
    pub black_levels: [u16; CFA_QUAD_LEN],
    /// Per-channel white levels (`0xC61D`).
    pub white_levels: [u16; CFA_QUAD_LEN],
    /// Framing crop in stored pixel coordinates (`0xC61F` / `0xC620`).
    pub default_crop: Option<PixelRect>,
    /// `AsShotNeutral` multipliers (`0xC628`).
    pub as_shot_neutral: Option<[f32; RGB_CHANNELS]>,
    /// Normalized white balance gains applied to the sensor Bayer quad.
    pub white_balance_gains: [f32; CFA_QUAD_LEN],
    /// Key TIFF IFD tags parsed from the container.
    pub ifd_tags: Vec<DngTagSummary>,
    /// Name of embedded Filmic XMP recipe, if present.
    pub embedded_recipe_name: Option<String>,
}

macro_rules! log_writeln {
    ($dst:expr, $($arg:tt)*) => {
        if let Err(err) = writeln!($dst, $($arg)*) {
            log::warn!("Formatting error: {err}");
        }
    };
}

impl DngMetadataReport {
    fn format_container_summary(&self, out: &mut String) {
        let [v0, v1, v2, v3] = self.dng_version;
        out.push_str(crate::constants::BOX_DIVIDER_NL);
        log_writeln!(
            out,
            "DNG Container: {} {} ({}×{}, {}-bit)",
            self.make,
            self.model,
            self.width,
            self.height,
            self.bit_depth
        );
        out.push_str(crate::constants::BOX_DIVIDER_NL);
        log_writeln!(out, "DNG Version:     {v0}.{v1}.{v2}.{v3}");
        let cfa_label = if self.cfa_pattern.is_empty() {
            self.cfa_layout.name()
        } else {
            self.cfa_pattern.as_str()
        };
        log_writeln!(out, "CFA Pattern:     {cfa_label}");
        log_writeln!(out, "Orientation:     {:?}", self.orientation);
    }

    fn format_levels_and_wb(&self, out: &mut String) {
        // rawloader channel order is [0=R, 1=G, 2=B, 3=G2/Emerald], map [R, G1, G2, B] to [0, 1, 3, 2]
        let (bl, wl, wb) = (
            self.black_levels,
            self.white_levels,
            self.white_balance_gains,
        );
        log_writeln!(
            out,
            "Black Levels:    [R:{}, G1:{}, G2:{}, B:{}]",
            bl[RAW_CHANNEL_R],
            bl[RAW_CHANNEL_G1],
            bl[RAW_CHANNEL_G2],
            bl[RAW_CHANNEL_B]
        );
        log_writeln!(
            out,
            "White Levels:    [R:{}, G1:{}, G2:{}, B:{}]",
            wl[RAW_CHANNEL_R],
            wl[RAW_CHANNEL_G1],
            wl[RAW_CHANNEL_G2],
            wl[RAW_CHANNEL_B]
        );
        if let Some([asn_0, asn_1, asn_2]) = self.as_shot_neutral {
            log_writeln!(out, "AsShotNeutral:   [{asn_0:.4}, {asn_1:.4}, {asn_2:.4}]");
        }
        log_writeln!(
            out,
            "WB Gains:        [R:{:.3}, G1:{:.3}, G2:{:.3}, B:{:.3}]",
            wb[RAW_CHANNEL_R],
            wb[RAW_CHANNEL_G1],
            wb[RAW_CHANNEL_G2],
            wb[RAW_CHANNEL_B]
        );
        if let Some(crop) = self.default_crop {
            log_writeln!(
                out,
                "Default Crop:    origin=({}, {}), size={}×{}",
                crop.x,
                crop.y,
                crop.width,
                crop.height
            );
        } else {
            out.push_str("Default Crop:    Full Sensor (uncropped)\n");
        }
        if let Some(recipe_name) = &self.embedded_recipe_name {
            log_writeln!(out, "Embedded Recipe: \"{recipe_name}\"");
        } else {
            out.push_str("Embedded Recipe: None\n");
        }
    }

    fn format_ifd_tag_table(&self, out: &mut String) {
        if !self.ifd_tags.is_empty() {
            out.push_str(crate::constants::BOX_DIVIDER_NL);
            out.push_str("Key IFD / SubIFD Tags:\n");
            for tag in &self.ifd_tags {
                log_writeln!(
                    out,
                    "  [0x{:04X}] {:<width$} {}",
                    tag.tag_hex,
                    tag.name,
                    tag.value_repr,
                    width = IFD_TAG_NAME_COL_WIDTH
                );
            }
        }
    }

    /// Formats the inspection report as a human-readable diagnostic text block.
    #[must_use]
    pub fn to_pretty_string(&self) -> String {
        let mut out = String::new();
        self.format_container_summary(&mut out);
        self.format_levels_and_wb(&mut out);
        self.format_ifd_tag_table(&mut out);
        out.push_str(crate::constants::BOX_DIVIDER_NL);
        out
    }
}

/// Decodes a standard EXIF/TIFF/DNG illuminant identifier to a human-readable name.
#[must_use]
pub fn decode_calibration_illuminant(id: u32) -> &'static str {
    match id {
        ILLUMINANT_DAYLIGHT => "Daylight",
        ILLUMINANT_FLUORESCENT => "Fluorescent",
        ILLUMINANT_TUNGSTEN => "Tungsten (Incandescent)",
        ILLUMINANT_FLASH => "Flash",
        ILLUMINANT_FINE_WEATHER => "Fine Weather",
        ILLUMINANT_CLOUDY_WEATHER => "Cloudy Weather",
        ILLUMINANT_SHADE => "Shade",
        ILLUMINANT_DAYLIGHT_FLUORESCENT => "Daylight Fluorescent (D 5700 - 7100K)",
        ILLUMINANT_DAY_WHITE_FLUORESCENT => "Day White Fluorescent (N 4600 - 5400K)",
        ILLUMINANT_COOL_WHITE_FLUORESCENT => "Cool White Fluorescent (W 3900 - 4500K)",
        ILLUMINANT_WHITE_FLUORESCENT => "White Fluorescent (WW 3200 - 3700K)",
        ILLUMINANT_WARM_WHITE_FLUORESCENT => "Warm White Fluorescent (L 2600 - 3250K)",
        ILLUMINANT_STANDARD_LIGHT_A => "Standard Light A (2856K)",
        ILLUMINANT_STANDARD_LIGHT_B => "Standard Light B (4874K)",
        ILLUMINANT_STANDARD_LIGHT_C => "Standard Light C (6774K)",
        ILLUMINANT_D55 => "D55 (5500K)",
        ILLUMINANT_D65 => "D65 Daylight (6500K)",
        ILLUMINANT_D75 => "D75 (7500K)",
        ILLUMINANT_D50 => "D50 (5000K)",
        ILLUMINANT_ISO_STUDIO_TUNGSTEN => "ISO Studio Tungsten (3200K)",
        ILLUMINANT_OTHER => "Other Light Source",
        _ => "Unknown",
    }
}

/// Decodes a standard TIFF `PhotometricInterpretation` tag value.
#[must_use]
pub fn decode_photometric_interpretation(val: u32) -> &'static str {
    match val {
        PHOTOMETRIC_WHITE_IS_ZERO => "WhiteIsZero",
        PHOTOMETRIC_BLACK_IS_ZERO => "BlackIsZero",
        PHOTOMETRIC_RGB => "RGB",
        PHOTOMETRIC_PALETTE_COLOR => "Palette Color",
        PHOTOMETRIC_TRANSPARENCY_MASK => "Transparency Mask",
        PHOTOMETRIC_CMYK => "CMYK",
        PHOTOMETRIC_YCBCR => "YCbCr",
        PHOTOMETRIC_CIELAB => "CIELab",
        PHOTOMETRIC_CFA => "CFA (Color Filter Array)",
        PHOTOMETRIC_LINEAR_RAW => "Linear Raw",
        _ => "Custom/Unknown",
    }
}

/// Decodes CFA pattern byte codes [0=Red, 1=Green, 2=Blue, 3=Cyan, 4=Magenta, 5=Yellow, 6=White].
#[must_use]
pub fn decode_cfa_pattern(bytes: &[u8]) -> String {
    let color_name = |code: u8| match code {
        CFA_COLOR_RED => "Red",
        CFA_COLOR_GREEN => "Green",
        CFA_COLOR_BLUE => "Blue",
        CFA_COLOR_CYAN => "Cyan",
        CFA_COLOR_MAGENTA => "Magenta",
        CFA_COLOR_YELLOW => "Yellow",
        CFA_COLOR_WHITE => "White",
        _ => "Unknown",
    };
    if bytes.len() == dng_io::XTRANS_CFA_LEN {
        let repeat_u32 = [
            u32::from(DNG_XTRANS_REPEAT_DIM[0]),
            u32::from(DNG_XTRANS_REPEAT_DIM[1]),
        ];
        return match dng_io::RawCfaLayout::from_dng_pattern(Some(repeat_u32), bytes) {
            Some(dng_io::RawCfaLayout::XTrans(_)) => format!("{CFA_PATTERN_XTRANS_6X6}: {bytes:?}"),
            _ => format!("Custom 6x6 CFA: {bytes:?}"),
        };
    }
    let &[c0, c1, c2, c3] = bytes else {
        return format!("{bytes:?}");
    };
    let name = match (c0, c1, c2, c3) {
        (CFA_COLOR_RED, CFA_COLOR_GREEN, CFA_COLOR_GREEN, CFA_COLOR_BLUE) => "RGGB",
        (CFA_COLOR_BLUE, CFA_COLOR_GREEN, CFA_COLOR_GREEN, CFA_COLOR_RED) => "BGGR",
        (CFA_COLOR_GREEN, CFA_COLOR_RED, CFA_COLOR_BLUE, CFA_COLOR_GREEN) => "GRBG",
        (CFA_COLOR_GREEN, CFA_COLOR_BLUE, CFA_COLOR_RED, CFA_COLOR_GREEN) => "GBRG",
        _ => "Custom Bayer",
    };
    format!(
        "{bytes:?} ({name}: [{}, {}], [{}, {}])",
        color_name(c0),
        color_name(c1),
        color_name(c2),
        color_name(c3)
    )
}

/// Decodes a standard TIFF `Compression` tag value.
#[must_use]
pub fn decode_compression(val: u32) -> &'static str {
    match val {
        TIFF_COMPRESSION_UNCOMPRESSED => "Uncompressed",
        TIFF_COMPRESSION_LZW => "LZW",
        TIFF_COMPRESSION_JPEG => "JPEG",
        TIFF_COMPRESSION_DEFLATE => "Deflate (Zip)",
        TIFF_COMPRESSION_PACKBITS => "PackBits",
        TIFF_COMPRESSION_ADOBE_DEFLATE => "Adobe Deflate",
        TIFF_COMPRESSION_JPEG_2000 => "JPEG 2000",
        TIFF_COMPRESSION_LOSSY_JPEG => "Lossy JPEG",
        TIFF_COMPRESSION_JPEG_XL_50000 | TIFF_COMPRESSION_JPEG_XL_52546 => "JPEG XL",
        _ => "Other",
    }
}

type ParsedTiffTags = BTreeMap<u16, TiffParsedTag>;

fn parse_tiff_tags(container_bytes: &[u8]) -> Option<ParsedTiffTags> {
    let tiff_cow = img_meta::extract_container_exif_tiff(container_bytes)?;
    let entries = match img_meta::parse_tiff_ifd_tags(tiff_cow.as_ref()) {
        Ok(entries) => entries,
        Err(err) => {
            log::debug!("img_meta::parse_tiff_ifd_tags failed: {err}");
            return None;
        }
    };
    let mut tags: ParsedTiffTags = BTreeMap::new();
    for entry in entries {
        if entry.scope == TiffIfdScope::GpsIfd {
            continue;
        }
        if matches!(
            entry.tag,
            TIFF_TAG_BITS_PER_SAMPLE | TIFF_TAG_IMAGE_WIDTH | TIFF_TAG_IMAGE_LENGTH
        ) && let Some(existing) = tags.get(&entry.tag)
        {
            let existing_val = existing.value.u32_component(0).unwrap_or(0);
            let candidate_val = entry.value.u32_component(0).unwrap_or(0);
            if candidate_val > existing_val {
                tags.insert(entry.tag, entry);
            }
            continue;
        }
        if entry.tag == TIFF_TAG_PHOTOMETRIC_INTERPRETATION
            && matches!(
                entry.value.u32_component(0),
                Some(PHOTOMETRIC_CFA | PHOTOMETRIC_LINEAR_RAW)
            )
        {
            tags.insert(entry.tag, entry);
            continue;
        }
        tags.entry(entry.tag).or_insert(entry);
    }
    Some(tags)
}

fn parse_dng_version_bytes(field: &TiffTagValue) -> Option<[u8; DNG_VERSION_BYTE_LEN]> {
    match field {
        TiffTagValue::Bytes(bytes) if bytes.len() >= DNG_VERSION_BYTE_LEN => {
            Some([bytes[0], bytes[1], bytes[2], bytes[3]])
        }
        _ => None,
    }
}

fn find_exif_u16(parsed: &ParsedTiffTags, tag_id: u16) -> Option<u16> {
    let val = parsed.get(&tag_id)?.value.u32_component(0)?;
    match u16::try_from(val) {
        Ok(v16) => Some(v16),
        Err(err) => {
            log::debug!("EXIF tag 0x{tag_id:04X} value {val} exceeds u16: {err}");
            None
        }
    }
}

fn decode_profile_table_encoding(val: u32) -> &'static str {
    match val {
        0 => "Linear",
        1 => "sRGB",
        _ => "Unknown",
    }
}

fn format_tag_value(tag_id: u16, entry: &TiffParsedTag) -> String {
    let field = &entry.value;
    let labeled = |label_fn: fn(u32) -> &'static str| match field.u32_component(0) {
        Some(val) => format!("{val} ({})", label_fn(val)),
        None => field.display_repr(entry.count),
    };
    match tag_id {
        TIFF_TAG_CALIBRATION_ILLUMINANT_1 | TIFF_TAG_CALIBRATION_ILLUMINANT_2 => {
            labeled(decode_calibration_illuminant)
        }
        TIFF_TAG_PHOTOMETRIC_INTERPRETATION => labeled(decode_photometric_interpretation),
        TIFF_TAG_COMPRESSION => labeled(decode_compression),
        TIFF_TAG_PROFILE_HUE_SAT_MAP_ENCODING | TIFF_TAG_PROFILE_LOOK_TABLE_ENCODING => {
            labeled(decode_profile_table_encoding)
        }
        TIFF_TAG_PROFILE_HUE_SAT_MAP_DIMS | TIFF_TAG_PROFILE_LOOK_TABLE_DIMS => match (
            field.u32_component(0),
            field.u32_component(1),
            field.u32_component(2),
        ) {
            (Some(h), Some(s), Some(v)) => format!("[{h}, {s}, {v}] ({h}×{s}×{v})"),
            _ => field.display_repr(entry.count),
        },
        TIFF_TAG_ORIENTATION => {
            if let Some(val) = field.u32_component(0)
                && let Ok(v16) = u16::try_from(val)
                && let Ok(orient) = TiffOrientation::from_tag_value(v16)
            {
                format!("{val} ({orient:?})")
            } else {
                field.display_repr(entry.count)
            }
        }
        CFA_PATTERN_TAG => match field {
            TiffTagValue::Bytes(bytes) => decode_cfa_pattern(bytes),
            _ => field.display_repr(entry.count),
        },
        CFA_REPEAT_PATTERN_DIM_TAG => match (field.u32_component(0), field.u32_component(1)) {
            (Some(r), Some(c)) => format!("[{r}, {c}] ({r}×{c})"),
            _ => field.display_repr(entry.count),
        },
        DNG_VERSION_TAG => parse_dng_version_bytes(field).map_or_else(
            || field.display_repr(entry.count),
            |v| format!("{}.{}.{}.{}", v[0], v[1], v[2], v[3]),
        ),
        crate::capture::exif_xmp::TAG_XMP => match field {
            TiffTagValue::Bytes(_) => format!("{} bytes (Adobe XMP)", entry.count),
            _ => field.display_repr(entry.count),
        },
        _ => field.display_repr(entry.count),
    }
}

const KNOWN_DNG_TAGS: &[(u16, &str)] = &[
    (TIFF_TAG_IMAGE_WIDTH, "ImageWidth"),
    (TIFF_TAG_IMAGE_LENGTH, "ImageLength"),
    (TIFF_TAG_MAKE, "Make"),
    (TIFF_TAG_MODEL, "Model"),
    (TIFF_TAG_ORIENTATION, "Orientation"),
    (TIFF_TAG_BITS_PER_SAMPLE, "BitsPerSample"),
    (TIFF_TAG_COMPRESSION, "Compression"),
    (
        TIFF_TAG_PHOTOMETRIC_INTERPRETATION,
        "PhotometricInterpretation",
    ),
    (crate::capture::exif_xmp::TAG_XMP, "XMP"),
    (DNG_VERSION_TAG, "DNGVersion"),
    (CFA_REPEAT_PATTERN_DIM_TAG, "CFARepeatPatternDim"),
    (CFA_PATTERN_TAG, "CFAPattern"),
    (WHITE_LEVEL_TAG, "WhiteLevel"),
    (DEFAULT_CROP_ORIGIN_TAG, "DefaultCropOrigin"),
    (DEFAULT_CROP_SIZE_TAG, "DefaultCropSize"),
    (TIFF_TAG_BLACK_LEVEL_REPEAT_DIM, "BlackLevelRepeatDim"),
    (TIFF_TAG_ACTIVE_AREA, "ActiveArea"),
    (TIFF_TAG_UNIQUE_CAMERA_MODEL, "UniqueCameraModel"),
    (TIFF_TAG_BLACK_LEVEL, "BlackLevel"),
    (TIFF_TAG_COLOR_MATRIX_1, "ColorMatrix1"),
    (TIFF_TAG_COLOR_MATRIX_2, "ColorMatrix2"),
    (TIFF_TAG_CALIBRATION_ILLUMINANT_1, "CalibrationIlluminant1"),
    (TIFF_TAG_CALIBRATION_ILLUMINANT_2, "CalibrationIlluminant2"),
    (TIFF_TAG_AS_SHOT_NEUTRAL, "AsShotNeutral"),
    (TIFF_TAG_NOISE_PROFILE, "NoiseProfile"),
    (TIFF_TAG_OPCODE_LIST_1, "OpcodeList1"),
    (TIFF_TAG_OPCODE_LIST_2, "OpcodeList2"),
    (TIFF_TAG_OPCODE_LIST_3, "OpcodeList3"),
    (TIFF_TAG_FORWARD_MATRIX_1, "ForwardMatrix1"),
    (TIFF_TAG_FORWARD_MATRIX_2, "ForwardMatrix2"),
    (TIFF_TAG_PROFILE_NAME, "ProfileName"),
    (TIFF_TAG_PROFILE_HUE_SAT_MAP_DIMS, "ProfileHueSatMapDims"),
    (TIFF_TAG_PROFILE_HUE_SAT_MAP_DATA_1, "ProfileHueSatMapData1"),
    (TIFF_TAG_PROFILE_HUE_SAT_MAP_DATA_2, "ProfileHueSatMapData2"),
    (TIFF_TAG_PROFILE_TONE_CURVE, "ProfileToneCurve"),
    (TIFF_TAG_PROFILE_LOOK_TABLE_DIMS, "ProfileLookTableDims"),
    (TIFF_TAG_PROFILE_LOOK_TABLE_DATA, "ProfileLookTableData"),
    (
        TIFF_TAG_PROFILE_HUE_SAT_MAP_ENCODING,
        "ProfileHueSatMapEncoding",
    ),
    (
        TIFF_TAG_PROFILE_LOOK_TABLE_ENCODING,
        "ProfileLookTableEncoding",
    ),
    (TIFF_TAG_PROFILE_GAIN_TABLE_MAP, "ProfileGainTableMap"),
];

fn extract_known_tags(parsed_opt: Option<&ParsedTiffTags>) -> Vec<DngTagSummary> {
    let Some(parsed) = parsed_opt else {
        return Vec::new();
    };
    KNOWN_DNG_TAGS
        .iter()
        .filter_map(|&(tag_id, name)| {
            parsed.get(&tag_id).map(|field| DngTagSummary {
                tag_hex: tag_id,
                name: name.to_string(),
                value_repr: format_tag_value(tag_id, field),
            })
        })
        .collect()
}

fn parse_raw_dimensions(raw: &dng_io::RawImage) -> Result<(u32, u32), CaptureError> {
    let conv = |val: usize, axis: &str| {
        u32::try_from(val).map_err(|err| {
            CaptureError::new(
                CaptureErrorKind::Decode,
                format!("RAW {axis} overflow ({val}): {err}"),
            )
        })
    };
    let (width, height) = (conv(raw.width, "width")?, conv(raw.height, "height")?);
    if width == 0 || height == 0 {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            format!("Invalid RAW sensor dimensions {width}×{height}"),
        ));
    }
    Ok((width, height))
}

fn compute_as_shot_neutral(wb: &RawWhiteBalance) -> Option<[f32; RGB_CHANNELS]> {
    if wb.is_identity() {
        return None;
    }
    let inv = |idx: usize| {
        let g = wb.gain(idx);
        if g.is_finite() && g > 0.0 {
            1.0 / g
        } else {
            1.0
        }
    };
    Some([inv(RAW_CHANNEL_R), inv(RAW_CHANNEL_G1), inv(RAW_CHANNEL_B)])
}

fn parse_dng_crop(parsed: &ParsedTiffTags, width: u32, height: u32) -> Option<PixelRect> {
    let (origin, size) = (
        parsed.get(&DEFAULT_CROP_ORIGIN_TAG),
        parsed.get(&DEFAULT_CROP_SIZE_TAG),
    );
    if origin.is_none() && size.is_none() {
        return None;
    }
    let ox = origin
        .and_then(|f| f.value.u32_component(CROP_AXIS_X))
        .unwrap_or(0);
    let oy = origin
        .and_then(|f| f.value.u32_component(CROP_AXIS_Y))
        .unwrap_or(0);
    let sw = size
        .and_then(|f| f.value.u32_component(CROP_AXIS_X))
        .unwrap_or_else(|| width.saturating_sub(ox));
    let sh = size
        .and_then(|f| f.value.u32_component(CROP_AXIS_Y))
        .unwrap_or_else(|| height.saturating_sub(oy));
    let rect = PixelRect {
        x: ox,
        y: oy,
        width: sw,
        height: sh,
    };
    if rect.fits_within(PixelSize { width, height }) && sw > 0 && sh > 0 {
        return Some(rect);
    }
    log::warn!("DefaultCrop candidate {rect:?} exceeds sensor bounds ({width}×{height}); ignoring");
    None
}

fn parse_exif_dng_fields(
    parsed_opt: Option<&ParsedTiffTags>,
    dims: (u32, u32),
) -> (
    u16,
    TiffOrientation,
    [u8; DNG_VERSION_BYTE_LEN],
    Option<PixelRect>,
) {
    let Some(parsed) = parsed_opt else {
        return (
            DNG_DEFAULT_BIT_DEPTH,
            TiffOrientation::TopLeft,
            DNG_DEFAULT_VERSION,
            None,
        );
    };
    let bit_depth =
        find_exif_u16(parsed, TIFF_TAG_BITS_PER_SAMPLE).unwrap_or(DNG_DEFAULT_BIT_DEPTH);
    let orientation = match find_exif_u16(parsed, TIFF_TAG_ORIENTATION) {
        Some(v) => TiffOrientation::from_tag_value(v).unwrap_or_else(|err| {
            log::debug!("Ignoring unrecognized DNG Orientation tag {v}: {err}");
            TiffOrientation::TopLeft
        }),
        None => TiffOrientation::TopLeft,
    };
    let dng_version = parsed
        .get(&DNG_VERSION_TAG)
        .and_then(|entry| parse_dng_version_bytes(&entry.value))
        .unwrap_or(DNG_DEFAULT_VERSION);
    (
        bit_depth,
        orientation,
        dng_version,
        parse_dng_crop(parsed, dims.0, dims.1),
    )
}

fn min_bits_for_white_levels(white_levels: [u16; CFA_QUAD_LEN]) -> u16 {
    let max_white = white_levels.into_iter().max().unwrap_or(0);
    if max_white == 0 {
        return 0;
    }
    u16::try_from(u16::BITS - max_white.leading_zeros()).unwrap_or(DNG_DEFAULT_BIT_DEPTH)
}

/// Inspects a DNG byte buffer and builds a detailed diagnostic [`DngMetadataReport`].
///
/// # Errors
///
/// Returns a [`CaptureError`] with [`CaptureErrorKind::Decode`] if decoding the container fails.
pub fn inspect_dng_bytes(bytes: &[u8]) -> Result<DngMetadataReport, CaptureError> {
    if let Some(report) = non_bayer::try_inspect_non_bayer_dng(bytes)? {
        return Ok(report);
    }
    let raw = super::negative::decode_raw_image(bytes).map_err(|err| {
        CaptureError::new(
            CaptureErrorKind::Decode,
            format!("DNG rawloader decode failed: {err}"),
        )
    })?;
    let (width, height) = parse_raw_dimensions(&raw)?;
    let (cfa_layout, cfa_pattern, cfa_repeat_dim) =
        if crate::pipeline::cfa::xtrans_cfa_from_rawloader(&raw.cfa).is_some() {
            (
                BayerCfa::Rggb,
                CFA_PATTERN_XTRANS_6X6.to_string(),
                DNG_XTRANS_REPEAT_DIM,
            )
        } else {
            let layout =
                crate::pipeline::cfa::bayer_cfa_from_rawloader(&raw.cfa).map_err(|err| {
                    CaptureError::new(
                        CaptureErrorKind::UnsupportedCfa,
                        format!("Unsupported sensor CFA layout '{}': {err}", raw.cfa.name),
                    )
                })?;
            (layout, layout.name().to_string(), DNG_CFA_REPEAT_DIM)
        };
    let wb = RawWhiteBalance::of_image(&raw);
    let wb_gains = [
        wb.gain(RAW_CHANNEL_R),
        wb.gain(RAW_CHANNEL_G1),
        wb.gain(RAW_CHANNEL_B),
        wb.gain(RAW_CHANNEL_G2),
    ];
    let embedded_recipe_name = match crate::capture::exif_xmp::extract_recipe_from_photo_xmp(bytes)
    {
        Ok(recipe) => Some(recipe.name),
        Err(err) => {
            log::debug!("No embedded Filmic XMP recipe found in DNG: {err}");
            None
        }
    };
    let exif_parsed = parse_tiff_tags(bytes);
    if exif_parsed.is_none() {
        log::debug!("Container does not contain a readable TIFF/EXIF IFD block");
    }
    let (parsed_bit_depth, orientation, dng_version, default_crop) =
        parse_exif_dng_fields(exif_parsed.as_ref(), (width, height));
    let bit_depth = parsed_bit_depth.max(min_bits_for_white_levels(raw.whitelevels));

    Ok(DngMetadataReport {
        make: if raw.make.is_empty() {
            DNG_CAMERA_MAKE.to_string()
        } else {
            raw.make
        },
        model: if raw.model.is_empty() {
            DNG_CAMERA_MODEL.to_string()
        } else {
            raw.model
        },
        dng_version,
        width,
        height,
        bit_depth,
        orientation,
        cfa_layout,
        cfa_pattern,
        cfa_repeat_dim,
        black_levels: raw.blacklevels,
        white_levels: raw.whitelevels,
        default_crop,
        as_shot_neutral: compute_as_shot_neutral(&wb),
        white_balance_gains: wb_gains,
        ifd_tags: extract_known_tags(exif_parsed.as_ref()),
        embedded_recipe_name,
    })
}

#[cfg(test)]
mod tests;
