//! Subcommand definitions for the Filmic CLI (`develop`, `batch`, `burst`, `video`,
//! `calibrate-chart`, `dng`, `noise-profile`, `preset`, `filter-stack`, `recipe`, `lut`,
//! `scopes`, `diff`).

use std::path::PathBuf;

use clap::Subcommand;

use super::{
    DEFAULT_BATCH_OUTPUT_DIR, DEFAULT_OUTPUT_JPEG,
    develop::{HdrOutputCliArgs, SharedDevelopOptions},
    emulsion::EmulsionOverrideArgs,
    enums::{
        BatchOutputFormatArg, LutFormatArg, LutHeaderProfileArg, LutInputSpaceArg,
        LutOutputSpaceArg, LutTopologyArg,
    },
};
use crate::cli::{
    filter_stack_ops::FilterStackCommands, noise_profile_ops::NoiseProfileArgs,
    recipe_ops::RecipeExportFormatArg, video_ops::VideoCommands,
};

/// Arguments for `filmic calibrate-chart` (exposure-invariant 2D chromaticity RBF camera calibration).
#[derive(clap::Args, Debug, Clone, PartialEq)]
pub struct CalibrateChartArgs {
    /// Input JSON file of observed vs reference linear RGB patches (e.g. `ColorChecker24`)
    #[arg(
        value_name = "PATCHES_JSON",
        help = "Input JSON file of observed vs reference linear RGB patches (e.g. ColorChecker24)"
    )]
    pub input: Option<PathBuf>,

    /// Input JSON file via -i / --input flag
    #[arg(short = 'i', long = "input", value_name = "PATCHES_JSON")]
    pub input_flag: Option<PathBuf>,

    /// Optional output calibration JSON path
    #[arg(short = 'o', long = "output", value_name = "OUTPUT_JSON")]
    pub output: Option<PathBuf>,

    /// Tikhonov ridge regularization lambda (> 0; defaults to 1e-4)
    #[arg(long = "lambda", value_name = "LAMBDA", allow_hyphen_values = true)]
    pub lambda: Option<f64>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Develop a DNG, RAW, EXR, PFM, HDR, JPEG, or PNG image through a film stock recipe
    Develop {
        /// Input image file (DNG, RAW, EXR, PFM, HDR, JPEG, or PNG)
        #[arg(value_name = "INPUT")]
        input: Option<PathBuf>,
        /// Input image file via -i / --input flag
        #[arg(short = 'i', long = "input", value_name = "INPUT")]
        input_flag: Option<PathBuf>,
        /// Output file path (.jpg, .png, .webp, .jxl, .tif, .exr, .pfm, .hdr)
        #[arg(short, long, default_value = DEFAULT_OUTPUT_JPEG)]
        output: PathBuf,
        /// Explicit output container format override (overrides extension inference)
        #[arg(long = "format", value_enum)]
        output_format: Option<BatchOutputFormatArg>,
        /// HDR float output format shorthands (--exr, --pfm, --hdr, --tiff-f32, --jxl-f16)
        #[command(flatten)]
        hdr_output: HdrOutputCliArgs,
        #[command(flatten)]
        shared: SharedDevelopOptions,
    },
    /// Batch process multiple RAW/DNG/EXR/PFM/HDR/JPEG/PNG images through a film recipe
    Batch {
        /// Input image files or directories
        #[arg(value_name = "INPUTS")]
        inputs: Vec<PathBuf>,
        /// Input image files or directories via -i / --input flag
        #[arg(short = 'i', long = "input", value_name = "INPUTS", num_args = 1..)]
        input_flags: Vec<PathBuf>,
        /// Destination output directory
        #[arg(short, long, alias = "output", default_value = DEFAULT_BATCH_OUTPUT_DIR)]
        output_dir: PathBuf,
        #[command(flatten)]
        shared: SharedDevelopOptions,
        /// Worker thread count for parallel batch processing
        #[arg(short = 'j', long)]
        threads: Option<usize>,
        /// Overwrite existing output files in destination directory
        #[arg(long)]
        overwrite: bool,
        /// Batch output container format (defaults to jpg when neither --format nor an HDR shortcut is set)
        #[arg(long = "format", value_enum)]
        format: Option<BatchOutputFormatArg>,
        /// HDR float output format shorthands (--exr, --pfm, --hdr, --tiff-f32, --jxl-f16)
        #[command(flatten)]
        hdr_output: HdrOutputCliArgs,
    },
    /// Align, merge (Wiener/HDR), and develop a multi-frame DNG RAW burst
    Burst {
        /// Two or more input DNG / RAW files from a burst or exposure bracket
        #[arg(value_name = "INPUTS", num_args = 2..)]
        inputs: Vec<PathBuf>,
        /// Output developed photo path (.jpg, .webp, .jxl, .png, .tif)
        #[arg(short, long, default_value = DEFAULT_OUTPUT_JPEG)]
        output: PathBuf,
        /// Optional path to also save the merged archival 16-bit DNG negative
        #[arg(long = "output-dng", value_name = "DNG_OUT")]
        output_dng: Option<PathBuf>,
        #[command(flatten)]
        shared: SharedDevelopOptions,
    },
    /// Develop video clips (via ffmpeg/ffprobe) or raw BGRA/P010 streams through a film recipe
    Video {
        #[command(subcommand)]
        command: VideoCommands,
    },
    /// Fit an exposure-invariant 2D chromaticity spectral RBF calibration from `ColorChecker` patches
    #[command(
        name = "calibrate-chart",
        alias = "calibrate",
        about = "Fit an exposure-invariant 2D chromaticity spectral RBF calibration from ColorChecker patches"
    )]
    CalibrateChart(CalibrateChartArgs),
    /// Generate shell completion scripts (bash, zsh, fish, powershell, elvish)
    #[cfg(not(target_arch = "wasm32"))]
    Completions {
        /// Target shell
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
    /// Inspect and diagnose DNG / TIFF Bayer containers
    Dng {
        #[command(subcommand)]
        command: DngCommands,
    },
    /// Measure per-channel camera sensor noise and cache a persistent .nprof profile
    #[command(name = "noise-profile", alias = "nprof")]
    NoiseProfile(NoiseProfileArgs),
    /// Manage and inspect built-in canonical film stock presets
    #[command(alias = "presets")]
    Preset {
        #[command(subcommand)]
        command: Option<PresetCommands>,
    },
    /// Display detailed characteristics and parameters for a built-in preset
    #[command(name = "preset-info")]
    PresetInfo {
        /// Preset identifier (slug, code like CH-64 or TG-800T, or name like Chrome 64)
        #[arg(value_name = "PRESET")]
        preset: Option<String>,
        /// Preset identifier via -p / --preset flag
        #[arg(short = 'p', long = "preset", value_name = "PRESET")]
        preset_flag: Option<String>,
        /// Preset identifier via -n / --name flag
        #[arg(short = 'n', long = "name", value_name = "NAME")]
        name_flag: Option<String>,
    },
    /// Create, inspect, and bulk-apply reusable Layer-3 .filmic Filter Stacks without decoding RAW
    #[command(name = "filter-stack", alias = "filters")]
    FilterStack {
        #[command(subcommand)]
        command: FilterStackCommands,
    },
    /// Inspect, validate, format, and extract .filmic recipe documents
    #[command(alias = "recipes")]
    Recipe {
        #[command(subcommand)]
        command: RecipeCommands,
    },
    /// Inspect parameters of a .filmic file, embedded JPEG/DNG photo XMP, or built-in preset
    #[command(name = "recipe-info")]
    RecipeInfo {
        /// Path to a .filmic file, JPEG/DNG photo, or built-in preset slug/code
        #[arg(value_name = "TARGET")]
        path: Option<PathBuf>,
        /// Target recipe file or preset via -r / --recipe flag
        #[arg(short = 'r', long = "recipe", value_name = "RECIPE")]
        recipe_flag: Option<PathBuf>,
        /// Target file via -i / --input flag
        #[arg(short = 'i', long = "input", value_name = "INPUT")]
        input_flag: Option<PathBuf>,
        /// Target file via -p / --path flag
        #[arg(short = 'p', long = "path", value_name = "PATH")]
        path_flag: Option<PathBuf>,
    },
    /// Extract an embedded .filmic recipe from a JPEG or DNG photo's XMP metadata
    #[command(name = "recipe-extract")]
    RecipeExtract {
        /// Input photo path (JPEG or DNG)
        #[arg(value_name = "INPUT")]
        input: Option<PathBuf>,
        /// Input photo path via -i / --input flag
        #[arg(short = 'i', long = "input", value_name = "INPUT")]
        input_flag: Option<PathBuf>,
        /// Input photo path via -p / --path flag
        #[arg(short = 'p', long = "path", value_name = "PATH")]
        path_flag: Option<PathBuf>,
        /// Optional output .filmic recipe file path (prints JSON to stdout if omitted)
        #[arg(short = 'o', long = "output", value_name = "OUTPUT")]
        output: Option<PathBuf>,
    },
    /// Inspect, validate, and export Adobe/Iridas .cube 3D Lookup Tables
    #[command(alias = "luts")]
    Lut {
        #[command(subcommand)]
        command: LutCommands,
    },
    /// Compute real-time frame scopes (histogram, IRE waveform, focus, AWB) from an image
    #[command(alias = "scope")]
    Scopes {
        /// Input image file (DNG, RAW, JPEG, or PNG)
        #[arg(value_name = "INPUT")]
        input: Option<PathBuf>,
        /// Input image file via -i / --input flag
        #[arg(short = 'i', long = "input", value_name = "INPUT")]
        input_flag: Option<PathBuf>,
        /// Input image file via -p / --path flag
        #[arg(short = 'p', long = "path", value_name = "INPUT")]
        path_flag: Option<PathBuf>,
    },
    /// Compare two .filmic recipe documents or built-in film stock presets and report deltas
    #[command(alias = "compare")]
    Diff {
        /// Base recipe file path or preset identifier
        #[arg(value_name = "RECIPE_A")]
        recipe_a: Option<PathBuf>,
        /// Target recipe file path or preset identifier
        #[arg(value_name = "RECIPE_B")]
        recipe_b: Option<PathBuf>,
        /// Base recipe file path or preset via -a / --base / --preset-a flag
        #[arg(
            short = 'a',
            long = "base",
            alias = "preset-a",
            value_name = "BASE_RECIPE"
        )]
        base_flag: Option<PathBuf>,
        /// Target recipe file path or preset via -b / --target / --preset-b flag
        #[arg(
            short = 'b',
            long = "target",
            alias = "preset-b",
            value_name = "TARGET_RECIPE"
        )]
        target_flag: Option<PathBuf>,
        /// Recipe file paths via repeated -r / --recipe flags
        #[arg(short = 'r', long = "recipe", value_name = "RECIPE")]
        recipe_flags: Vec<PathBuf>,
    },
}

#[derive(Subcommand, Debug)]
pub enum DngCommands {
    /// Inspect DNG/TIFF metadata, CFA layout, black/white levels, and IFD tags
    #[command(alias = "info", alias = "show")]
    Inspect {
        /// Path to the DNG / RAW file
        #[arg(value_name = "DNG_PATH")]
        path: Option<PathBuf>,
        /// Path to the DNG / RAW file via -i / --input flag
        #[arg(short = 'i', long = "input", value_name = "DNG_PATH")]
        input_flag: Option<PathBuf>,
        /// Path to the DNG / RAW file via -p / --path flag
        #[arg(short = 'p', long = "path", value_name = "DNG_PATH")]
        path_flag: Option<PathBuf>,
    },
}

#[derive(Subcommand, Debug)]
pub enum PresetCommands {
    /// List all 12 canonical built-in film stock presets
    #[command(alias = "ls")]
    List,
    /// Display detailed characteristics and parameters for a preset
    #[command(alias = "inspect", alias = "show")]
    Info {
        /// Preset identifier (slug, code like CH-64 or TG-800T, or name like Chrome 64)
        #[arg(value_name = "PRESET")]
        preset: Option<String>,
        /// Preset identifier via -p / --preset flag
        #[arg(short = 'p', long = "preset", value_name = "PRESET")]
        preset_flag: Option<String>,
        /// Preset identifier via -n / --name flag
        #[arg(short = 'n', long = "name", value_name = "NAME")]
        name_flag: Option<String>,
    },
    /// Export a canonical built-in preset to a .filmic recipe file
    Export {
        /// Preset identifier (slug, code like CH-64, or name)
        #[arg(value_name = "PRESET")]
        preset: Option<String>,
        /// Preset identifier via -p / --preset flag
        #[arg(short = 'p', long = "preset", value_name = "PRESET")]
        preset_flag: Option<String>,
        /// Preset identifier via -n / --name flag
        #[arg(short = 'n', long = "name", value_name = "NAME")]
        name_flag: Option<String>,
        /// Output file path (defaults to `<slug>.filmic`)
        #[arg(short, long, help = "Output file path (defaults to <slug>.filmic)")]
        output: Option<PathBuf>,
    },
}

#[derive(Subcommand, Debug)]
pub enum RecipeCommands {
    /// Inspect parameters of a .filmic file, embedded JPEG/DNG photo XMP, or built-in preset
    #[command(alias = "info", alias = "show")]
    Inspect {
        /// Path to a .filmic file, JPEG/DNG photo, or built-in preset slug/code
        #[arg(value_name = "RECIPE")]
        path: Option<PathBuf>,
        /// Path to the .filmic recipe file via -r / --recipe flag
        #[arg(short = 'r', long = "recipe", value_name = "RECIPE")]
        recipe_flag: Option<PathBuf>,
        /// Path to the .filmic recipe file or photo via -i / --input flag
        #[arg(short = 'i', long = "input", value_name = "RECIPE")]
        input_flag: Option<PathBuf>,
        /// Path to the .filmic recipe file or photo via -p / --path flag
        #[arg(short = 'p', long = "path", value_name = "PATH")]
        path_flag: Option<PathBuf>,
    },
    /// Validate syntax and physical parameter bounds of a .filmic recipe document
    Validate {
        /// Path to the .filmic recipe file
        #[arg(value_name = "RECIPE")]
        path: Option<PathBuf>,
        /// Path to the .filmic recipe file via -r / --recipe flag
        #[arg(short = 'r', long = "recipe", value_name = "RECIPE")]
        recipe_flag: Option<PathBuf>,
        /// Path to the .filmic recipe file via -i / --input flag
        #[arg(short = 'i', long = "input", value_name = "RECIPE")]
        input_flag: Option<PathBuf>,
        /// Path to the .filmic recipe file via -p / --path flag
        #[arg(short = 'p', long = "path", value_name = "PATH")]
        path_flag: Option<PathBuf>,
    },
    /// Re-format and canonicalize a recipe file to pretty filmic-recipe-v1 format
    Format {
        /// Path to the .filmic recipe file
        #[arg(value_name = "RECIPE")]
        path: Option<PathBuf>,
        /// Path to the .filmic recipe file via -r / --recipe flag
        #[arg(short = 'r', long = "recipe", value_name = "RECIPE")]
        recipe_flag: Option<PathBuf>,
        /// Path to the .filmic recipe file via -i / --input flag
        #[arg(short = 'i', long = "input", value_name = "RECIPE")]
        input_flag: Option<PathBuf>,
        /// Path to the .filmic recipe file via -p / --path flag
        #[arg(short = 'p', long = "path", value_name = "PATH")]
        path_flag: Option<PathBuf>,
        /// Optional output file path (defaults to in-place formatting)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Compare two .filmic recipe documents and report parameter deltas
    #[command(alias = "compare")]
    Diff {
        /// Base recipe file path or preset identifier
        #[arg(value_name = "RECIPE_A")]
        recipe_a: Option<PathBuf>,
        /// Target recipe file path or preset identifier
        #[arg(value_name = "RECIPE_B")]
        recipe_b: Option<PathBuf>,
        /// Base recipe file path or preset via -a / --base / --preset-a flag
        #[arg(
            short = 'a',
            long = "base",
            alias = "preset-a",
            value_name = "BASE_RECIPE"
        )]
        base_flag: Option<PathBuf>,
        /// Target recipe file path or preset via -b / --target / --preset-b flag
        #[arg(
            short = 'b',
            long = "target",
            alias = "preset-b",
            value_name = "TARGET_RECIPE"
        )]
        target_flag: Option<PathBuf>,
        /// Recipe file paths via repeated -r / --recipe flags
        #[arg(short = 'r', long = "recipe", value_name = "RECIPE")]
        recipe_flags: Vec<PathBuf>,
    },
    /// Extract an embedded .filmic recipe from a JPEG or DNG photo's XMP metadata
    Extract {
        #[arg(value_name = "INPUT")]
        input: Option<PathBuf>,
        #[arg(short = 'i', long = "input", value_name = "INPUT")]
        input_flag: Option<PathBuf>,
        #[arg(short = 'p', long = "path", value_name = "PATH")]
        path_flag: Option<PathBuf>,
        #[arg(short = 'o', long = "output", value_name = "OUTPUT")]
        output: Option<PathBuf>,
        /// Strip per-image EV/WB/crop/masks/heals/negative-scan to emit a clean Film Sim preset
        #[arg(long = "film-sim-only")]
        film_sim_only: bool,
        /// Include POINT COLOR slices when --film-sim-only is enabled
        #[arg(long = "include-point-color")]
        include_point_color: bool,
    },
    /// Export a .filmic recipe/preset as recipe-v1, edit-doc-v2, or filter-stack-v1
    Export {
        #[arg(value_name = "SOURCE")]
        source: PathBuf,
        #[arg(short = 'o', long = "output", value_name = "OUTPUT")]
        output: Option<PathBuf>,
        #[arg(long = "format", value_enum, default_value_t = RecipeExportFormatArg::RecipeV1)]
        format: RecipeExportFormatArg,
        #[arg(long = "include-point-color")]
        include_point_color: bool,
    },
    /// Validate and optionally install a .filmic document or embedded XMP photo into the recipe library
    Import {
        #[arg(value_name = "INPUT")]
        input: PathBuf,
        /// Copy validated recipe into the local library directory
        #[arg(long = "install")]
        install: bool,
        /// Override local recipe library directory when --install is passed
        #[arg(long = "library-dir", value_name = "DIR")]
        library_dir: Option<PathBuf>,
        /// Strip per-image Layer-1 edits into a reusable Film Sim preset
        #[arg(long = "film-sim-only")]
        film_sim_only: bool,
        /// Include POINT COLOR slices when --film-sim-only is enabled
        #[arg(long = "include-point-color")]
        include_point_color: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum LutCommands {
    /// Inspect a 3D .cube LUT file (title, dimensions, lattice points, domain)
    #[command(alias = "inspect", alias = "show")]
    Info {
        /// Path to the .cube LUT file
        #[arg(value_name = "LUT")]
        path: Option<PathBuf>,
        /// Path to the .cube LUT file via -l / --lut flag
        #[arg(short = 'l', long = "lut", value_name = "LUT")]
        lut_flag: Option<PathBuf>,
        /// Path to the .cube LUT file via -i / --input flag
        #[arg(short = 'i', long = "input", value_name = "LUT")]
        input_flag: Option<PathBuf>,
        /// Path to the .cube LUT file via -p / --path flag
        #[arg(short = 'p', long = "path", value_name = "PATH")]
        path_flag: Option<PathBuf>,
    },
    /// Validate syntax, lattice integrity, and numeric QA metrics of a 3D .cube LUT file
    Validate {
        /// Path to the .cube LUT file
        #[arg(value_name = "LUT")]
        path: Option<PathBuf>,
        /// Path to the .cube LUT file via -l / --lut flag
        #[arg(short = 'l', long = "lut", value_name = "LUT")]
        lut_flag: Option<PathBuf>,
        /// Path to the .cube LUT file via -i / --input flag
        #[arg(short = 'i', long = "input", value_name = "LUT")]
        input_flag: Option<PathBuf>,
        /// Path to the .cube LUT file via -p / --path flag
        #[arg(short = 'p', long = "path", value_name = "PATH")]
        path_flag: Option<PathBuf>,
        /// Fail validation if any numeric structural QA threshold is breached
        #[arg(long = "strict")]
        strict: bool,
    },
    /// Export an unquantized 32-bit float 3D `.cube` look LUT for a film stock preset or recipe
    #[command(
        about = "Export an unquantized 32-bit float 3D .cube look LUT for a film stock preset or recipe"
    )]
    Export {
        /// Preset identifier (slug, code like CH-64, or name) or recipe file path
        #[arg(value_name = "PRESET_OR_RECIPE")]
        target: Option<String>,
        /// Preset identifier via -p / --preset flag
        #[arg(
            short = 'p',
            long = "preset",
            value_name = "PRESET",
            conflicts_with = "recipe_flag",
            conflicts_with = "name_flag"
        )]
        preset_flag: Option<String>,
        /// Preset identifier via -n / --name flag
        #[arg(
            short = 'n',
            long = "name",
            value_name = "NAME",
            conflicts_with = "recipe_flag",
            conflicts_with = "preset_flag"
        )]
        name_flag: Option<String>,
        /// Path to a .filmic recipe file via -r / --recipe flag
        #[arg(short = 'r', long = "recipe", value_name = "RECIPE")]
        recipe_flag: Option<PathBuf>,
        /// Output .cube file path via -o / --output flag
        #[arg(short = 'o', long = "output", value_name = "OUTPUT")]
        output: Option<PathBuf>,
        /// Optional title for the .cube LUT header
        #[arg(short = 't', long = "title")]
        title: Option<String>,
        /// Export in `ACEScct` AP1 log working space (shorthand for `--input-space aces-cct`)
        #[arg(
            long = "aces-cct",
            help = "Export in ACEScct AP1 log working space (shorthand for --input-space aces-cct)"
        )]
        aces_cct: bool,
        /// Input color encoding evaluated over `[0.0, 1.0]^3` (defaults to `aces-cct`)
        #[arg(long = "input-space", value_enum)]
        input_space: Option<LutInputSpaceArg>,
        /// Target display output gamut (defaults to `srgb`)
        #[arg(long = "output-space", value_enum, default_value_t = LutOutputSpaceArg::Srgb)]
        output_space: LutOutputSpaceArg,
        /// Delivery LUT format (`cube`, `3dl`, `hald` 16-bit PNG, or `ocio2` bundle directory)
        #[arg(long = "format", value_enum, default_value_t = LutFormatArg::Cube)]
        format: LutFormatArg,
        /// LUT pipeline topology (`single` 1-LUT or `split-neg-print` 2-LUT with -0.20 D fog headroom)
        #[arg(long = "topology", value_enum, default_value_t = LutTopologyArg::Single)]
        topology: LutTopologyArg,
        /// Hald-CLUT level `L` (`2..=12`, e.g. `8` = `64^3` in `512x512` 16-bit PNG; used with `--format hald`)
        #[arg(long = "hald-level", value_name = "LEVEL", default_value_t = 8, value_parser = clap::value_parser!(u8).range(2..=12))]
        hald_level: u8,
        /// Cubic 3D LUT edge dimension (`2..=128`, e.g. `17`, `33`, `65`)
        #[arg(long = "size", value_name = "DIM", default_value_t = 33, value_parser = clap::value_parser!(u16).range(2..=128))]
        size: u16,
        /// Optional vendor-specific header comment profile
        #[arg(long = "header-profile", value_enum, default_value_t = LutHeaderProfileArg::Standard)]
        header_profile: LutHeaderProfileArg,
        /// Optional stops above 18% mid-gray for SDR/linear white (`0.0..=8.0`) to engage film shoulder
        #[arg(long = "sdr-headroom-stops", value_name = "STOPS")]
        sdr_headroom_stops: Option<f32>,
        /// Run structural + off-grid CIE ΔE00 round-trip QA after export and print summary
        #[arg(long = "qa")]
        run_qa: bool,
        /// Emulsion and darkroom parameter overrides
        #[command(flatten)]
        emulsion: Box<EmulsionOverrideArgs>,
    },
}
