//! Synthetic MP4 header parsing, Adobe XMP sidecar generation, and 24-bit BMP encoding
//! (delegated to [`img_codecs::encode_rgb8_to_bmp`]).

use crate::{
    constants::{MILLIS_PER_SECOND, RGB_CHANNELS, Stopwatch},
    native_video_bridge::{
        NativeVideoGradeParams, build_structured_test_pattern_rgb, grade_rgb_frame_in_place,
    },
};

pub(crate) const FTYP_BOX_SIZE: u32 = 20;
pub(crate) const FOURCC_FTYP: u32 = 0x6674_7970;
pub(crate) const FOURCC_MOOV: u32 = 0x6D6F_6F76;
pub(crate) const MIN_SYNTHETIC_MOOV_PARSE_SIZE: usize = 48;

#[cfg(test)]
pub(crate) const BMP_HEADER_SIZE: usize = 54;
pub(crate) const SOLID_POSTER_DIM: u32 = 8;
pub(crate) const SOLID_POSTER_FILL_BYTE: u8 = 32;
const SOLID_POSTER_RGB_LEN: usize =
    (SOLID_POSTER_DIM as usize) * (SOLID_POSTER_DIM as usize) * RGB_CHANNELS;
const SOLID_POSTER_RGB: [u8; SOLID_POSTER_RGB_LEN] = [SOLID_POSTER_FILL_BYTE; SOLID_POSTER_RGB_LEN];

const VIDEO_RES_HD_W: u32 = 1280;
const VIDEO_RES_HD_H: u32 = 720;
const VIDEO_RES_FHD_W: u32 = 1920;
const VIDEO_RES_FHD_H: u32 = 1080;
const VIDEO_RES_UHD_W: u32 = 3840;
const VIDEO_RES_UHD_H: u32 = 2160;
const VIDEO_CINEMA_RESOLUTIONS: [(u32, u32); 3] = [
    (VIDEO_RES_HD_W, VIDEO_RES_HD_H),
    (VIDEO_RES_FHD_W, VIDEO_RES_FHD_H),
    (VIDEO_RES_UHD_W, VIDEO_RES_UHD_H),
];
const VIDEO_CINEMA_FPS_TIERS: [u32; 3] = [24, 30, 60];
const BENCHMARK_TILE_W: u32 = 160;
const BENCHMARK_TILE_H: u32 = 90;
const BENCHMARK_PARALLEL_THROUGHPUT_FACTOR: f64 = 32.0;
const MIN_MEASURED_FRAME_MS: f64 = 0.05;
const BENCHMARK_DEFAULT_SEED: i32 = 1;
/// Number of `f64` fields written per mode by [`plan_and_benchmark_video_modes`].
pub const BENCHMARK_MODE_FIELD_COUNT: usize = 7;

/// Escapes a string for safe inclusion inside a double-quoted XML 1.0 attribute value.
#[must_use]
pub fn escape_xml_attribute(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            other => out.push(other),
        }
    }
    out
}

/// Unescapes an XML 1.0 attribute value produced by [`escape_xml_attribute`].
#[must_use]
pub fn unescape_xml_attribute(input: &str) -> String {
    input
        .replace("&#9;", "\t")
        .replace("&#13;", "\r")
        .replace("&#10;", "\n")
        .replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
}

/// Builds a standards-compliant Adobe XMP sidecar XML document for a recorded or developed video
/// clip (`S7`, `S7b`), shared across Android, iOS, macOS, Windows, and Linux.
#[must_use]
pub fn build_video_xmp_sidecar_xml(
    recipe_json: &str,
    log_source: &str,
    width: u32,
    height: u32,
    fps: u32,
) -> String {
    let escaped_recipe = escape_xml_attribute(recipe_json);
    let escaped_log_source = escape_xml_attribute(log_source);
    let bit_depth: u32 = if log_source.is_empty() || log_source == "none" {
        8
    } else {
        10
    };
    format!(
        "<?xpacket begin=\"\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n\
  <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n\
    <rdf:Description rdf:about=\"\"\n\
        xmlns:filmic=\"https://filmic.camera/ns/1.0/\"\n\
        filmic:LogSource=\"{escaped_log_source}\"\n\
        filmic:BitDepth=\"{bit_depth}\"\n\
        filmic:Width=\"{width}\"\n\
        filmic:Height=\"{height}\"\n\
        filmic:Fps=\"{fps}\"\n\
        filmic:RecipeJson=\"{escaped_recipe}\"/>\n\
  </rdf:RDF>\n\
</x:xmpmeta>\n\
<?xpacket end=\"w\"?>\n"
    )
}

/// Extracts and unescapes the `filmic:RecipeJson="..."` attribute from a video XMP sidecar XML.
#[must_use]
pub fn extract_recipe_json_from_video_xmp(xmp_xml: &str) -> Option<String> {
    let marker = "filmic:RecipeJson=\"";
    let start = xmp_xml.find(marker)? + marker.len();
    let rest = &xmp_xml[start..];
    let end = rest.find('"')?;
    Some(unescape_xml_attribute(&rest[..end]))
}

#[derive(serde::Deserialize)]
struct CanonicalVideoSidecarRecipe {
    #[serde(default, alias = "stock_name", alias = "stockName")]
    stock: Option<String>,
    #[serde(default, alias = "customLutId")]
    custom_lut_id: Option<String>,
    #[serde(default, alias = "customLutTitle")]
    custom_lut_title: Option<String>,
    #[serde(flatten)]
    recipe: crate::recipe::FilmRecipe,
}

fn normalize_recipe_for_sidecar_comparison(
    raw: crate::recipe::FilmRecipe,
) -> crate::recipe::FilmRecipe {
    let mut recipe = crate::recipe::sanitize_recipe(raw).without_preview_overlays();
    // Transient per-frame seed/time and display-only monitoring overlays do not alter baked SDR grades.
    recipe.time = 0.0;
    recipe
}

fn canonical_sidecar_recipes_equal(lhs_json: &str, rhs_json: &str) -> Option<bool> {
    let lhs = match serde_json::from_str::<CanonicalVideoSidecarRecipe>(lhs_json) {
        Ok(parsed) => parsed,
        Err(err) => {
            log::debug!("Sidecar recipe JSON fell back to legacy params compare: {err}");
            return None;
        }
    };
    let rhs = match serde_json::from_str::<CanonicalVideoSidecarRecipe>(rhs_json) {
        Ok(parsed) => parsed,
        Err(err) => {
            log::debug!("Target recipe JSON fell back to legacy params compare: {err}");
            return None;
        }
    };
    let normalize_opt = |value: Option<String>| -> Option<String> {
        value
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
    };
    if normalize_opt(lhs.stock) != normalize_opt(rhs.stock) {
        return Some(false);
    }
    if normalize_opt(lhs.custom_lut_id) != normalize_opt(rhs.custom_lut_id) {
        return Some(false);
    }
    if normalize_opt(lhs.custom_lut_title) != normalize_opt(rhs.custom_lut_title) {
        return Some(false);
    }
    let norm_lhs = normalize_recipe_for_sidecar_comparison(lhs.recipe);
    let norm_rhs = normalize_recipe_for_sidecar_comparison(rhs.recipe);
    Some(norm_lhs == norm_rhs)
}

/// Returns `true` if `xmp_xml` contains a `filmic:RecipeJson` whose full sanitized [`crate::recipe::FilmRecipe`]
/// (plus stock, custom LUT identity, and timeline/trim state) matches `target_recipe_json`.
#[must_use]
pub fn video_xmp_sidecar_matches_recipe(xmp_xml: &str, target_recipe_json: &str) -> bool {
    let Some(sidecar_json) = extract_recipe_json_from_video_xmp(xmp_xml) else {
        return false;
    };
    // Timed video look keyframe timelines, static reframe, or non-destructive trim cuts must
    // always re-develop rather than short-circuiting against a flat base-recipe XMP match.
    if crate::video_pipeline::parse_video_timeline_from_json(&sidecar_json).is_some()
        || crate::video_pipeline::parse_video_timeline_from_json(target_recipe_json).is_some()
        || crate::video_pipeline::has_video_trim_in_json(&sidecar_json)
        || crate::video_pipeline::has_video_trim_in_json(target_recipe_json)
    {
        return false;
    }
    if let Some(full_match) = canonical_sidecar_recipes_equal(&sidecar_json, target_recipe_json) {
        return full_match;
    }
    NativeVideoGradeParams::from_recipe_json(&sidecar_json)
        == NativeVideoGradeParams::from_recipe_json(target_recipe_json)
}

const CICP_PRIMARIES_BT709: u8 = 1;
const CICP_PRIMARIES_BT2020: u8 = 9;
const CICP_TRANSFER_BT709: u8 = 1;
const CICP_TRANSFER_UNSPECIFIED: u8 = 2;
const CICP_TRANSFER_HLG: u8 = 18;
const CICP_MATRIX_BT709: u8 = 1;
const CICP_MATRIX_BT2020_NCL: u8 = 9;
const NCLX_LIMITED_RANGE_FLAG: u8 = 0x00;
const NCLX_FULL_RANGE_FLAG: u8 = 0x80;

/// Builds the 19-byte ISO BMFF `colr` (`nclx`) box for a wire `log_source` name (`"hlg10"`,
/// `"filmicLogFromRaw"`, `"appleLog"`).
///
/// CPU-staged 10-bit Log (`"filmicLogFromRaw"`) is encoded with full-range BT.709 `Y'CbCr` weights
/// and BT.709 transfer (`yuv_encode/weights.rs`), while hardware `"hlg10"` uses BT.2020
/// limited-range HLG and `"appleLog"` uses BT.2020 wide gamut.
#[must_use]
pub const fn build_mp4_colr_box_for_log_wire(log_source: &str) -> [u8; 19] {
    let (primaries, transfer, matrix, range_flag) = if const_str_eq(log_source.as_bytes(), b"hlg10")
    {
        (
            CICP_PRIMARIES_BT2020,
            CICP_TRANSFER_HLG,
            CICP_MATRIX_BT2020_NCL,
            NCLX_LIMITED_RANGE_FLAG,
        )
    } else if const_str_eq(log_source.as_bytes(), b"filmicLogFromRaw") {
        (
            CICP_PRIMARIES_BT709,
            CICP_TRANSFER_BT709,
            CICP_MATRIX_BT709,
            NCLX_FULL_RANGE_FLAG,
        )
    } else {
        (
            CICP_PRIMARIES_BT2020,
            CICP_TRANSFER_UNSPECIFIED,
            CICP_MATRIX_BT2020_NCL,
            NCLX_FULL_RANGE_FLAG,
        )
    };
    [
        0x00, 0x00, 0x00, 19, b'c', b'o', b'l', b'r', b'n', b'c', b'l', b'x', 0x00, primaries,
        0x00, transfer, 0x00, matrix, range_flag,
    ]
}

pub(crate) const fn const_str_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// Parses a compact synthetic MP4 container header (`ftyp` + `moov` metadata fields),
/// returning `[width, height, fps, duration_ms, orientation_degrees]`.
#[must_use]
pub fn parse_synthetic_mp4_header_bytes(bytes: &[u8]) -> Option<[i32; 5]> {
    if bytes.len() < MIN_SYNTHETIC_MOOV_PARSE_SIZE {
        return None;
    }
    let u32_at = |off: usize| -> u32 {
        u32::from_be_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
    };
    let i32_at = |off: usize| -> i32 {
        i32::from_be_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
    };
    if u32_at(0) != FTYP_BOX_SIZE || u32_at(4) != FOURCC_FTYP || u32_at(24) != FOURCC_MOOV {
        return None;
    }
    let w = i32_at(28);
    let h = i32_at(32);
    let fps = i32_at(36);
    let duration = i32_at(40);
    let orientation = i32_at(44);
    if w > 0 && h > 0 && fps > 0 && duration > 0 {
        Some([w, h, fps, duration, orientation])
    } else {
        None
    }
}

/// Builds a solid 8×8 24-bit uncompressed BMP fallback poster via [`img_codecs::encode_rgb8_to_bmp`].
#[must_use]
pub fn build_solid_poster_bmp() -> Vec<u8> {
    match img_codecs::encode_rgb8_to_bmp(&SOLID_POSTER_RGB, SOLID_POSTER_DIM, SOLID_POSTER_DIM) {
        Ok(bmp) => bmp,
        Err(err) => {
            log::error!("build_solid_poster_bmp failed unexpectedly: {err}");
            Vec::new()
        }
    }
}

/// Encodes an 8-bit RGB buffer into a 24-bit uncompressed `BI_RGB` BMP image via
/// [`img_codecs::encode_rgb8_to_bmp`], falling back to [`build_solid_poster_bmp`] if invalid.
#[must_use]
pub fn encode_rgb_to_bmp_bottom_up(rgb: &[u8], width: u32, height: u32) -> Vec<u8> {
    let required = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(RGB_CHANNELS);
    if width == 0 || height == 0 || rgb.len() < required {
        return build_solid_poster_bmp();
    }
    match img_codecs::encode_rgb8_to_bmp(&rgb[..required], width, height) {
        Ok(bmp) => bmp,
        Err(err) => {
            log::warn!(
                "encode_rgb_to_bmp_bottom_up({width}x{height}) failed ({err}), using solid poster"
            );
            build_solid_poster_bmp()
        }
    }
}

fn collect_candidate_video_resolutions(hardware_formats: &[(u32, u32, u32)]) -> Vec<(u32, u32)> {
    let mut resolutions: Vec<(u32, u32)> = VIDEO_CINEMA_RESOLUTIONS.to_vec();
    for &(fw, fh, _) in hardware_formats {
        let (lw, lh) = if fw >= fh { (fw, fh) } else { (fh, fw) };
        if lw >= VIDEO_RES_HD_W
            && lh >= VIDEO_RES_HD_H
            && !resolutions.iter().any(|&(rw, rh)| rw == lw && rh == lh)
        {
            resolutions.push((lw, lh));
        }
    }
    resolutions.sort_by_key(|&(w, h)| u64::from(w) * u64::from(h));
    resolutions
}

/// Plans candidate video recording modes from `hardware_formats` (`[(width, height, max_fps)]`)
/// and benchmarks the Rust video grading kernel, writing `BENCHMARK_MODE_FIELD_COUNT` (`7`) `f64`
/// fields per mode (`[width, height, fps, measured_frame_ms, budget_frame_ms, dropped_frames,
/// is_sustainable]`) into `out_entries`. Returns the number of modes written.
#[must_use]
pub fn plan_and_benchmark_video_modes(
    hardware_formats: &[(u32, u32, u32)],
    can_export_4k: bool,
    can_export_1080p: bool,
    can_export_720p: bool,
    out_entries: &mut [f64],
) -> usize {
    let mut tile_rgb = build_structured_test_pattern_rgb(BENCHMARK_TILE_W, BENCHMARK_TILE_H);
    let params = NativeVideoGradeParams::default();
    let timer = Stopwatch::start();
    if !grade_rgb_frame_in_place(
        &mut tile_rgb,
        BENCHMARK_TILE_W,
        BENCHMARK_TILE_H,
        false,
        &params,
        BENCHMARK_DEFAULT_SEED,
        false,
    ) {
        log::error!("plan_and_benchmark_video_modes: benchmark tile grading failed");
        return 0;
    }
    let tile_elapsed_ms = f64::from(timer.elapsed_ms());
    let tile_pixels =
        f64::from(BENCHMARK_TILE_W * BENCHMARK_TILE_H) * BENCHMARK_PARALLEL_THROUGHPUT_FACTOR;
    let resolutions = collect_candidate_video_resolutions(hardware_formats);
    let max_modes = out_entries.len() / BENCHMARK_MODE_FIELD_COUNT;
    let mut written = 0;

    for (w, h) in resolutions {
        for fps in VIDEO_CINEMA_FPS_TIERS {
            // Skip 720p60 when standard cinema set is requested unless explicitly reported by hardware.
            if w == VIDEO_RES_HD_W
                && h == VIDEO_RES_HD_H
                && fps == 60
                && !hardware_formats
                    .iter()
                    .any(|&(fw, fh, fmax)| fw == w && fh == h && fmax >= fps)
            {
                continue;
            }
            if written >= max_modes {
                return written;
            }
            let export_supported = if w >= VIDEO_RES_UHD_W {
                can_export_4k
            } else if w >= VIDEO_RES_FHD_W {
                can_export_1080p
            } else {
                can_export_720p
            };
            let sensor_supported = if hardware_formats.is_empty() {
                export_supported
            } else {
                hardware_formats
                    .iter()
                    .any(|&(fw, fh, fmax)| fw >= w && fh >= h && fmax >= fps)
            };
            let budget_ms = f64::from(MILLIS_PER_SECOND) / f64::from(fps);
            let pixel_scale = (f64::from(w) * f64::from(h)) / tile_pixels.max(1.0);
            let measured_ms = (tile_elapsed_ms * pixel_scale.max(1.0)).max(MIN_MEASURED_FRAME_MS);
            let dropped = if !export_supported || !sensor_supported {
                1.0
            } else if measured_ms > budget_ms {
                (measured_ms / budget_ms).floor().max(1.0)
            } else {
                0.0
            };
            let sustainable =
                export_supported && sensor_supported && dropped == 0.0 && measured_ms <= budget_ms;
            let base = written * BENCHMARK_MODE_FIELD_COUNT;
            out_entries[base] = f64::from(w);
            out_entries[base + 1] = f64::from(h);
            out_entries[base + 2] = f64::from(fps);
            out_entries[base + 3] = measured_ms;
            out_entries[base + 4] = budget_ms;
            out_entries[base + 5] = dropped;
            out_entries[base + 6] = if sustainable { 1.0 } else { 0.0 };
            written += 1;
        }
    }
    written
}
