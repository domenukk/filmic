//! Unified multi-format 3D LUT export and numerical QA FRB API (`.cube`, Autodesk 12-bit `.3dl`,
//! 16-bit RGB PNG Hald-CLUT with embedded ICC, `OpenColorIO` v2 `config.ocio` bundles, and split
//! 2-LUT `Negative Density` + `Print Paper` topology with `-0.20 D` shadow fog headroom).

use std::io::Cursor;

use cube_lut::{
    CubeLutQaThresholds, OcioLutTopology, analyze_cube_lut_qa, ciede2000_srgb,
    decode_hald_clut_rgb16, evaluate_lut_round_trip_de00, parse_3dl_lut,
};

pub use crate::color_science::aces_cct::{LutHeaderProfile, LutInputSpace};
use crate::{
    color_science::{
        SPLIT_NEG_WIRE_MAX_DENSITY, SPLIT_NEG_WIRE_MIN_DENSITY,
        aces_cct::{
            LutExportConfig, build_recipe_ocio_v2_config, evaluate_recipe_lut_samples,
            evaluate_split_cascade_oracle_samples, export_recipe_3dl_lut, export_recipe_cube_lut,
            export_recipe_hald_clut_png16, export_split_negative_print_cube_luts,
        },
        working_space::OutputColorSpace,
    },
    presets::{CubeLut3D, FilmStockId, SHADER_BUFFER_LUT_DIM},
    recipe::FilmRecipe,
};

const OFF_GRID_QA_SAMPLES_PER_AXIS: usize = 5;
const MIN_FRB_LUT_DIM: usize = 2;
const MAX_FRB_LUT_DIM: usize = 65;
const DEFAULT_FILE_STEM: &str = "filmic_look";
const OCIO_CONFIG_FILENAME: &str = "config.ocio";
const OCIO_LUTS_SUBDIR: &str = "luts";
const MAX_HALD_PNG_DIMENSION: u32 = 4_096;
const MAX_HALD_PNG_DECODED_BYTES: usize =
    (MAX_HALD_PNG_DIMENSION as usize) * (MAX_HALD_PNG_DIMENSION as usize) * 4 * size_of::<u16>();

/// Delivery container & topology selector for [`export_recipe_lut_bundle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrbLutExportFormat {
    /// Standard Adobe / Iridas single 3D `.cube` look LUT.
    Cube,
    /// Autodesk Lustre / Flame 12-bit `.3dl` 3D LUT.
    Autodesk3dl,
    /// Lossless 16-bit RGB PNG Hald-CLUT with embedded display ICC profile.
    HaldPng16,
    /// Standalone `OpenColorIO` v2 bundle (`config.ocio` + `luts/<stem>.cube`).
    OcioV2Single,
    /// Split 2-LUT `.cube` pair (`<stem>_negative.cube` + `<stem>_print.cube`, `-0.20 D` fog headroom).
    CubeSplitNegPrint,
    /// Standalone `OpenColorIO` v2 split Negative+Print bundle (`config.ocio` + 2 `.cube` LUTs).
    OcioV2SplitNegPrint,
}

/// Flat FRB request payload for [`export_recipe_lut_bundle`] (zero `freezed` requirements).
#[derive(Debug, Clone)]
pub struct FrbLutExportRequest {
    /// Active recipe to bake (spatial effects stripped deterministically in Rust).
    pub recipe: FilmRecipe,
    /// Optional active built-in film stock ID.
    pub stock_id: Option<FilmStockId>,
    /// Human-readable LUT title written into header metadata.
    pub title: String,
    /// Sanitized file stem used for generated artifact paths.
    pub file_stem: String,
    /// Target LUT format and single-vs-split topology.
    pub format: FrbLutExportFormat,
    /// Input encoding evaluated across `[0.0, 1.0]^3`.
    pub input_space: LutInputSpace,
    /// Target display output color space (`sRGB` or `DisplayP3`).
    pub output_space: OutputColorSpace,
    /// Cubic lattice edge dimension (`2..=65`, typically `17`, `33`, or `65`).
    pub dimension: u32,
    /// Hald-CLUT level (`2..=12`, used only when `format == FrbLutExportFormat::HaldPng16`).
    pub hald_level: u8,
    /// Optional vendor header profile (`Standard` or `LumixRealTimeVLog`).
    pub header_profile: LutHeaderProfile,
    /// Optional SDR highlight headroom expansion stops above 18% mid-gray (`0.0..=8.0`).
    pub sdr_headroom_stops: Option<f32>,
    /// When `true`, computes Jacobian fold counts, neutral monotonicity, and off-grid CIE ΔE₀₀ QA.
    pub run_qa: bool,
}

/// One generated file inside a [`FrbLutExportResult`] bundle.
#[derive(Debug, Clone)]
pub struct FrbLutExportArtifact {
    /// Relative filename or `luts/<name>` path inside the target export directory.
    pub relative_path: String,
    /// Raw file payload bytes (UTF-8 text for `.cube`/`.3dl`/`.ocio`, PNG bytes for Hald-CLUT).
    pub bytes: Vec<u8>,
}

/// Compact numerical QA metrics returned alongside an exported 3D LUT bundle.
#[derive(Debug, Clone, Copy)]
pub struct FrbLutExportQaSummary {
    /// Cubic lattice dimension of the audited LUT.
    pub dimension: u32,
    /// Number of interior `(N-1)^3` cells with inverted 3×3 Jacobian orientation.
    pub negative_jacobian_cells: u32,
    /// Number of neutral-axis luminance reversals.
    pub neutral_reversals: u32,
    /// Maximum discrete second finite difference along any lattice axis.
    pub max_second_diff: f32,
    /// Mean off-grid tetrahedral CIE ΔE₀₀ round-trip error against the continuous `f32` oracle.
    pub mean_delta_e00: f32,
    /// 99th-percentile off-grid tetrahedral CIE ΔE₀₀ round-trip error.
    pub p99_delta_e00: f32,
    /// Peak off-grid tetrahedral CIE ΔE₀₀ round-trip error.
    pub max_delta_e00: f32,
    /// `true` when exporting a split 2-LUT cascade below the recommended `33³` dimension.
    pub low_split_dimension_warning: bool,
}

/// Result returned by [`export_recipe_lut_bundle`].
#[derive(Debug, Clone)]
pub struct FrbLutExportResult {
    /// One or more generated files ready to persist or download on the host platform.
    pub artifacts: Vec<FrbLutExportArtifact>,
    /// Optional inline numerical QA summary when `request.run_qa == true`.
    pub qa: Option<FrbLutExportQaSummary>,
    /// Concise human-readable status line suitable for HUD notifications.
    pub summary: String,
}

fn sanitize_stem(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch.to_ascii_lowercase());
        } else if (ch.is_whitespace() || ch == '.') && !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        DEFAULT_FILE_STEM.to_string()
    } else {
        trimmed.to_string()
    }
}

fn saturating_u32(val: usize) -> u32 {
    u32::try_from(val).unwrap_or(u32::MAX)
}

fn compute_single_qa(
    lut: &CubeLut3D,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    config: &LutExportConfig,
) -> FrbLutExportQaSummary {
    let qa = analyze_cube_lut_qa(lut, &CubeLutQaThresholds::default());
    let rt = evaluate_lut_round_trip_de00(lut, OFF_GRID_QA_SAMPLES_PER_AXIS, |coords| {
        evaluate_recipe_lut_samples(coords, recipe, stock_id, config)
    });
    FrbLutExportQaSummary {
        dimension: saturating_u32(qa.dimension),
        negative_jacobian_cells: saturating_u32(qa.negative_jacobian_cells),
        neutral_reversals: saturating_u32(qa.neutral_diagonal_reversals),
        max_second_diff: qa.max_second_diff,
        mean_delta_e00: rt.mean_de00,
        p99_delta_e00: rt.p99_de00,
        max_delta_e00: rt.max_de00,
        low_split_dimension_warning: false,
    }
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "small off-grid sample grid statistics fit cleanly in f32"
)]
fn compute_split_qa(
    neg_lut: &CubeLut3D,
    prt_lut: &CubeLut3D,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    config: &LutExportConfig,
) -> FrbLutExportQaSummary {
    let thresholds = CubeLutQaThresholds::default();
    let qa_neg = analyze_cube_lut_qa(neg_lut, &thresholds);
    let qa_prt = analyze_cube_lut_qa(prt_lut, &thresholds);
    let steps = OFF_GRID_QA_SAMPLES_PER_AXIS;
    let inv = 1.0_f32 / (steps as f32);
    let mut coords = Vec::with_capacity(steps * steps * steps);
    for bi in 0..steps {
        let bv = ((bi as f32) + 0.37) * inv;
        for gi in 0..steps {
            let gv = ((gi as f32) + 0.61) * inv;
            for ri in 0..steps {
                coords.push([((ri as f32) + 0.23) * inv, gv, bv]);
            }
        }
    }
    let oracle = evaluate_split_cascade_oracle_samples(&coords, recipe, stock_id, config);
    let mut errs: Vec<f32> = coords
        .iter()
        .zip(oracle.iter())
        .map(|(&c, &exp)| {
            let wire = neg_lut.sample_tetrahedral(c);
            let out = prt_lut.sample_tetrahedral(wire);
            ciede2000_srgb(out, exp)
        })
        .collect();
    errs.sort_by(f32::total_cmp);
    let count = errs.len().max(1);
    let mean = (errs.iter().map(|&v| f64::from(v)).sum::<f64>() / (count as f64)) as f32;
    let p99 = errs[((count - 1) * 99) / 100];
    let max_de = errs[count - 1];
    FrbLutExportQaSummary {
        dimension: saturating_u32(config.dimension),
        negative_jacobian_cells: saturating_u32(
            qa_neg
                .negative_jacobian_cells
                .saturating_add(qa_prt.negative_jacobian_cells),
        ),
        neutral_reversals: saturating_u32(
            qa_neg
                .neutral_diagonal_reversals
                .saturating_add(qa_prt.neutral_diagonal_reversals),
        ),
        max_second_diff: qa_neg.max_second_diff.max(qa_prt.max_second_diff),
        mean_delta_e00: mean,
        p99_delta_e00: p99,
        max_delta_e00: max_de,
        low_split_dimension_warning: config.dimension < SHADER_BUFFER_LUT_DIM,
    }
}

fn decode_hald_png16_lut(
    png_bytes: &[u8],
    input_space: LutInputSpace,
) -> Result<CubeLut3D, String> {
    let decoder = png::Decoder::new(Cursor::new(png_bytes));
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let (hdr_w, hdr_h) = (reader.info().width, reader.info().height);
    if hdr_w == 0 || hdr_h == 0 || hdr_w > MAX_HALD_PNG_DIMENSION || hdr_h > MAX_HALD_PNG_DIMENSION
    {
        return Err(format!(
            "Hald PNG dimensions {hdr_w}x{hdr_h} exceed limit {MAX_HALD_PNG_DIMENSION}"
        ));
    }
    let buf_size = reader
        .output_buffer_size()
        .ok_or_else(|| "Hald PNG output buffer size overflow".to_string())?;
    if buf_size > MAX_HALD_PNG_DECODED_BYTES {
        return Err(format!(
            "Hald PNG decoded buffer size {buf_size} exceeds limit {MAX_HALD_PNG_DECODED_BYTES}"
        ));
    }
    let mut raw = Vec::new();
    raw.try_reserve_exact(buf_size)
        .map_err(|err| format!("Hald PNG buffer allocation failed ({buf_size} B): {err}"))?;
    raw.resize(buf_size, 0);
    let info = reader.next_frame(&mut raw).map_err(|e| e.to_string())?;
    let samples_u16: Vec<u16> = raw[..info.buffer_size()]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&be| u16::from_be_bytes(be))
        .collect();
    drop(raw);
    decode_hald_clut_rgb16(
        &samples_u16,
        info.width,
        info.height,
        input_space.metadata_tag(),
    )
    .map_err(|e| e.to_string())
}

/// Evaluates `request.recipe` through the unified unquantized 32-bit `f32` LUT exporter across
/// `.cube`, 12-bit `.3dl`, 16-bit PNG Hald-CLUT, `OpenColorIO` v2, and split 2-LUT topologies.
///
/// # Errors
///
/// Returns an error string if dimensions, headroom stops, vendor header pairing, encoding, or
/// validation fail.
#[flutter_rust_bridge::frb(sync)]
pub fn export_recipe_lut_bundle(
    request: FrbLutExportRequest,
) -> Result<FrbLutExportResult, String> {
    let dim = usize::try_from(request.dimension).unwrap_or(SHADER_BUFFER_LUT_DIM);
    if request.format != FrbLutExportFormat::HaldPng16
        && !(MIN_FRB_LUT_DIM..=MAX_FRB_LUT_DIM).contains(&dim)
    {
        return Err(format!(
            "LUT dimension {dim} out of supported range [{MIN_FRB_LUT_DIM}, {MAX_FRB_LUT_DIM}]"
        ));
    }
    if request.header_profile == LutHeaderProfile::LumixRealTimeVLog
        && request.input_space != LutInputSpace::PanasonicVLog
    {
        return Err(
            "V-Log real-time camera header requires Panasonic V-Log input space".to_string(),
        );
    }
    if request.sdr_headroom_stops.is_some()
        && !matches!(
            request.input_space,
            LutInputSpace::Srgb | LutInputSpace::LinearRec2020
        )
    {
        return Err(
            "SDR headroom stops only apply to sRGB or Linear Rec.2020 input spaces".to_string(),
        );
    }

    let stem = sanitize_stem(&request.file_stem);
    let config = LutExportConfig {
        input_space: request.input_space,
        output_space: request.output_space,
        dimension: dim,
        title: request.title,
        header_profile: request.header_profile,
        sdr_headroom_stops: request.sdr_headroom_stops,
    };
    let recipe = &request.recipe;
    let stock_id = request.stock_id;
    let space_label = config.input_space.display_label();

    match request.format {
        FrbLutExportFormat::Cube => {
            let cube = export_recipe_cube_lut(recipe, stock_id, &config)?;
            let qa = if request.run_qa {
                let parsed = CubeLut3D::parse(&cube).map_err(|e| e.to_string())?;
                Some(compute_single_qa(&parsed, recipe, stock_id, &config))
            } else {
                None
            };
            Ok(FrbLutExportResult {
                artifacts: vec![FrbLutExportArtifact {
                    relative_path: format!("{stem}.cube"),
                    bytes: cube.into_bytes(),
                }],
                qa,
                summary: format!("Exported {dim}³ .cube LUT ({space_label})"),
            })
        }
        FrbLutExportFormat::Autodesk3dl => {
            let text_3dl = export_recipe_3dl_lut(recipe, stock_id, &config)?;
            let qa = if request.run_qa {
                let parsed = parse_3dl_lut(&text_3dl).map_err(|e| e.to_string())?;
                Some(compute_single_qa(&parsed, recipe, stock_id, &config))
            } else {
                None
            };
            Ok(FrbLutExportResult {
                artifacts: vec![FrbLutExportArtifact {
                    relative_path: format!("{stem}.3dl"),
                    bytes: text_3dl.into_bytes(),
                }],
                qa,
                summary: format!("Exported {dim}³ 12-bit .3dl LUT ({space_label})"),
            })
        }
        FrbLutExportFormat::HaldPng16 => {
            let (geom, png_bytes) =
                export_recipe_hald_clut_png16(recipe, stock_id, &config, request.hald_level)?;
            let qa = if request.run_qa {
                let parsed = decode_hald_png16_lut(&png_bytes, config.input_space)?;
                Some(compute_single_qa(&parsed, recipe, stock_id, &config))
            } else {
                None
            };
            Ok(FrbLutExportResult {
                artifacts: vec![FrbLutExportArtifact {
                    relative_path: format!("{stem}_hald{}.png", geom.level),
                    bytes: png_bytes,
                }],
                qa,
                summary: format!(
                    "Exported Hald L{} ({}³, {}×{} 16-bit PNG)",
                    geom.level, geom.lut_dimension, geom.image_side, geom.image_side
                ),
            })
        }
        FrbLutExportFormat::OcioV2Single => {
            let cube = export_recipe_cube_lut(recipe, stock_id, &config)?;
            let qa = if request.run_qa {
                let parsed = CubeLut3D::parse(&cube).map_err(|e| e.to_string())?;
                Some(compute_single_qa(&parsed, recipe, stock_id, &config))
            } else {
                None
            };
            let cube_name = format!("{stem}.cube");
            let ocio = build_recipe_ocio_v2_config(
                &config,
                OcioLutTopology::Single {
                    lut_filename: cube_name.clone(),
                },
            );
            Ok(FrbLutExportResult {
                artifacts: vec![
                    FrbLutExportArtifact {
                        relative_path: format!("{stem}_ocio/{OCIO_CONFIG_FILENAME}"),
                        bytes: ocio.into_bytes(),
                    },
                    FrbLutExportArtifact {
                        relative_path: format!("{stem}_ocio/{OCIO_LUTS_SUBDIR}/{cube_name}"),
                        bytes: cube.into_bytes(),
                    },
                ],
                qa,
                summary: format!("Exported OCIO v2 {dim}³ bundle ({space_label})"),
            })
        }
        FrbLutExportFormat::CubeSplitNegPrint => {
            let pair = export_split_negative_print_cube_luts(recipe, stock_id, &config)?;
            let qa = if request.run_qa {
                let neg = CubeLut3D::parse(&pair.negative_cube).map_err(|e| e.to_string())?;
                let prt = CubeLut3D::parse(&pair.print_cube).map_err(|e| e.to_string())?;
                Some(compute_split_qa(&neg, &prt, recipe, stock_id, &config))
            } else {
                None
            };
            Ok(FrbLutExportResult {
                artifacts: vec![
                    FrbLutExportArtifact {
                        relative_path: format!("{stem}_negative.cube"),
                        bytes: pair.negative_cube.into_bytes(),
                    },
                    FrbLutExportArtifact {
                        relative_path: format!("{stem}_print.cube"),
                        bytes: pair.print_cube.into_bytes(),
                    },
                ],
                qa,
                summary: format!("Exported split 2-LUT {dim}³ Negative + Print ({space_label})"),
            })
        }
        FrbLutExportFormat::OcioV2SplitNegPrint => {
            let pair = export_split_negative_print_cube_luts(recipe, stock_id, &config)?;
            let qa = if request.run_qa {
                let neg = CubeLut3D::parse(&pair.negative_cube).map_err(|e| e.to_string())?;
                let prt = CubeLut3D::parse(&pair.print_cube).map_err(|e| e.to_string())?;
                Some(compute_split_qa(&neg, &prt, recipe, stock_id, &config))
            } else {
                None
            };
            let neg_name = format!("{stem}_negative.cube");
            let prt_name = format!("{stem}_print.cube");
            let ocio = build_recipe_ocio_v2_config(
                &config,
                OcioLutTopology::SplitNegativePrint {
                    negative_lut_filename: neg_name.clone(),
                    print_lut_filename: prt_name.clone(),
                    fog_headroom_d: SPLIT_NEG_WIRE_MIN_DENSITY,
                    max_density_d: SPLIT_NEG_WIRE_MAX_DENSITY,
                },
            );
            Ok(FrbLutExportResult {
                artifacts: vec![
                    FrbLutExportArtifact {
                        relative_path: format!("{stem}_ocio/{OCIO_CONFIG_FILENAME}"),
                        bytes: ocio.into_bytes(),
                    },
                    FrbLutExportArtifact {
                        relative_path: format!("{stem}_ocio/{OCIO_LUTS_SUBDIR}/{neg_name}"),
                        bytes: pair.negative_cube.into_bytes(),
                    },
                    FrbLutExportArtifact {
                        relative_path: format!("{stem}_ocio/{OCIO_LUTS_SUBDIR}/{prt_name}"),
                        bytes: pair.print_cube.into_bytes(),
                    },
                ],
                qa,
                summary: format!("Exported OCIO v2 split {dim}³ Negative + Print ({space_label})"),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CRC32_IEEE_POLY: u32 = 0xEDB8_8320;
    const HUGE_HALD_EDGE: u32 = 100_000;

    fn crc32_ieee(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFF_u32;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (CRC32_IEEE_POLY & mask);
            }
        }
        !crc
    }

    #[test]
    fn decode_hald_png16_lut_rejects_oversized_header() {
        let mut ihdr = Vec::with_capacity(17);
        ihdr.extend_from_slice(b"IHDR");
        ihdr.extend_from_slice(&HUGE_HALD_EDGE.to_be_bytes());
        ihdr.extend_from_slice(&HUGE_HALD_EDGE.to_be_bytes());
        ihdr.extend_from_slice(&[16, 2, 0, 0, 0]);
        let mut png = Vec::with_capacity(33);
        png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        png.extend_from_slice(&13_u32.to_be_bytes());
        png.extend_from_slice(&ihdr);
        png.extend_from_slice(&crc32_ieee(&ihdr).to_be_bytes());
        assert!(decode_hald_png16_lut(&png, LutInputSpace::Srgb).is_err());
    }
}
