//! Command-line argument definitions and data structures for the Filmic CLI.
//!
//! Modularized into `enums`, `emulsion`, `develop`, and `subcommands` so every file stays well
//! under the 1,200-line ceiling while preserving all public `crate::cli::args::*` exports.

pub mod develop;
pub mod emulsion;
pub mod enums;
pub mod subcommands;

pub use develop::{
    Cli, FrameCliArgs, HdrContainerShortcutArgs, HdrFloatShortcutArgs, HdrOutputCliArgs,
    SharedDevelopOptions, infer_hdr_format_from_extension,
};
pub use emulsion::{
    CurvesAndColorCliArgs, EmulsionOverrideArgs, NegativeScanCliArgs, OpticsAndDetailCliArgs,
    RawDevelopCliArgs, SpectralChemistryCliArgs,
};
pub use enums::{
    BatchOutputFormatArg, ChannelIsoArg, DehazeModeArg, DemosaicMethodArg, DirCouplerModeArg,
    FilmGaugeArg, FrameAspectArg, FrameStyleArg, GamutWarningArg, GlassFilterArg, HalationModeArg,
    HlreconModeArg, LensCorrectionArg, LutFormatArg, LutHeaderProfileArg, LutInputSpaceArg,
    LutOutputSpaceArg, LutTopologyArg, MistProfileArg, MonoContrastFilterArg, NegativeProfileArg,
    OutputBitDepthArg, PrintPaperArg, SpectralEmulsionModeArg, TonemapModeArg,
};
pub use subcommands::{
    CalibrateChartArgs, Commands, DngCommands, LutCommands, PresetCommands, RecipeCommands,
};

pub use crate::{
    cli::{
        filter_stack_ops::FilterStackCommands,
        noise_profile_ops::NoiseProfileArgs,
        recipe_ops::RecipeExportFormatArg,
        video_ops::{
            DEFAULT_OUTPUT_VIDEO, DEFAULT_VIDEO_CRF, MAX_VIDEO_CRF, VideoCodecArg, VideoCommands,
            VideoDevelopArgs, VideoLogProfileArg,
        },
    },
    constants::{
        AWB_SHIFT_KELVIN_MAX, AWB_SHIFT_KELVIN_MIN, AWB_SHIFT_TINT_MAX, AWB_SHIFT_TINT_MIN,
        DEFAULT_BATCH_OUTPUT_DIR, DEFAULT_EXPOSURE_EV_MAX, DEFAULT_EXPOSURE_EV_MIN,
        DEFAULT_JPEG_QUALITY as DEFAULT_QUALITY, MAX_HALATION_BOUNCES,
        MAX_JPEG_QUALITY as MAX_QUALITY, MAX_TEMP_K as MAX_CLI_TEMP_KELVIN,
        MAX_TINT as MAX_CLI_TINT, MIN_HALATION_BOUNCES, MIN_JPEG_QUALITY as MIN_QUALITY,
        MIN_TEMP_K as MIN_CLI_TEMP_KELVIN, MIN_TINT as MIN_CLI_TINT, NEG_SCAN_MAX_D_MAX,
        NEG_SCAN_MAX_DENSITY_OFFSET, NEG_SCAN_MAX_PAPER_GAMMA, NEG_SCAN_MAX_PAPER_SHOULDER,
        NEG_SCAN_MAX_PRINT_EXPOSURE, NEG_SCAN_MIN_D_MAX, NEG_SCAN_MIN_PAPER_GAMMA,
        NEG_SCAN_MIN_PRINT_EXPOSURE,
    },
};

pub const DEFAULT_OUTPUT_JPEG: &str = "output.jpg";
pub const MIN_INTENSITY: f32 = 0.0;
pub const MAX_INTENSITY: f32 = 1.0;
pub const MIN_SOLARIZATION_THRESHOLD: f32 = 0.1;
pub const MAX_SOLARIZATION_THRESHOLD: f32 = 0.9;
pub const MIN_ZONE_GAMMA: f32 = 0.2;
pub const MAX_ZONE_GAMMA: f32 = 3.0;
pub const MIN_TONER_BALANCE: f32 = -1.0;
pub const MAX_TONER_BALANCE: f32 = 1.0;
pub const MIN_ZONE_TOE: f32 = -1.0;
pub const MAX_ZONE_TOE: f32 = 1.0;
pub const MAX_ZONE_SHOULDER: f32 = 1.0;
pub const MIN_ZONE_SHOULDER: f32 = -1.0;
pub const MIN_CLI_EXPOSURE_EV: f32 = -6.0;
pub const MAX_CLI_EXPOSURE_EV: f32 = 6.0;
pub const MIN_CLI_CONTRAST: f32 = 0.2;
pub const MAX_CLI_CONTRAST: f32 = 2.0;
pub const MIN_CLI_SATURATION: f32 = 0.0;
pub const MAX_CLI_SATURATION: f32 = 2.0;
pub const MIN_CLI_HDR_HEADROOM: f32 = 0.0;
pub const MAX_CLI_HDR_HEADROOM: f32 = 2.0;
pub const MIN_CLI_SHADOW_LIFT: f32 = -1.0;
pub const MAX_CLI_SHADOW_LIFT: f32 = 1.0;
pub const MIN_CLI_CLARITY: f32 = -1.0;
pub const MAX_CLI_CLARITY: f32 = 1.0;
pub const MIN_CLI_SHARPENING: f32 = 0.0;
pub const MAX_CLI_SHARPENING: f32 = 2.0;
pub const MIN_CLI_DEHAZE: f32 = -1.0;
pub const MAX_CLI_DEHAZE: f32 = 1.0;
pub const MIN_CLI_HORIZON_DEG: f32 = -15.0;
pub const MAX_CLI_HORIZON_DEG: f32 = 15.0;
pub const MIN_CLI_KEYSTONE_TILT: f32 = -0.5;
pub const MAX_CLI_KEYSTONE_TILT: f32 = 0.5;

/// Minimum grain roughness scale (`0.0`).
pub const MIN_CLI_GRAIN_ROUGHNESS: f32 = 0.0;
/// Maximum grain roughness scale (`2.0`).
pub const MAX_CLI_GRAIN_ROUGHNESS: f32 = 2.0;
/// Minimum dichroic CMY filter density (`0.0`).
pub const MIN_CLI_ENLARGER_CMY: f32 = 0.0;
/// Maximum dichroic CMY filter density (`2.0`).
pub const MAX_CLI_ENLARGER_CMY: f32 = 2.0;
/// Minimum optical paper preflash exposure in EV (`-16.0`, disabled sentinel).
pub const MIN_CLI_ENLARGER_PREFLASH_EV: f32 = crate::color_science::PREFLASH_DISABLED_EV;
/// Maximum optical paper preflash exposure in EV (`0.0`).
pub const MAX_CLI_ENLARGER_PREFLASH_EV: f32 = 0.0;
/// Minimum enlarger print exposure offset in EV (`-4.0`).
pub const MIN_CLI_ENLARGER_EXPOSURE_EV: f32 = -4.0;
/// Maximum enlarger print exposure offset in EV (`+4.0`).
pub const MAX_CLI_ENLARGER_EXPOSURE_EV: f32 = 4.0;
/// Minimum linear transmittance for `NegativeScanConfig::dmin_rgb` (`1e-4`).
pub const MIN_CLI_NEG_DMIN_CHANNEL: f32 = 1.0e-4;
/// Maximum linear transmittance for `NegativeScanConfig::dmin_rgb` (`1.0`).
pub const MAX_CLI_NEG_DMIN_CHANNEL: f32 = 1.0;
/// Minimum 8-band OKLCH hue shift in degrees (`-30.0`).
pub const MIN_CLI_HSL_HUE_DEG: f32 = -30.0;
/// Maximum 8-band OKLCH hue shift in degrees (`+30.0`).
pub const MAX_CLI_HSL_HUE_DEG: f32 = 30.0;
/// Minimum split-toning hue angle in degrees (`0.0`).
pub const MIN_CLI_SPLIT_HUE_DEG: f32 = 0.0;
/// Maximum split-toning hue angle in degrees (`360.0`).
pub const MAX_CLI_SPLIT_HUE_DEG: f32 = 360.0;
/// Minimum split-toning balance (`-1.0`).
pub const MIN_CLI_SPLIT_BALANCE: f32 = -1.0;
/// Maximum split-toning balance (`+1.0`).
pub const MAX_CLI_SPLIT_BALANCE: f32 = 1.0;
/// Minimum `HlreconConfig::white_level_scale` (`0.50`).
pub const MIN_CLI_HILITE_WHITE_SCALE: f32 = 0.50;
/// Maximum `HlreconConfig::white_level_scale` (`1.05`).
pub const MAX_CLI_HILITE_WHITE_SCALE: f32 = 1.05;
/// Minimum `HlreconConfig::desat_strength` (`0.0`).
pub const MIN_CLI_HILITE_DESAT: f32 = 0.0;
/// Maximum `HlreconConfig::desat_strength` (`2.0`).
pub const MAX_CLI_HILITE_DESAT: f32 = 2.0;
/// Minimum `HlreconConfig::softness` (`0.25`).
pub const MIN_CLI_HILITE_SOFTNESS: f32 = 0.25;
/// Maximum `HlreconConfig::softness` (`4.0`).
pub const MAX_CLI_HILITE_SOFTNESS: f32 = 4.0;

/// Error message returned when both `--preset` and `--recipe` are specified simultaneously.
pub const ERR_PRESET_RECIPE_MUTUALLY_EXCLUSIVE: &str =
    "Cannot specify both --preset and --recipe. Choose one.";

/// Error message returned when multiple conflicting preset identifiers are provided.
pub const ERR_MULTIPLE_PRESET_TARGETS: &str =
    "Multiple preset targets provided. Specify either a positional argument or a flag.";

/// Error message returned when multiple conflicting recipe file paths are provided.
pub const ERR_MULTIPLE_RECIPE_TARGETS: &str =
    "Multiple recipe paths provided. Specify either a positional argument or a flag.";

/// Error message returned when multiple conflicting input image files are provided.
pub const ERR_MULTIPLE_INPUT_TARGETS: &str =
    "Multiple input targets provided. Specify either a positional argument or a flag.";

/// Error message returned when multiple conflicting 3D LUT files are provided.
pub const ERR_MULTIPLE_LUT_TARGETS: &str =
    "Multiple LUT file paths provided. Specify either a positional argument or a flag.";

/// Error message returned when multiple conflicting output paths are provided.
pub const ERR_MULTIPLE_OUTPUT_TARGETS: &str =
    "Cannot specify both a positional .cube output path and an explicit -o/--output flag.";

/// Error message returned when recipe validation encounters out-of-bounds parameters.
pub const ERR_RECIPE_VALIDATION_WARNINGS: &str = "Recipe validation encountered warnings";
