use std::{fs, path::PathBuf};

use super::*;
use crate::{
    color_science::{
        bleach_bypass::BleachBypassMode, cross_processing::CrossProcessMode,
        infrared::InfraredMode, solarization::SolarizationMode, toning::DarkroomToner,
    },
    presets::all_film_stock_presets,
    recipe::FilmRecipe,
};

const EXPECTED_PRESET_COUNT: usize = 12;

#[test]
fn test_cli_presets_and_resolve_recipe() {
    list_presets();
    let all = all_film_stock_presets();
    assert_eq!(all.len(), EXPECTED_PRESET_COUNT);

    for entry in all {
        let by_slug = resolve_preset_by_query(&entry.slug).expect("Slug should resolve");
        assert_eq!(by_slug.id, entry.id);

        let by_code = resolve_preset_by_query(&entry.code).expect("Code should resolve");
        assert_eq!(by_code.id, entry.id);

        let by_name = resolve_preset_by_query(&entry.name).expect("Name should resolve");
        assert_eq!(by_name.id, entry.id);
    }

    let unknown = resolve_preset_by_query("nonexistent_preset");
    assert!(unknown.is_err());

    let default_recipe = resolve_recipe(None, None).expect("Default recipe should resolve");
    assert_eq!(default_recipe.name, FilmRecipe::default().name);

    let preset_recipe =
        resolve_recipe(Some("kodachrome-64"), None).expect("Kodachrome 64 should resolve");
    assert_eq!(preset_recipe.film_stock, Some(FilmStockId::Chrome64));

    let canonical_recipe =
        resolve_recipe(Some("chrome-64"), None).expect("Chrome 64 should resolve");
    assert_eq!(canonical_recipe.film_stock, Some(FilmStockId::Chrome64));

    for alias in preset_ops::STREET_NEG_ALIASES {
        let resolved = resolve_preset_by_query(alias).expect("Street Neg alias should resolve");
        assert_eq!(resolved.id, FilmStockId::StreetNeg);
    }

    // Mutual exclusion: preset + recipe at the same time must error
    let dummy_path = PathBuf::from("test.filmic");
    assert!(resolve_recipe(Some("chrome-64"), Some(&dummy_path)).is_err());
}

#[test]
fn test_preset_commands_info_and_export() {
    let tmp_dir = std::env::temp_dir();
    let pid = std::process::id();
    let export_path = tmp_dir.join(format!("filmic_export_test_{pid}.filmic"));

    show_preset_info("chrome-64").expect("show_preset_info should succeed");
    show_preset_info("KR-64").expect("show_preset_info with code should succeed");
    show_preset_info("kodachrome-64").expect("show_preset_info with alias should succeed");
    assert!(show_preset_info("nonexistent").is_err());

    export_preset("chrome-64", Some(&export_path)).expect("export_preset should succeed");
    assert!(export_path.exists());

    inspect_recipe(&export_path).expect("inspect_recipe should succeed");
    validate_recipe(&export_path).expect("validate_recipe should succeed");

    let formatted_path = tmp_dir.join(format!("filmic_formatted_test_{pid}.filmic"));
    format_recipe(&export_path, Some(&formatted_path)).expect("format_recipe should succeed");
    assert!(formatted_path.exists());

    fs::remove_file(&export_path).expect("Clean up export file");
    fs::remove_file(&formatted_path).expect("Clean up formatted file");
}

const FLOAT_COMPARISON_EPSILON: f32 = 1e-5;

#[test]
fn test_emulsion_override_parsing_and_application() {
    let mut recipe = FilmRecipe::default();
    let args = EmulsionOverrideArgs {
        bleach_bypass: Some("moderate".to_string()),
        bleach_intensity: Some(0.65),
        infrared: Some("aerochrome".to_string()),
        infrared_intensity: Some(0.85),
        cross_process: Some("e6-in-c41".to_string()),
        solarization: Some("dramatic".to_string()),
        solarization_intensity: Some(0.50),
        solarization_threshold: Some(0.40),
        toner: Some("cyanotype".to_string()),
        toner_intensity: Some(0.80),
        toner_balance: Some(0.25),
        zone_gamma: Some(1.45),
        zone_toe: Some(0.10),
        zone_shoulder: Some(0.15),
        ..EmulsionOverrideArgs::default()
    };

    apply_emulsion_overrides(&mut recipe, &args).expect("Overrides should apply cleanly");
    assert_eq!(recipe.bleach_bypass_mode, BleachBypassMode::Moderate50);
    assert!((recipe.bleach_bypass_intensity - 0.65).abs() < FLOAT_COMPARISON_EPSILON);
    assert_eq!(recipe.infrared_mode, InfraredMode::AerochromeEir);
    assert!((recipe.infrared_intensity - 0.85).abs() < FLOAT_COMPARISON_EPSILON);
    assert_eq!(recipe.cross_process_mode, CrossProcessMode::E6InC41);
    assert_eq!(recipe.solarization_mode, SolarizationMode::Dramatic);
    assert_eq!(recipe.darkroom_toner, DarkroomToner::Cyanotype);
    assert!((recipe.toner_balance - 0.25).abs() < FLOAT_COMPARISON_EPSILON);
    assert!((recipe.hd_gamma - 1.45).abs() < FLOAT_COMPARISON_EPSILON);
    assert!((recipe.hd_toe - 0.10).abs() < FLOAT_COMPARISON_EPSILON);
    assert!((recipe.hd_shoulder - 0.15).abs() < FLOAT_COMPARISON_EPSILON);
}

#[test]
fn test_emulsion_override_bounds_validation() {
    let mut recipe = FilmRecipe::default();
    let bad_bleach = EmulsionOverrideArgs {
        bleach_intensity: Some(1.5),
        ..Default::default()
    };
    assert!(apply_emulsion_overrides(&mut recipe, &bad_bleach).is_err());

    let bad_gamma = EmulsionOverrideArgs {
        zone_gamma: Some(0.1),
        ..Default::default()
    };
    assert!(apply_emulsion_overrides(&mut recipe, &bad_gamma).is_err());

    let bad_mode = EmulsionOverrideArgs {
        bleach_bypass: Some("invalid_mode".to_string()),
        ..Default::default()
    };
    assert!(apply_emulsion_overrides(&mut recipe, &bad_mode).is_err());
}

#[test]
fn test_preset_additional_aliases() {
    assert_eq!(
        resolve_preset_by_query("std")
            .expect("std should resolve")
            .slug,
        "standard"
    );
    assert_eq!(
        resolve_preset_by_query("neutral")
            .expect("neutral should resolve")
            .slug,
        "standard"
    );
    assert_eq!(
        resolve_preset_by_query("nostalgic")
            .expect("nostalgic should resolve")
            .slug,
        "nostalgic-sun"
    );
    assert_eq!(
        resolve_preset_by_query("sun-160")
            .expect("sun-160 should resolve")
            .slug,
        "nostalgic-sun"
    );
    assert_eq!(
        resolve_preset_by_query("ns160")
            .expect("ns160 should resolve")
            .slug,
        "nostalgic-sun"
    );
    for forbidden_brand in [
        "kodak-gold",
        "portra",
        "portra-160",
        "polaroid",
        "pan-f",
        "velvia",
    ] {
        assert!(
            resolve_preset_by_query(forbidden_brand).is_err(),
            "commercial brand alias '{forbidden_brand}' must not resolve"
        );
    }
}

#[test]
fn test_emulsion_canonical_parsing() {
    let mut recipe = FilmRecipe::default();
    let args = EmulsionOverrideArgs {
        bleach_bypass: Some("subtle-25".to_string()),
        infrared: Some("supercolor-590".to_string()),
        cross_process: Some("e6-in-c41".to_string()),
        solarization: Some("dramatic".to_string()),
        toner: Some("selenium".to_string()),
        ..Default::default()
    };
    apply_emulsion_overrides(&mut recipe, &args).expect("Canonical modes should resolve");
    assert_eq!(recipe.bleach_bypass_mode, BleachBypassMode::Subtle25);
    assert!(
        (recipe.bleach_bypass_intensity - 1.0).abs() < FLOAT_COMPARISON_EPSILON,
        "named CLI bleach override must seed intensity to 1.0 so effective_beta is not squared"
    );
    assert_eq!(recipe.infrared_mode, InfraredMode::SuperColor590);
    assert_eq!(recipe.cross_process_mode, CrossProcessMode::E6InC41);
    assert_eq!(recipe.solarization_mode, SolarizationMode::Dramatic);
    assert_eq!(recipe.darkroom_toner, DarkroomToner::Selenium);
}

#[test]
fn test_error_sanitization_single_line() {
    let multiline = "Error: File missing\n  at lib.rs:10\n  cause: not found\r\n";
    let sanitized = sanitize_error(multiline);
    assert!(!sanitized.contains('\n'));
    assert!(!sanitized.contains('\r'));
    assert_eq!(
        sanitized,
        "Error: File missing: at lib.rs:10: cause: not found"
    );
}

#[test]
fn test_subcommand_flag_parsing_preset() {
    let cli = Cli::try_parse_from(["filmic", "preset", "info", "-p", "chrome-64"])
        .expect("preset info -p should parse");
    if let Some(Commands::Preset {
        command: Some(command),
    }) = cli.command
    {
        assert!(matches!(
            command,
            PresetCommands::Info {
                preset_flag: Some(ref p),
                ..
            } if p == "chrome-64"
        ));
    } else {
        panic!("Expected preset info command");
    }

    let cli = Cli::try_parse_from([
        "filmic",
        "preset",
        "export",
        "--preset",
        "chrome-64",
        "-o",
        "out.filmic",
    ])
    .expect("preset export --preset -o should parse");
    if let Some(Commands::Preset {
        command: Some(command),
    }) = cli.command
    {
        assert!(matches!(
            command,
            PresetCommands::Export {
                preset_flag: Some(ref p),
                output: Some(ref out),
                ..
            } if p == "chrome-64" && out == &PathBuf::from("out.filmic")
        ));
    } else {
        panic!("Expected preset export command");
    }
}

#[test]
fn test_subcommand_flag_parsing_recipe() {
    let cli = Cli::try_parse_from(["filmic", "recipe", "inspect", "-r", "test.filmic"])
        .expect("recipe inspect -r should parse");
    if let Some(Commands::Recipe { command }) = cli.command {
        assert!(matches!(
            command,
            RecipeCommands::Inspect {
                recipe_flag: Some(ref r),
                ..
            } if r == &PathBuf::from("test.filmic")
        ));
    } else {
        panic!("Expected recipe inspect command");
    }

    let cli = Cli::try_parse_from([
        "filmic", "recipe", "diff", "-a", "a.filmic", "-b", "b.filmic",
    ])
    .expect("recipe diff -a -b should parse");
    if let Some(Commands::Recipe { command }) = cli.command {
        assert!(matches!(
            command,
            RecipeCommands::Diff {
                base_flag: Some(ref a),
                target_flag: Some(ref b),
                ..
            } if a == &PathBuf::from("a.filmic") && b == &PathBuf::from("b.filmic")
        ));
    } else {
        panic!("Expected recipe diff command");
    }

    let cli = Cli::try_parse_from(["filmic", "recipe", "diff", "-a", "a.filmic", "b.filmic"])
        .expect("recipe diff -a <BASE> <TARGET> should parse");
    if let Some(Commands::Recipe { command }) = cli.command {
        assert!(matches!(
            command,
            RecipeCommands::Diff {
                base_flag: Some(ref a),
                recipe_a: Some(ref b),
                ..
            } if a == &PathBuf::from("a.filmic") && b == &PathBuf::from("b.filmic")
        ));
    } else {
        panic!("Expected recipe diff command");
    }
}

#[test]
fn test_subcommand_flag_parsing_lut() {
    let cli = Cli::try_parse_from(["filmic", "lut", "info", "-l", "test.cube"])
        .expect("lut info -l should parse");
    if let Some(Commands::Lut { command }) = cli.command {
        assert!(matches!(
            command,
            LutCommands::Info {
                lut_flag: Some(ref l),
                ..
            } if l == &PathBuf::from("test.cube")
        ));
    } else {
        panic!("Expected lut info command");
    }

    let cli = Cli::try_parse_from([
        "filmic",
        "lut",
        "export",
        "-o",
        "out.cube",
        "--preset",
        "chrome-64",
        "--bleach-bypass",
        "moderate",
        "--solarization-threshold",
        "0.45",
    ])
    .expect("lut export -o -p with emulsion overrides should parse");
    if let Some(Commands::Lut { command }) = cli.command {
        assert!(matches!(
            command,
            LutCommands::Export {
                output: Some(ref o),
                preset_flag: Some(ref p),
                ref emulsion,
                ..
            } if o == &PathBuf::from("out.cube")
                && p == "chrome-64"
                && emulsion.bleach_bypass.as_deref() == Some("moderate")
                && emulsion.solarization_threshold == Some(0.45)
        ));
    } else {
        panic!("Expected lut export command");
    }

    let cli_pos = Cli::try_parse_from([
        "filmic",
        "lut",
        "export",
        "kodachrome-64",
        "-o",
        "my_kodachrome.cube",
    ])
    .expect("lut export <target> -o should parse");
    if let Some(Commands::Lut { command }) = cli_pos.command {
        assert!(matches!(
            command,
            LutCommands::Export {
                target: Some(ref t),
                output: Some(ref o),
                ..
            } if t == "kodachrome-64" && o == &PathBuf::from("my_kodachrome.cube")
        ));
    } else {
        panic!("Expected positional lut export command");
    }
}

#[test]
fn test_subcommand_flag_parsing_dng_and_scopes() {
    let cli = Cli::try_parse_from(["filmic", "dng", "inspect", "-i", "test.dng"])
        .expect("dng inspect -i should parse");
    if let Some(Commands::Dng { command }) = cli.command {
        assert!(matches!(
            command,
            DngCommands::Inspect {
                input_flag: Some(ref i),
                ..
            } if i == &PathBuf::from("test.dng")
        ));
    } else {
        panic!("Expected dng inspect command");
    }

    let cli = Cli::try_parse_from(["filmic", "scopes", "-i", "test.jpg"])
        .expect("scopes -i should parse");
    if let Some(Commands::Scopes { input_flag, .. }) = cli.command {
        assert_eq!(input_flag, Some(PathBuf::from("test.jpg")));
    } else {
        panic!("Expected scopes command");
    }
}

fn build_half_split_bayer_le(width: u32, height: u32, top: u16, bottom: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity((width * height * 2) as usize);
    for y in 0..height {
        let sample = if y < height / 2 { top } else { bottom };
        for _ in 0..width {
            out.extend_from_slice(&sample.to_le_bytes());
        }
    }
    out
}

#[test]
fn cli_unframed_develop_undoes_non_rggb_cfa_alignment() {
    use std::io::Cursor;

    use crate::{
        capture::transform::{PixelSize, TiffOrientation},
        pipeline::{
            cfa::BayerCfa,
            dng::{DngExportOptions, export_dng_with_options},
        },
    };

    const W: u32 = 32;
    const H: u32 = 24;
    const BRIGHT_SAMPLE: u16 = 56_000;
    const DARK_SAMPLE: u16 = 4_000;
    const QUALITY: u8 = 92;

    let dir = tempfile::tempdir().expect("tempdir");
    let bggr_le = build_half_split_bayer_le(W, H, BRIGHT_SAMPLE, DARK_SAMPLE);
    let bggr_dng_path = dir.path().join("bggr_top_bright.dng");
    let mut bggr_bytes = Vec::new();
    export_dng_with_options(
        Cursor::new(&mut bggr_bytes),
        &bggr_le,
        PixelSize {
            width: W,
            height: H,
        },
        &DngExportOptions {
            cfa: BayerCfa::Bggr,
            orientation: TiffOrientation::TopLeft,
            ..DngExportOptions::default()
        },
    )
    .expect("export BGGR DNG");
    fs::write(&bggr_dng_path, &bggr_bytes).expect("write BGGR DNG");

    let bggr_jpg_path = dir.path().join("bggr_out.jpg");
    execute_develop(
        &bggr_dng_path,
        &bggr_jpg_path,
        Some("standard"),
        None,
        &EmulsionOverrideArgs::default(),
        QUALITY,
    )
    .expect("develop BGGR DNG");
    let decoded_bggr = image::open(&bggr_jpg_path)
        .expect("decode BGGR output JPEG")
        .to_rgb8();
    assert_eq!((decoded_bggr.width(), decoded_bggr.height()), (W, H));
    let top_luma = u32::from(decoded_bggr.get_pixel(W / 2, 2).0[1]);
    let bottom_luma = u32::from(decoded_bggr.get_pixel(W / 2, H - 3).0[1]);
    assert!(
        top_luma > bottom_luma + 40,
        "BGGR alignment must be undone so top stays bright (top={top_luma}, bottom={bottom_luma})"
    );
}

#[test]
fn cli_develop_and_scopes_orient_rotated_dngs_and_diff_reads_photo_xmp() {
    use std::io::Cursor;

    use crate::{
        capture::{
            exif_xmp::build_recipe_xmp_packet,
            transform::{PixelSize, TiffOrientation},
        },
        pipeline::{
            cfa::BayerCfa,
            dng::{DngExportOptions, export_dng_with_options},
        },
        presets::FilmStockId,
    };

    const W: u32 = 32;
    const H: u32 = 24;
    const QUALITY: u8 = 92;

    let dir = tempfile::tempdir().expect("tempdir");
    let raw_le = build_half_split_bayer_le(W, H, 52_000, 8_000);
    let tungsten_recipe = resolve_recipe(Some("tungsten-800t"), None).expect("tungsten-800t");
    let xmp_xml = build_recipe_xmp_packet(&tungsten_recipe, Some(FilmStockId::Tungsten800T))
        .expect("build XMP");
    let rotated_dng_path = dir.path().join("rotated_portrait.dng");
    let mut rotated_bytes = Vec::new();
    export_dng_with_options(
        Cursor::new(&mut rotated_bytes),
        &raw_le,
        PixelSize {
            width: W,
            height: H,
        },
        &DngExportOptions {
            cfa: BayerCfa::Grbg,
            orientation: TiffOrientation::RightTop,
            xmp_packet: Some(xmp_xml.into_bytes()),
            ..DngExportOptions::default()
        },
    )
    .expect("export rotated GRBG DNG with XMP");
    fs::write(&rotated_dng_path, &rotated_bytes).expect("write rotated DNG");

    let rotated_jpg_path = dir.path().join("rotated_out.jpg");
    execute_develop(
        &rotated_dng_path,
        &rotated_jpg_path,
        Some("chrome-64"),
        None,
        &EmulsionOverrideArgs::default(),
        QUALITY,
    )
    .expect("develop rotated DNG");
    let decoded_rot = image::open(&rotated_jpg_path)
        .expect("decode rotated JPEG")
        .to_rgb8();
    assert_eq!(
        (decoded_rot.width(), decoded_rot.height()),
        (H, W),
        "32x24 RightTop DNG must develop to upright 24x32 portrait"
    );

    analyze_scopes(&rotated_dng_path).expect("analyze_scopes on rotated GRBG DNG");
    diff_recipes(&rotated_jpg_path, &rotated_dng_path)
        .expect("filmic diff must accept JPEG APP1 XMP and DNG TAG_XMP photos directly");
    diff_recipes(&rotated_jpg_path, Path::new("chrome-64"))
        .expect("filmic diff must accept photo XMP against built-in preset query");
}

const TEST_JPEG_MARKER_PREFIX: u8 = 0xFF;
const TEST_JPEG_SOF0_BASELINE: u8 = 0xC0;
const TEST_JPEG_SOF2_PROGRESSIVE: u8 = 0xC2;
const TEST_LUMA_SAMPLING_444: u8 = 0x11;
const TEST_LUMA_SAMPLING_420: u8 = 0x22;
const TEST_SOF_SAMPLING_OFFSET: usize = 11;

fn sof_marker_and_luma_sampling(jpeg: &[u8]) -> (u8, u8) {
    let pos = jpeg
        .windows(2)
        .position(|w| {
            w[0] == TEST_JPEG_MARKER_PREFIX
                && matches!(w[1], TEST_JPEG_SOF0_BASELINE | TEST_JPEG_SOF2_PROGRESSIVE)
        })
        .expect("JPEG must contain SOF0 or SOF2 marker");
    (jpeg[pos + 1], jpeg[pos + TEST_SOF_SAMPLING_OFFSET])
}

fn write_timestamped_test_dng(
    dir: &Path,
    filename: &str,
    width: u32,
    height: u32,
    source_ts: crate::capture::exif_xmp::CaptureTimestamp,
) -> (PathBuf, Vec<u8>) {
    use std::io::Cursor;

    use crate::{
        capture::transform::{PixelSize, TiffOrientation},
        pipeline::{
            cfa::BayerCfa,
            dng::{DngExportOptions, export_dng_with_options},
        },
    };

    const BRIGHT_SAMPLE: u16 = 54_000;
    const DARK_SAMPLE: u16 = 6_000;

    let bayer_le = build_half_split_bayer_le(width, height, BRIGHT_SAMPLE, DARK_SAMPLE);
    let dng_path = dir.join(filename);
    let mut dng_bytes = Vec::new();
    export_dng_with_options(
        Cursor::new(&mut dng_bytes),
        &bayer_le,
        PixelSize { width, height },
        &DngExportOptions {
            cfa: BayerCfa::Rggb,
            orientation: TiffOrientation::TopLeft,
            capture_time: Some(source_ts),
            ..DngExportOptions::default()
        },
    )
    .expect("export DNG with CaptureTimestamp");
    fs::write(&dng_path, &dng_bytes).expect("write source DNG");
    (dng_path, dng_bytes)
}

#[test]
fn cli_unframed_jpeg_uses_photo_encoder_sampling_and_preserves_capture_timestamp() {
    use crate::{
        capture::exif_xmp::{CaptureTimestamp, extract_capture_timestamp_from_photo},
        constants::{PHOTO_QUALITY_ARCHIVAL, PHOTO_QUALITY_BALANCED},
    };

    const W: u32 = 96;
    const H: u32 = 64;
    // 2026-07-15T22:30:45.678Z (+02:00 CEST => 2026:07:16 00:30:45 +02:00, subsec "678").
    const SHUTTER_UNIX_EPOCH_MS: i64 = 1_784_154_645_678;
    const CEST_OFFSET_MINUTES: i16 = 120;

    let dir = tempfile::tempdir().expect("tempdir");
    let source_ts = CaptureTimestamp {
        unix_epoch_ms: SHUTTER_UNIX_EPOCH_MS,
        utc_offset_minutes: CEST_OFFSET_MINUTES,
    };
    let (dng_path, dng_bytes) =
        write_timestamped_test_dng(dir.path(), "source_with_timestamp.dng", W, H, source_ts);
    assert_eq!(
        extract_capture_timestamp_from_photo(&dng_bytes),
        Some(source_ts),
        "source DNG must carry DateTimeOriginal + OffsetTimeOriginal + SubSecTimeOriginal"
    );

    let out_q88_path = dir.path().join("unframed_q88.jpg");
    let out_q95_path = dir.path().join("unframed_q95.jpg");
    execute_develop(
        &dng_path,
        &out_q88_path,
        Some("chrome-64"),
        None,
        &EmulsionOverrideArgs::default(),
        PHOTO_QUALITY_BALANCED,
    )
    .expect("unframed develop q88 JPEG");
    execute_develop(
        &dng_path,
        &out_q95_path,
        Some("chrome-64"),
        None,
        &EmulsionOverrideArgs::default(),
        PHOTO_QUALITY_ARCHIVAL,
    )
    .expect("unframed develop q95 JPEG");

    let q88_bytes = fs::read(&out_q88_path).expect("read q88 JPEG");
    let q95_bytes = fs::read(&out_q95_path).expect("read q95 JPEG");
    assert_eq!(
        sof_marker_and_luma_sampling(&q88_bytes),
        (TEST_JPEG_SOF0_BASELINE, TEST_LUMA_SAMPLING_420),
        "unframed CLI develop -q 88 must emit baseline SOF0 4:2:0 photo_encoder JPEG"
    );
    assert_eq!(
        sof_marker_and_luma_sampling(&q95_bytes),
        (TEST_JPEG_SOF0_BASELINE, TEST_LUMA_SAMPLING_444),
        "unframed CLI develop -q 95 must emit baseline 4:4:4 photo_encoder JPEG"
    );
    assert!(
        q88_bytes.len() < q95_bytes.len(),
        "q88 4:2:0 JPEG ({}) must be smaller than q95 4:4:4 JPEG ({})",
        q88_bytes.len(),
        q95_bytes.len()
    );
    assert_eq!(
        extract_capture_timestamp_from_photo(&q88_bytes),
        Some(source_ts),
        "unframed q88 JPEG must preserve source DateTimeOriginal + OffsetTimeOriginal"
    );
    assert_eq!(
        extract_capture_timestamp_from_photo(&q95_bytes),
        Some(source_ts),
        "unframed q95 JPEG must preserve source DateTimeOriginal + OffsetTimeOriginal"
    );
}

#[test]
fn cli_recipe_info_and_diff_accept_webp_photo_containers() {
    use crate::{
        capture::exif_xmp::{CaptureTimestamp, extract_capture_timestamp_from_photo, webp},
        constants::PHOTO_QUALITY_BALANCED,
    };

    const W: u32 = 48;
    const H: u32 = 32;
    const SHUTTER_UNIX_EPOCH_MS: i64 = 1_784_154_645_000;
    const PDT_OFFSET_MINUTES: i16 = -420;

    let dir = tempfile::tempdir().expect("tempdir");
    let source_ts = CaptureTimestamp {
        unix_epoch_ms: SHUTTER_UNIX_EPOCH_MS,
        utc_offset_minutes: PDT_OFFSET_MINUTES,
    };
    let (dng_path, _) = write_timestamped_test_dng(dir.path(), "webp_source.dng", W, H, source_ts);

    let webp_path = dir.path().join("graded_out.webp");
    let jpg_path = dir.path().join("graded_out.jpg");
    execute_develop(
        &dng_path,
        &webp_path,
        Some("chrome-64"),
        None,
        &EmulsionOverrideArgs::default(),
        PHOTO_QUALITY_BALANCED,
    )
    .expect("develop WebP");
    execute_develop(
        &dng_path,
        &jpg_path,
        Some("tungsten-800t"),
        None,
        &EmulsionOverrideArgs::default(),
        PHOTO_QUALITY_BALANCED,
    )
    .expect("develop JPEG");

    let webp_bytes = fs::read(&webp_path).expect("read WebP");
    assert!(webp::is_webp(&webp_bytes), "output must be RIFF/WEBP");
    assert_eq!(
        extract_capture_timestamp_from_photo(&webp_bytes),
        Some(source_ts),
        "WebP must preserve source CaptureTimestamp"
    );

    inspect_recipe(&webp_path).expect("inspect_recipe must accept .webp container");
    run_from_args([
        "filmic",
        "recipe-info",
        webp_path.to_str().expect("utf8 webp path"),
    ])
    .expect("filmic recipe-info photo.webp must succeed");
    run_from_args([
        "filmic",
        "diff",
        webp_path.to_str().expect("utf8 webp path"),
        "chrome-64",
    ])
    .expect("filmic diff photo.webp <preset> must succeed");
    diff_recipes(&webp_path, &jpg_path)
        .expect("filmic diff must accept WebP XMP against JPEG XMP directly");
}

#[test]
fn cli_raw_flags_scopes_json_and_framed_outcome_dimensions() {
    use crate::capture::photo_frame::cli_framing::run_framed_single_develop_with_outcome;

    let parsed = Cli::try_parse_from([
        "filmic",
        "develop",
        "shot.dng",
        "--shadows",
        "-0.2",
        "--highlights",
        "0.4",
        "--clarity",
        "0.25",
        "--sharpening",
        "0.5",
        "--capture-detail",
        "0.35",
        "--denoise-luma",
        "0.12",
        "--denoise-chroma",
        "0.32",
        "--vignette",
        "0.15",
        "--dehaze",
        "-0.1",
        "--diffusion",
        "0.2",
        "--local-tone",
        "0.3",
        "--lens-correction",
        "off",
        "--tonemap",
        "sigmoid",
        "--auto-wb",
    ])
    .expect("RAW CLI flags should parse");
    let Some(Commands::Develop { shared, .. }) = parsed.command else {
        panic!("expected develop command");
    };
    assert_eq!(shared.emulsion.shadows, Some(-0.2));
    assert_eq!(shared.emulsion.highlights, Some(0.4));
    assert_eq!(
        shared.emulsion.lens_correction,
        Some(LensCorrectionArg::Off)
    );
    assert_eq!(shared.emulsion.tonemap, Some(TonemapModeArg::Sigmoid));
    assert!(shared.emulsion.auto_wb);

    // --auto-wb conflicts with explicit --temp/--tint; duplicate --frame is rejected.
    assert!(
        Cli::try_parse_from(["filmic", "develop", "a.dng", "--auto-wb", "--temp", "5500"]).is_err()
    );
    assert!(
        Cli::try_parse_from(["filmic", "develop", "a.dng", "--frame", "gallery-white"]).is_err()
    );

    let dir = tempfile::tempdir().expect("tempdir");
    let (dng_path, _) = write_timestamped_test_dng(
        dir.path(),
        "cli_raw_flags.dng",
        48,
        32,
        crate::capture::exif_xmp::CaptureTimestamp {
            unix_epoch_ms: 1_784_154_645_000,
            utc_offset_minutes: 0,
        },
    );
    let scopes_report = compute_scopes_report(&dng_path).expect("compute scopes report");
    assert_eq!((scopes_report.width, scopes_report.height), (48, 32));
    let scopes_json = serde_json::to_string(&scopes_report).expect("serialize scopes json");
    assert!(scopes_json.contains("awb_gray_world") && scopes_json.contains("dynamic_range_stops"));
    analyze_scopes_with_json(&dng_path, true).expect("analyze_scopes_with_json");

    let framed_png16 = dir.path().join("framed16.png");
    let framed_opts = SharedDevelopOptions {
        preset: Some("chrome-64".to_string()),
        emulsion: EmulsionOverrideArgs {
            bit_depth: Some(OutputBitDepthArg::Bits16),
            ..Default::default()
        },
        framing: FrameCliArgs {
            frame_style: FrameStyleArg::GalleryWhite,
            ..Default::default()
        },
        ..Default::default()
    };
    let outcome = run_framed_single_develop_with_outcome(&dng_path, &framed_png16, &framed_opts)
        .expect("framed 16-bit PNG develop");
    assert!(outcome.width > 48 && outcome.height > 32);
    assert_eq!(outcome.bit_depth, 16);
    assert!(outcome.bytes_written > 0);
}
