//! 3D Lookup Table CLI operations across `.cube`, Autodesk `.3dl`, 16-bit Hald-CLUT PNG,
//! `OpenColorIO` v2 (`config.ocio`) bundles, split 2-LUT negative+print topologies, and numerical QA.

use std::{
    fs,
    path::{Path, PathBuf},
};

use cube_lut::{
    CubeLutQaIssue, CubeLutQaReport, CubeLutQaThresholds, OcioLutTopology, analyze_cube_lut_qa,
    ciede2000_srgb, evaluate_lut_round_trip_de00, parse_3dl_lut,
};

use crate::{
    cli::{
        args::{EmulsionOverrideArgs, LutFormatArg, LutTopologyArg},
        emulsion::{DeferredCliOverrides, apply_emulsion_overrides_deferred},
        preset_ops::resolve_preset_by_query,
    },
    color_science::{
        SPLIT_NEG_WIRE_MAX_DENSITY, SPLIT_NEG_WIRE_MIN_DENSITY,
        aces_cct::{
            DEFAULT_HALD_LEVEL, LutExportConfig, LutHeaderProfile, LutInputSpace,
            build_recipe_ocio_v2_config, evaluate_recipe_lut_samples,
            evaluate_split_cascade_oracle_samples, export_recipe_3dl_lut, export_recipe_cube_lut,
            export_recipe_hald_clut_png16, export_split_negative_print_cube_luts,
        },
        working_space::OutputColorSpace,
    },
    constants::{RGB_CHANNEL_B, RGB_CHANNEL_G, RGB_CHANNEL_R},
    presets::{CubeLut3D, FilmStockId, SHADER_BUFFER_LUT_DIM},
    recipe::FilmRecipe,
};

const LUT_3D_DIMENSION_EXPONENT: u32 = 3;
const LUT_MIDPOINT_COORDINATES: [f32; 3] = [0.5, 0.5, 0.5];
const OFF_GRID_QA_SAMPLES_PER_AXIS: usize = 7;
const DEFAULT_UNTITLED_LUT: &str = "Untitled";
const EXT_3DL: &str = "3dl";
const EXT_PNG: &str = "png";
const OCIO_CONFIG_FILENAME: &str = "config.ocio";
const OCIO_LUTS_SUBDIR: &str = "luts";
pub const DEFAULT_CUSTOM_RECIPE_STEM: &str = "custom_recipe";
pub const DEFAULT_EXPORT_LOOK_SLUG: &str = "filmic_look";

/// Strongly-typed request payload for [`export_lut_configured`].
#[derive(Debug)]
pub struct LutExportCliRequest<'a> {
    /// Explicit output file/directory path (`None` derives from `<slug>` and `format`).
    pub output_path: Option<&'a Path>,
    /// Preset query (`slug`, code, or display name), mutually exclusive with `recipe_path`.
    pub preset: Option<&'a str>,
    /// Path to a `.filmic` recipe JSON file, mutually exclusive with `preset`.
    pub recipe_path: Option<&'a Path>,
    /// Optional explicit LUT header `TITLE`.
    pub title: Option<&'a str>,
    /// Optional emulsion and darkroom parameter overrides.
    pub emulsion_args: Option<&'a EmulsionOverrideArgs>,
    /// Legacy `--aces-cct` flag (must not conflict with a non-`AcesCct` `input_space`).
    pub aces_cct_flag: bool,
    /// Optional explicit input color encoding (`None` defaults to `LutInputSpace::AcesCct`).
    pub input_space: Option<LutInputSpace>,
    /// Target display output gamut (`sRGB` or `DisplayP3`).
    pub output_space: OutputColorSpace,
    /// Delivery LUT format (`.cube`, `.3dl`, 16-bit Hald PNG, or `OpenColorIO` v2 bundle).
    pub format: LutFormatArg,
    /// Pipeline topology (`Single` 1-LUT or `SplitNegPrint` 2-LUT with `-0.20 D` fog headroom).
    pub topology: LutTopologyArg,
    /// Hald-CLUT level `2..=12` when `format == LutFormatArg::HaldPng`.
    pub hald_level: u8,
    /// Cubic lattice edge dimension (`2..=128`).
    pub dimension: usize,
    /// Optional vendor header profile (`Standard` or `LumixRealTimeVLog`).
    pub header_profile: LutHeaderProfile,
    /// Optional exposure headroom stops above 18% mid-gray for SDR/linear inputs.
    pub sdr_headroom_stops: Option<f32>,
    /// When `true`, runs structural + off-grid tetrahedral CIE ΔE₀₀ round-trip QA after export.
    pub run_qa: bool,
}

fn read_and_parse_lut(path: &Path, parse_err_prefix: &str) -> Result<CubeLut3D, String> {
    let text = fs::read_to_string(path).map_err(|e| {
        format!(
            "Failed to read LUT file '{}': {}",
            path.display(),
            crate::cli::sanitize_error(e)
        )
    })?;
    let is_3dl = path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(EXT_3DL));
    let parsed = if is_3dl {
        parse_3dl_lut(&text)
    } else {
        CubeLut3D::parse(&text)
    };
    parsed.map_err(|e| {
        format!(
            "{parse_err_prefix} '{}': {}",
            path.display(),
            crate::cli::sanitize_error(e)
        )
    })
}

fn format_qa_issue(issue: &CubeLutQaIssue) -> String {
    match issue {
        CubeLutQaIssue::NonFiniteEntries { count } => {
            format!("{count} non-finite (NaN/Inf) entries")
        }
        CubeLutQaIssue::NeutralDiagonalReversal { count, min_step } => {
            format!("{count} neutral diagonal luma reversal(s) (min step {min_step:.5})")
        }
        CubeLutQaIssue::NegativeJacobianFold { count, min_det } => {
            format!("{count} negative-Jacobian fold cell(s) (min det {min_det:.5})")
        }
        CubeLutQaIssue::ExcessiveRipple {
            max_second_diff,
            limit,
        } => format!("max 2nd-diff ripple {max_second_diff:.5} exceeds limit {limit:.5}"),
        CubeLutQaIssue::OutOfUnitRange { count } => {
            format!("{count} out-of-range [0..1] entries")
        }
    }
}

fn print_qa_summary(qa: &CubeLutQaReport) {
    println!(
        "  QA bounds:    min=[{:.4}, {:.4}, {:.4}] max=[{:.4}, {:.4}, {:.4}] (oob={}, non-finite={})",
        qa.min_output[0],
        qa.min_output[1],
        qa.min_output[2],
        qa.max_output[0],
        qa.max_output[1],
        qa.max_output[2],
        qa.out_of_unit_range_count,
        qa.non_finite_count
    );
    println!(
        "  Neutral axis: reversals={} min_luma_step={:.5} max_chroma_spread={:.4}",
        qa.neutral_diagonal_reversals, qa.neutral_min_luma_step, qa.max_neutral_chroma
    );
    println!(
        "  Jacobian/d2:  folds={} min_det={:.5} max_cond={:.2} max_d2={:.5} rms_d2={:.5} tet_vs_tri={:.5}",
        qa.negative_jacobian_cells,
        qa.min_jacobian_det,
        qa.max_jacobian_cond,
        qa.max_second_diff,
        qa.rms_second_diff,
        qa.tetra_vs_trilinear_max_delta
    );
}

/// Inspects a 3D `.cube` or `.3dl` LUT file (title, dimensions, domain, midpoint, QA metrics).
///
/// # Errors
///
/// Returns an error message if the file cannot be read or parsed.
pub fn inspect_lut(path: &Path) -> Result<(), String> {
    let lut = read_and_parse_lut(path, "Failed to parse 3D LUT")?;
    println!("{}", crate::constants::BOX_DIVIDER);
    println!("3D Lookup Table: {}", path.display());
    println!("{}", crate::constants::BOX_DIVIDER);
    println!(
        "Title:          {}",
        lut.title.as_deref().unwrap_or(DEFAULT_UNTITLED_LUT)
    );
    println!(
        "Dimension:      {}³ ({} lattice points)",
        lut.dimension,
        lut.dimension.pow(LUT_3D_DIMENSION_EXPONENT)
    );
    println!(
        "Domain Min:     [{:.3}, {:.3}, {:.3}]",
        lut.domain_min[RGB_CHANNEL_R], lut.domain_min[RGB_CHANNEL_G], lut.domain_min[RGB_CHANNEL_B]
    );
    println!(
        "Domain Max:     [{:.3}, {:.3}, {:.3}]",
        lut.domain_max[RGB_CHANNEL_R], lut.domain_max[RGB_CHANNEL_G], lut.domain_max[RGB_CHANNEL_B]
    );
    let center_sample = lut.sample_tetrahedral(LUT_MIDPOINT_COORDINATES);
    println!(
        "Midpoint RGB:   [{:.4}, {:.4}, {:.4}]",
        center_sample[RGB_CHANNEL_R], center_sample[RGB_CHANNEL_G], center_sample[RGB_CHANNEL_B]
    );
    let qa = analyze_cube_lut_qa(&lut, &CubeLutQaThresholds::default());
    print_qa_summary(&qa);
    println!("{}", crate::constants::BOX_DIVIDER);
    Ok(())
}

/// Validates syntax, lattice integrity, and numeric QA metrics of a 3D `.cube` or `.3dl` LUT file.
///
/// # Errors
///
/// Returns an error message if reading/parsing fails or if `strict` QA detects structural issues.
pub fn validate_lut_with_qa(path: &Path, strict: bool) -> Result<(), String> {
    let lut = read_and_parse_lut(path, "Invalid 3D LUT")?;
    let name = lut
        .title
        .as_deref()
        .or_else(|| path.file_name().and_then(|n| n.to_str()))
        .unwrap_or(DEFAULT_UNTITLED_LUT);
    let thresholds = CubeLutQaThresholds::default();
    let qa = analyze_cube_lut_qa(&lut, &thresholds);
    let issues = qa.issues(&thresholds);
    println!(
        "✓ LUT '{name}' is syntactically valid: {}³ lattice ({} points), domain [{:.2}..{:.2}]",
        lut.dimension,
        lut.dimension.pow(LUT_3D_DIMENSION_EXPONENT),
        lut.domain_min[RGB_CHANNEL_R],
        lut.domain_max[RGB_CHANNEL_R]
    );
    print_qa_summary(&qa);
    if !issues.is_empty() {
        let joined = issues
            .iter()
            .map(format_qa_issue)
            .collect::<Vec<_>>()
            .join("; ");
        if strict {
            return Err(format!("Strict LUT QA failed for '{name}': {joined}"));
        }
        println!("  ⚠ QA notice(s): {joined}");
    }
    Ok(())
}

/// Validates syntax and lattice integrity of a 3D `.cube` or `.3dl` LUT file (non-strict summary).
///
/// # Errors
///
/// Returns an error message if reading or parsing fails.
pub fn validate_lut(path: &Path) -> Result<(), String> {
    validate_lut_with_qa(path, false)
}

fn ensure_parent_dir(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
    {
        fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Failed to create output directory '{}': {}",
                parent.display(),
                crate::cli::sanitize_error(e)
            )
        })?;
    }
    Ok(())
}

fn write_bytes_checked(path: &Path, bytes: &[u8]) -> Result<(), String> {
    ensure_parent_dir(path)?;
    fs::write(path, bytes).map_err(|e| {
        format!(
            "Failed to write LUT artifact '{}': {}",
            path.display(),
            crate::cli::sanitize_error(e)
        )
    })
}

fn resolve_file_output_path(explicit: Option<&Path>, default_slug: &str, ext: &str) -> PathBuf {
    match explicit {
        Some(path) => {
            if path
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(ext))
            {
                path.to_path_buf()
            } else {
                path.with_extension(ext)
            }
        }
        None => PathBuf::from(format!("{default_slug}.{ext}")),
    }
}

fn apply_lut_emulsion_overrides(
    recipe: &mut FilmRecipe,
    emulsion: &EmulsionOverrideArgs,
) -> Result<(), String> {
    crate::cli::emulsion::reject_raw_develop_overrides_if_active(
        &emulsion.raw_develop,
        "3D LUT export (`filmic lut export`)",
    )?;
    let DeferredCliOverrides {
        glass_filter,
        optical_mist,
    } = apply_emulsion_overrides_deferred(recipe, emulsion)?;
    if optical_mist.is_some() {
        return Err(
            "Optical mist PSF (--mist-profile / --mist-strength) is a spatial 2D convolution and cannot be baked into a point-wise 3D LUT"
                .to_string(),
        );
    }
    if let Some(flt) = glass_filter {
        *recipe = recipe.for_rgb_input();
        if flt == crate::color_science::SpectralGlassFilter::DidymiumSodiumNotch {
            recipe.spectral_glass_filter = flt;
        } else {
            recipe.spectral_glass_filter = crate::color_science::SpectralGlassFilter::None;
            flt.apply_to_recipe_matrix(recipe);
        }
    }
    Ok(())
}

fn print_single_lut_qa(
    lut: &CubeLut3D,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    config: &LutExportConfig,
) {
    let qa = analyze_cube_lut_qa(lut, &CubeLutQaThresholds::default());
    print_qa_summary(&qa);
    let rt = evaluate_lut_round_trip_de00(lut, OFF_GRID_QA_SAMPLES_PER_AXIS, |coords| {
        evaluate_recipe_lut_samples(coords, recipe, stock_id, config)
    });
    println!(
        "  Round-trip ΔE00 ({} off-grid pts): mean={:.3} p99={:.3} max={:.3}",
        rt.sample_count, rt.mean_de00, rt.p99_de00, rt.max_de00
    );
}

#[expect(
    clippy::cast_precision_loss,
    reason = "small off-grid sample count fits cleanly in f32"
)]
fn print_split_lut_qa(
    neg_lut: &CubeLut3D,
    prt_lut: &CubeLut3D,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    config: &LutExportConfig,
) {
    let steps = OFF_GRID_QA_SAMPLES_PER_AXIS;
    let inv = 1.0_f32 / (steps as f32);
    let mut coords = Vec::with_capacity(steps * steps * steps);
    for bi in 0..steps {
        let bv = ((bi as f32) + 0.5) * inv;
        for gi in 0..steps {
            let gv = ((gi as f32) + 0.5) * inv;
            for ri in 0..steps {
                coords.push([((ri as f32) + 0.5) * inv, gv, bv]);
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
    let n = errs.len();
    let mean = errs.iter().map(|&v| f64::from(v)).sum::<f64>() / (n as f64);
    let p99 = errs[((n - 1) * 99) / 100];
    println!(
        "  Split 2-LUT composed ΔE00 ({n} off-grid pts): mean={mean:.3} p99={p99:.3} max={:.3}",
        errs[n - 1]
    );
}

fn validate_request_flags(req: &LutExportCliRequest<'_>) -> Result<LutInputSpace, String> {
    let resolved_input = match (req.aces_cct_flag, req.input_space) {
        (true, Some(space)) if space != LutInputSpace::AcesCct => {
            return Err(format!(
                "Conflicting flags: --aces-cct cannot be combined with --input-space ({})",
                space.display_label()
            ));
        }
        (_, Some(space)) => space,
        (_, None) => LutInputSpace::AcesCct,
    };
    if req.header_profile == LutHeaderProfile::LumixRealTimeVLog
        && resolved_input != LutInputSpace::PanasonicVLog
    {
        return Err(format!(
            "--header-profile lumix-vlog requires --input-space v-log (got {})",
            resolved_input.display_label()
        ));
    }
    if req.sdr_headroom_stops.is_some()
        && !matches!(
            resolved_input,
            LutInputSpace::Srgb | LutInputSpace::LinearRec2020
        )
    {
        return Err(format!(
            "--sdr-headroom-stops only applies to srgb or linear-rec2020 inputs (got {})",
            resolved_input.display_label()
        ));
    }
    if req.topology == LutTopologyArg::SplitNegPrint
        && !matches!(req.format, LutFormatArg::Cube | LutFormatArg::OcioV2)
    {
        return Err(
            "--topology split-neg-print requires --format cube or --format ocio2".to_string(),
        );
    }
    Ok(resolved_input)
}

fn write_split_export(
    req: &LutExportCliRequest<'_>,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    default_slug: &str,
    config: &LutExportConfig,
) -> Result<(), String> {
    if config.dimension < SHADER_BUFFER_LUT_DIM {
        eprintln!(
            "  ⚠ Notice: --topology split-neg-print at {}³ increases tetrahedral error across the negative density wire; >= {SHADER_BUFFER_LUT_DIM}³ is recommended.",
            config.dimension
        );
    }
    let pair = export_split_negative_print_cube_luts(recipe, stock_id, config)
        .map_err(crate::cli::sanitize_error)?;
    if req.format == LutFormatArg::OcioV2 {
        let bundle_dir = req.output_path.map_or_else(
            || PathBuf::from(format!("{default_slug}_ocio")),
            Path::to_path_buf,
        );
        let luts_dir = bundle_dir.join(OCIO_LUTS_SUBDIR);
        let neg_name = format!("{default_slug}_negative.cube");
        let prt_name = format!("{default_slug}_print.cube");
        write_bytes_checked(&luts_dir.join(&neg_name), pair.negative_cube.as_bytes())?;
        write_bytes_checked(&luts_dir.join(&prt_name), pair.print_cube.as_bytes())?;
        let ocio_text = build_recipe_ocio_v2_config(
            config,
            OcioLutTopology::SplitNegativePrint {
                negative_lut_filename: neg_name,
                print_lut_filename: prt_name,
                fog_headroom_d: SPLIT_NEG_WIRE_MIN_DENSITY,
                max_density_d: SPLIT_NEG_WIRE_MAX_DENSITY,
            },
        );
        let cfg_path = bundle_dir.join(OCIO_CONFIG_FILENAME);
        write_bytes_checked(&cfg_path, ocio_text.as_bytes())?;
        println!(
            "✓ Exported OpenColorIO v2 split Negative+Print {}³ bundle to {}",
            config.dimension,
            cfg_path.display()
        );
    } else {
        let base = resolve_file_output_path(
            req.output_path,
            default_slug,
            crate::constants::CUBE_EXTENSION_STR,
        );
        let stem = base
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(default_slug);
        let parent = base.parent().unwrap_or_else(|| Path::new(""));
        let neg_path = parent.join(format!("{stem}_negative.cube"));
        let prt_path = parent.join(format!("{stem}_print.cube"));
        write_bytes_checked(&neg_path, pair.negative_cube.as_bytes())?;
        write_bytes_checked(&prt_path, pair.print_cube.as_bytes())?;
        println!(
            "✓ Exported split 2-LUT ({}³, fog headroom [{SPLIT_NEG_WIRE_MIN_DENSITY:.2}..{SPLIT_NEG_WIRE_MAX_DENSITY:.2} D]) to {} and {}",
            config.dimension,
            neg_path.display(),
            prt_path.display()
        );
    }
    if req.run_qa {
        let neg_lut = CubeLut3D::parse(&pair.negative_cube).map_err(|e| e.to_string())?;
        let prt_lut = CubeLut3D::parse(&pair.print_cube).map_err(|e| e.to_string())?;
        print_split_lut_qa(&neg_lut, &prt_lut, recipe, stock_id, config);
    }
    Ok(())
}

fn write_single_export(
    req: &LutExportCliRequest<'_>,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    default_slug: &str,
    config: &LutExportConfig,
) -> Result<(), String> {
    let label = config.input_space.display_label();
    match req.format {
        LutFormatArg::Cube => {
            let out_path = resolve_file_output_path(
                req.output_path,
                default_slug,
                crate::constants::CUBE_EXTENSION_STR,
            );
            let cube = export_recipe_cube_lut(recipe, stock_id, config)
                .map_err(crate::cli::sanitize_error)?;
            write_bytes_checked(&out_path, cube.as_bytes())?;
            println!(
                "✓ Exported {label} {}³ .cube 3D LUT to {}",
                config.dimension,
                out_path.display()
            );
            if req.run_qa {
                let parsed = CubeLut3D::parse(&cube).map_err(|e| e.to_string())?;
                print_single_lut_qa(&parsed, recipe, stock_id, config);
            }
        }
        LutFormatArg::Autodesk3dl => {
            let out_path = resolve_file_output_path(req.output_path, default_slug, EXT_3DL);
            let text_3dl = export_recipe_3dl_lut(recipe, stock_id, config)
                .map_err(crate::cli::sanitize_error)?;
            write_bytes_checked(&out_path, text_3dl.as_bytes())?;
            println!(
                "✓ Exported {label} {}³ 12-bit .3dl LUT to {}",
                config.dimension,
                out_path.display()
            );
            if req.run_qa {
                let parsed = parse_3dl_lut(&text_3dl).map_err(|e| e.to_string())?;
                print_single_lut_qa(&parsed, recipe, stock_id, config);
            }
        }
        LutFormatArg::HaldPng => {
            let default_hald = format!("{default_slug}_hald{}", req.hald_level);
            let out_path = resolve_file_output_path(req.output_path, &default_hald, EXT_PNG);
            let (geom, png_bytes) =
                export_recipe_hald_clut_png16(recipe, stock_id, config, req.hald_level)
                    .map_err(crate::cli::sanitize_error)?;
            write_bytes_checked(&out_path, &png_bytes)?;
            println!(
                "✓ Exported {label} Hald-CLUT level {} ({}³, {}×{} 16-bit PNG) to {}",
                geom.level,
                geom.lut_dimension,
                geom.image_side,
                geom.image_side,
                out_path.display()
            );
        }
        LutFormatArg::OcioV2 => {
            let bundle_dir = req.output_path.map_or_else(
                || PathBuf::from(format!("{default_slug}_ocio")),
                Path::to_path_buf,
            );
            let cube_name = format!("{default_slug}.cube");
            let cube = export_recipe_cube_lut(recipe, stock_id, config)
                .map_err(crate::cli::sanitize_error)?;
            write_bytes_checked(
                &bundle_dir.join(OCIO_LUTS_SUBDIR).join(&cube_name),
                cube.as_bytes(),
            )?;
            let ocio_text = build_recipe_ocio_v2_config(
                config,
                OcioLutTopology::Single {
                    lut_filename: cube_name,
                },
            );
            let cfg_path = bundle_dir.join(OCIO_CONFIG_FILENAME);
            write_bytes_checked(&cfg_path, ocio_text.as_bytes())?;
            println!(
                "✓ Exported OpenColorIO v2 {label} {}³ bundle to {}",
                config.dimension,
                cfg_path.display()
            );
            if req.run_qa {
                let parsed = CubeLut3D::parse(&cube).map_err(|e| e.to_string())?;
                print_single_lut_qa(&parsed, recipe, stock_id, config);
            }
        }
    }
    Ok(())
}

/// Exports a 3D look LUT (`.cube`, `.3dl`, 16-bit Hald PNG, or `OpenColorIO` v2 bundle) in either
/// single-LUT or split 2-LUT (`Negative` + `Print`) topology with optional numerical QA.
///
/// # Errors
///
/// Returns an error message on conflicting CLI flags, unsupported spatial overrides, invalid
/// dimension/headroom parameters, synthesis/QA parsing errors, or filesystem write failure.
pub fn export_lut_configured(req: &LutExportCliRequest<'_>) -> Result<(), String> {
    let resolved_input = validate_request_flags(req)?;
    let (mut recipe, stock_id, default_slug) = match (req.preset, req.recipe_path) {
        (Some(_), Some(_)) => {
            return Err(crate::cli::args::ERR_PRESET_RECIPE_MUTUALLY_EXCLUSIVE.to_string());
        }
        (Some(p), None) => {
            let preset = resolve_preset_by_query(p)?;
            (preset.recipe, Some(preset.id), preset.slug)
        }
        (None, Some(r_path)) => {
            let path_str = r_path.to_string_lossy();
            let loaded = FilmRecipe::load_from_file(&path_str).map_err(|e| {
                format!(
                    "Failed to load recipe '{path_str}': {}",
                    crate::cli::sanitize_error(e)
                )
            })?;
            let stem = r_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(DEFAULT_CUSTOM_RECIPE_STEM);
            (
                crate::recipe::sanitize_recipe(loaded),
                None,
                stem.to_string(),
            )
        }
        (None, None) => (
            FilmRecipe::default(),
            None,
            DEFAULT_EXPORT_LOOK_SLUG.to_string(),
        ),
    };
    if let Some(emulsion) = req.emulsion_args {
        apply_lut_emulsion_overrides(&mut recipe, emulsion)?;
    }

    let default_title = if req.aces_cct_flag {
        format!("{} (ACEScct)", recipe.name)
    } else if req.input_space.is_some() {
        format!("{} ({})", recipe.name, resolved_input.display_label())
    } else {
        recipe.name.clone()
    };
    let config = LutExportConfig {
        input_space: resolved_input,
        output_space: req.output_space,
        dimension: req.dimension,
        title: req.title.unwrap_or(&default_title).to_string(),
        header_profile: req.header_profile,
        sdr_headroom_stops: req.sdr_headroom_stops,
    };

    if req.topology == LutTopologyArg::SplitNegPrint {
        write_split_export(req, &recipe, stock_id, &default_slug, &config)
    } else {
        write_single_export(req, &recipe, stock_id, &default_slug, &config)
    }
}

/// Exports a 33³ `ACEScct` `.cube` 3D LUT for a film stock preset or recipe.
///
/// # Errors
///
/// Returns an error message if preset resolution fails, unsupported spatial overrides are
/// supplied, `.cube` synthesis fails, or writing the output file fails.
pub fn export_lut_with_options(
    output_path_opt: Option<&Path>,
    preset_opt: Option<&str>,
    recipe_path_opt: Option<&Path>,
    title_opt: Option<&str>,
    emulsion_args_opt: Option<&EmulsionOverrideArgs>,
    aces_cct: bool,
) -> Result<(), String> {
    export_lut_configured(&LutExportCliRequest {
        output_path: output_path_opt,
        preset: preset_opt,
        recipe_path: recipe_path_opt,
        title: title_opt,
        emulsion_args: emulsion_args_opt,
        aces_cct_flag: aces_cct,
        input_space: None,
        output_space: OutputColorSpace::Srgb,
        format: LutFormatArg::Cube,
        topology: LutTopologyArg::Single,
        hald_level: DEFAULT_HALD_LEVEL,
        dimension: SHADER_BUFFER_LUT_DIM,
        header_profile: LutHeaderProfile::Standard,
        sdr_headroom_stops: None,
        run_qa: false,
    })
}
