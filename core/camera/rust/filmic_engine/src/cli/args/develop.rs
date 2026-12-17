//! Top-level [`Cli`], [`FrameCliArgs`], [`HdrOutputCliArgs`], and [`SharedDevelopOptions`].

use std::path::{Path, PathBuf};

use clap::Parser;

use super::{
    DEFAULT_OUTPUT_JPEG, DEFAULT_QUALITY,
    emulsion::EmulsionOverrideArgs,
    enums::{BatchOutputFormatArg, FrameAspectArg, FrameStyleArg},
    subcommands::Commands,
};
use crate::capture::photo_frame::PhotoFrameStyle;

/// Shorthand flags for scene-linear floating-point HDR image formats (`--exr`, `--pfm`, `--hdr`).
#[derive(clap::Args, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HdrFloatShortcutArgs {
    /// Emit scene-linear `OpenEXR` (.exr) half-float PIZ output
    #[arg(
        long = "exr",
        help = "Emit scene-linear OpenEXR (.exr) half-float PIZ output"
    )]
    pub exr: bool,

    /// Emit little-endian 32-bit float Portable `FloatMap` (.pfm) output
    #[arg(
        long = "pfm",
        help = "Emit little-endian 32-bit float Portable FloatMap (.pfm) output"
    )]
    pub pfm: bool,

    /// Emit Radiance 32-bit RLE RGBE HDR (.hdr) output
    #[arg(long = "hdr")]
    pub hdr: bool,
}

/// Shorthand flags for float-capable container outputs (`--tiff-f32`, `--jxl-f16`).
#[derive(clap::Args, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HdrContainerShortcutArgs {
    /// Emit unbounded Linear Rec.2020 IEEE-754 32-bit float TIFF (.tif) output
    #[arg(long = "tiff-f32", alias = "tif-f32")]
    pub tiff_f32: bool,

    /// Emit IEEE-754 f16 half-float BT.2020 PQ ST-2084 HDR JPEG XL (.jxl) output
    #[arg(long = "jxl-f16", alias = "jxl-pq")]
    pub jxl_f16: bool,
}

/// Combined floating-point HDR shorthand flags for `filmic develop` and `filmic batch`.
#[derive(clap::Args, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HdrOutputCliArgs {
    /// Scene-linear float format shortcuts (--exr, --pfm, --hdr)
    #[command(flatten)]
    pub float_shortcuts: HdrFloatShortcutArgs,

    /// Float container shortcuts (--tiff-f32, --jxl-f16)
    #[command(flatten)]
    pub container_shortcuts: HdrContainerShortcutArgs,
}

impl HdrOutputCliArgs {
    /// Resolves at most one active HDR output shortcut, returning an error if conflicting flags
    /// were passed simultaneously.
    ///
    /// # Errors
    ///
    /// Returns a descriptive error string when more than one HDR output shortcut is enabled.
    pub fn resolve_shortcut(self) -> Result<Option<BatchOutputFormatArg>, String> {
        let mut active: Vec<(&'static str, BatchOutputFormatArg)> = Vec::new();
        if self.float_shortcuts.exr {
            active.push(("--exr", BatchOutputFormatArg::Exr));
        }
        if self.float_shortcuts.pfm {
            active.push(("--pfm", BatchOutputFormatArg::Pfm));
        }
        if self.float_shortcuts.hdr {
            active.push(("--hdr", BatchOutputFormatArg::Hdr));
        }
        if self.container_shortcuts.tiff_f32 {
            active.push(("--tiff-f32", BatchOutputFormatArg::TiffF32));
        }
        if self.container_shortcuts.jxl_f16 {
            active.push(("--jxl-f16", BatchOutputFormatArg::JxlF16));
        }
        match active.as_slice() {
            [] => Ok(None),
            [(_, fmt)] => Ok(Some(*fmt)),
            multiple => {
                let flags: Vec<&str> = multiple.iter().map(|(flag, _)| *flag).collect();
                Err(format!(
                    "Conflicting HDR output flags specified together: {}. Choose only one.",
                    flags.join(", ")
                ))
            }
        }
    }

    /// Resolves the effective explicit format override combining `--format` and HDR shortcuts.
    ///
    /// # Errors
    ///
    /// Returns an error if conflicting shortcuts or a mismatched `--format` + shortcut pair are set.
    pub fn resolve_develop_format(
        self,
        explicit_format: Option<BatchOutputFormatArg>,
        output_path: &Path,
    ) -> Result<Option<BatchOutputFormatArg>, String> {
        let shortcut = self.resolve_shortcut()?;
        if let (Some(fmt), Some(sc)) = (explicit_format, shortcut) {
            if fmt != sc {
                return Err(format!(
                    "Conflicting output formats: --format {fmt:?} conflicts with shorthand {sc:?}"
                ));
            }
            return Ok(Some(fmt));
        }
        if let Some(fmt) = explicit_format.or(shortcut) {
            return Ok(Some(fmt));
        }
        Ok(infer_hdr_format_from_extension(output_path))
    }

    /// Resolves the effective batch output format combining optional `--format` and HDR shortcuts.
    ///
    /// # Errors
    ///
    /// Returns an error if conflicting HDR shortcuts are combined or if an explicit `--format`
    /// conflicts with a shortcut flag (including `--format jpg --exr`).
    pub fn resolve_batch_format(
        self,
        explicit_format: Option<BatchOutputFormatArg>,
    ) -> Result<BatchOutputFormatArg, String> {
        let shortcut = self.resolve_shortcut()?;
        if let (Some(fmt), Some(sc)) = (explicit_format, shortcut) {
            if fmt != sc {
                return Err(format!(
                    "Conflicting batch output formats: --format {fmt:?} conflicts with shorthand {sc:?}"
                ));
            }
            return Ok(fmt);
        }
        Ok(explicit_format
            .or(shortcut)
            .unwrap_or(BatchOutputFormatArg::Jpg))
    }

    /// Returns `true` if any HDR shorthand flag is active.
    #[must_use]
    pub const fn any_active(self) -> bool {
        self.float_shortcuts.exr
            || self.float_shortcuts.pfm
            || self.float_shortcuts.hdr
            || self.container_shortcuts.tiff_f32
            || self.container_shortcuts.jxl_f16
    }
}

/// Infers an HDR floating-point format strictly from unambiguous float container extensions
/// (`.exr`, `.pfm`, `.hdr`).
#[must_use]
pub fn infer_hdr_format_from_extension(output_path: &Path) -> Option<BatchOutputFormatArg> {
    let ext = output_path.extension()?.to_str()?;
    if ext.eq_ignore_ascii_case("exr") {
        Some(BatchOutputFormatArg::Exr)
    } else if ext.eq_ignore_ascii_case("pfm") {
        Some(BatchOutputFormatArg::Pfm)
    } else if ext.eq_ignore_ascii_case("hdr") || ext.eq_ignore_ascii_case("rgbe") {
        Some(BatchOutputFormatArg::Hdr)
    } else {
        None
    }
}

/// CLI arguments controlling photographic borders, inner aspect ratio, and metadata imprints.
#[derive(clap::Args, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameCliArgs {
    /// Photographic border style (none, gallery-white, obsidian-matte, instant-caption, film-rebate-35mm)
    #[arg(long = "frame-style", value_enum, default_value_t = FrameStyleArg::None)]
    pub frame_style: FrameStyleArg,

    /// Inner photo aspect crop before border framing (original, 1:1, 4:5, 3:2, 16:9)
    #[arg(long = "frame-aspect", value_enum, default_value_t = FrameAspectArg::Original)]
    pub frame_aspect: FrameAspectArg,

    /// Hide the film simulation title imprint on the border
    #[arg(long = "hide-frame-sim")]
    pub hide_frame_sim: bool,

    /// Hide the EXIF optical and exposure telemetry line on the border
    #[arg(long = "hide-frame-exif")]
    pub hide_frame_exif: bool,
}

impl FrameCliArgs {
    /// Resolves the active [`PhotoFrameStyle`] from `--frame-style`.
    #[must_use]
    pub const fn resolve_effective_style(self) -> PhotoFrameStyle {
        self.frame_style.to_photo_frame_style()
    }

    /// Returns `true` when either a non-`None` border style or a non-`Original` aspect crop is active.
    #[must_use]
    pub fn requires_rgb_framing_pipeline(self) -> bool {
        self.resolve_effective_style() != PhotoFrameStyle::None
            || self.frame_aspect != FrameAspectArg::Original
    }
}

/// Shared recipe, LUT, emulsion, framing, and JPEG quality flags across develop, batch, and shorthand mode.
#[derive(clap::Args, Debug, Clone, PartialEq)]
pub struct SharedDevelopOptions {
    /// Use a built-in film stock preset (slug, code like CH-64 or TG-800T, or name)
    #[arg(short, long, conflicts_with = "recipe")]
    pub preset: Option<String>,

    /// Path to a .filmic recipe file
    #[arg(short, long)]
    pub recipe: Option<PathBuf>,

    /// Optional path to a custom .cube 3D LUT file
    #[arg(long = "lut", value_name = "PATH")]
    pub lut: Option<PathBuf>,

    /// Emulsion, darkroom, and explanation parameter overrides
    #[command(flatten)]
    pub emulsion: EmulsionOverrideArgs,

    /// Photo border style, aspect crop, and imprint visibility flags
    #[command(flatten)]
    pub framing: FrameCliArgs,

    /// JPEG output quality (1-100)
    #[arg(short, long, default_value_t = DEFAULT_QUALITY)]
    pub quality: u8,
}

impl Default for SharedDevelopOptions {
    fn default() -> Self {
        Self {
            preset: None,
            recipe: None,
            lut: None,
            emulsion: EmulsionOverrideArgs::default(),
            framing: FrameCliArgs::default(),
            quality: DEFAULT_QUALITY,
        }
    }
}

impl SharedDevelopOptions {
    /// Returns `true` if any option differs from its default unconfigured value.
    #[must_use]
    pub fn is_non_default(&self) -> bool {
        self.preset.is_some()
            || self.recipe.is_some()
            || self.lut.is_some()
            || self.emulsion != EmulsionOverrideArgs::default()
            || self.framing != FrameCliArgs::default()
            || self.quality != DEFAULT_QUALITY
    }
}

/// Single Source of Truth CLI argument definition for the Filmic binary and library CLI runner.
#[derive(Parser, Debug)]
#[command(
    name = "filmic",
    version,
    about = "Filmic — Cinema Film Simulation & RAW Darkroom Studio CLI"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// Input image file (DNG, RAW, EXR, PFM, HDR, JPEG, or PNG) for shorthand development
    #[arg(value_name = "INPUT")]
    pub input: Option<PathBuf>,

    /// Input image file via -i / --input flag
    #[arg(short = 'i', long = "input", value_name = "INPUT")]
    pub input_flag: Option<PathBuf>,

    /// Output file path (.jpg, .png, .webp, .jxl, .tif, .exr, .pfm, .hdr)
    #[arg(short, long, default_value = DEFAULT_OUTPUT_JPEG)]
    pub output: PathBuf,

    /// Explicit output container format override (overrides extension inference)
    #[arg(long = "format", value_enum)]
    pub output_format: Option<BatchOutputFormatArg>,

    /// HDR float output format shorthands (--exr, --pfm, --hdr, --tiff-f32, --jxl-f16)
    #[command(flatten)]
    pub hdr_output: HdrOutputCliArgs,

    #[command(flatten)]
    pub shared: SharedDevelopOptions,

    /// List all 12 built-in canonical film stock presets
    #[arg(short = 'l', long)]
    pub list_presets: bool,

    /// Emit machine-readable JSON reports to stdout where supported
    #[arg(long = "json", global = true)]
    pub json: bool,
}
