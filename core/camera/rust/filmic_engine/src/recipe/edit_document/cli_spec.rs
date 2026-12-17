//! Strongly-typed parser & round-trip formatter for repeatable inline CLI `--filter <spec>`
//! arguments (e.g. `mist:0.25`, `grain:strip`, `grain:35mm:0.18`, `halation:strip`, `push:+1.0`,
//! `toner:selenium:0.35`, `xproc:e6_c41`, `bleach:0.4`, `glass:yellow`, `denoise:0.3:0.5`,
//! `vignette:0.2`, `border:35mm`).

use std::fmt;

use super::modifiers::{
    DEFAULT_MODIFIER_SOLARIZATION_THRESHOLD, MAX_PUSH_PULL_STOPS, MIN_PUSH_PULL_STOPS,
    ModifierBlendMode, ModifierId, RecipeModifier, RecipeModifierPayload,
};
use crate::{
    capture::photo_frame::PhotoFrameStyle,
    color_science::{
        OpticalMistProfile, SpectralGlassFilter, bleach_bypass::BleachBypassMode,
        cross_processing::CrossProcessMode, infrared::InfraredMode, solarization::SolarizationMode,
        toning::DarkroomToner,
    },
    constants::{
        MAX_HALATION_BOUNCES, MAX_OPTICAL_MIST_SCALE, MAX_OPTICAL_MIST_STRENGTH,
        MAX_OPTICAL_MIST_WARMTH, MIN_HALATION_BOUNCES, MIN_OPTICAL_MIST_SCALE,
        MIN_OPTICAL_MIST_WARMTH,
    },
    optics::{AnamorphicCoating, ApertureBladeCount},
    presets::FilmFormatGauge,
    recipe::{
        HalationResponseMode, MonoContrastFilter, default_halation_bounces,
        default_optical_mist_scale,
    },
};

const USAGE_HINT: &str = "Examples: mist:0.25, mist:warm-halo:0.35, grain:strip, grain:35mm:0.18, \
halation:strip, halation:0.30, push:+1.0, pull:1.0, toner:selenium:0.35, xproc:e6_c41, \
bleach:0.4, glass:yellow, mono-glass:red, ir:eir:0.8, leak:0.25, vignette:0.2, \
flare:0.35:0.2, clarity:0.2, dehaze:0.15, denoise:0.3:0.5, solarize:subtle:0.5, \
border:35mm, lut:look.cube:0.8";

/// Strongly-typed error returned when parsing an inline CLI `--filter <spec>` token fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliFilterSpecError {
    EmptySpec,
    UnknownFilter(String),
    MissingArgument {
        filter: String,
        expected: &'static str,
    },
    InvalidNumber {
        filter: String,
        raw: String,
    },
    OutOfRange {
        filter: String,
        value: String,
        range: &'static str,
    },
    UnknownOption {
        filter: String,
        raw: String,
        valid: &'static str,
    },
}

impl fmt::Display for CliFilterSpecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySpec => write!(f, "empty --filter spec. {USAGE_HINT}"),
            Self::UnknownFilter(name) => {
                write!(f, "unknown --filter '{name}'. {USAGE_HINT}")
            }
            Self::MissingArgument { filter, expected } => {
                write!(f, "--filter '{filter}' requires {expected}. {USAGE_HINT}")
            }
            Self::InvalidNumber { filter, raw } => {
                write!(f, "--filter '{filter}' expected a number, got '{raw}'")
            }
            Self::OutOfRange {
                filter,
                value,
                range,
            } => {
                write!(f, "--filter '{filter}' value {value} out of range {range}")
            }
            Self::UnknownOption { filter, raw, valid } => {
                write!(
                    f,
                    "--filter '{filter}' invalid option '{raw}' (expected: {valid})"
                )
            }
        }
    }
}

impl std::error::Error for CliFilterSpecError {}

fn norm(raw: &str) -> String {
    raw.trim().to_ascii_lowercase().replace('_', "-")
}

fn is_strip_token(raw: &str) -> bool {
    matches!(norm(raw).as_str(), "strip" | "off" | "none" | "zero")
}

fn parse_f32_in_range(
    filter: &str,
    raw: &str,
    min: f32,
    max: f32,
    range_label: &'static str,
) -> Result<f32, CliFilterSpecError> {
    let parsed: f32 = raw
        .trim()
        .parse()
        .map_err(|_| CliFilterSpecError::InvalidNumber {
            filter: filter.to_string(),
            raw: raw.to_string(),
        })?;
    if !parsed.is_finite() || parsed < min || parsed > max {
        return Err(CliFilterSpecError::OutOfRange {
            filter: filter.to_string(),
            value: raw.to_string(),
            range: range_label,
        });
    }
    Ok(parsed)
}

fn parse_gauge(raw: &str) -> Option<FilmFormatGauge> {
    match norm(raw).as_str() {
        "default" | "stock" => Some(FilmFormatGauge::StockDefault),
        "8mm" | "super8" | "super-8" => Some(FilmFormatGauge::Super8),
        "half" | "half-frame" | "18x24" => Some(FilmFormatGauge::HalfFrame18x24),
        "35mm" | "135" | "full-frame" => Some(FilmFormatGauge::FullFrame35mm),
        "6x45" | "645" | "med" | "medium" => Some(FilmFormatGauge::Medium6x45),
        "6x7" | "67" => Some(FilmFormatGauge::Medium6x7),
        "4x5" | "45" | "large" => Some(FilmFormatGauge::Large4x5),
        _ => None,
    }
}

fn parse_mist_profile(raw: &str) -> Option<OpticalMistProfile> {
    match norm(raw).as_str() {
        "classic" | "classic-mist" => Some(OpticalMistProfile::ClassicMist),
        "soft" | "soft-micro" => Some(OpticalMistProfile::SoftMicro),
        "warm" | "warm-halo" => Some(OpticalMistProfile::WarmHalo),
        "bloom" | "atmospheric" | "atmospheric-bloom" => Some(OpticalMistProfile::AtmosphericBloom),
        _ => None,
    }
}

fn parse_spectral_glass(
    filter: &str,
    raw: &str,
) -> Result<SpectralGlassFilter, CliFilterSpecError> {
    match norm(raw).as_str() {
        "none" | "off" | "strip" => Ok(SpectralGlassFilter::None),
        "yellow" | "yellow8" | "yellow-8" => Ok(SpectralGlassFilter::Wratten8Yellow),
        "orange" | "orange21" | "orange-21" => Ok(SpectralGlassFilter::Wratten21Orange),
        "red" | "red25" | "red-25" => Ok(SpectralGlassFilter::Wratten25Red),
        "green" | "green11" | "green-11" => Ok(SpectralGlassFilter::Wratten11Green),
        "yellow-green" | "foliage" => Ok(SpectralGlassFilter::YellowGreenFoliage),
        "ortho580" | "ortho-580" | "ortho" => Ok(SpectralGlassFilter::Orthochromatic580),
        "ortho550" | "ortho-550" => Ok(SpectralGlassFilter::Orthochromatic550),
        "blue" | "blue47" | "blue-47" => Ok(SpectralGlassFilter::Wratten47Blue),
        "sodium" | "sodium-notch" | "didymium" => Ok(SpectralGlassFilter::DidymiumSodiumNotch),
        other => Err(CliFilterSpecError::UnknownOption {
            filter: filter.to_string(),
            raw: other.to_string(),
            valid: "yellow, orange, red, green, yellow-green, ortho580, ortho550, blue47, sodium, strip",
        }),
    }
}

fn parse_mono_glass(filter: &str, raw: &str) -> Result<MonoContrastFilter, CliFilterSpecError> {
    match norm(raw).as_str() {
        "none" | "off" | "strip" => Ok(MonoContrastFilter::None),
        "yellow" | "yellow8" => Ok(MonoContrastFilter::Yellow),
        "orange" | "orange21" => Ok(MonoContrastFilter::Orange),
        "red" | "red25" => Ok(MonoContrastFilter::Red),
        "green" | "green11" => Ok(MonoContrastFilter::Green),
        other => Err(CliFilterSpecError::UnknownOption {
            filter: filter.to_string(),
            raw: other.to_string(),
            valid: "yellow, orange, red, green, strip",
        }),
    }
}

fn make_mod(
    id: ModifierId,
    blend_mode: ModifierBlendMode,
    strength: f32,
    payload: RecipeModifierPayload,
) -> RecipeModifier {
    RecipeModifier {
        id,
        enabled: true,
        strength,
        blend_mode,
        payload,
    }
    .sanitized()
}

fn require_arg<'a>(
    kind: &str,
    args: &[&'a str],
    index: usize,
    expected: &'static str,
) -> Result<&'a str, CliFilterSpecError> {
    args.get(index)
        .copied()
        .ok_or_else(|| CliFilterSpecError::MissingArgument {
            filter: kind.to_string(),
            expected,
        })
}

fn parse_unit_or_delta(
    kind: &str,
    raw: &str,
) -> Result<(ModifierBlendMode, f32), CliFilterSpecError> {
    let is_delta = raw.trim().starts_with(['+', '-']);
    let (min, range) = if is_delta {
        (-1.0, "[-1.0, 1.0]")
    } else {
        (0.0, "[0.0, 1.0]")
    };
    let strength = parse_f32_in_range(kind, raw, min, 1.0, range)?;
    let mode = if is_delta {
        ModifierBlendMode::RelativeDelta
    } else {
        ModifierBlendMode::Override
    };
    Ok((mode, strength))
}

fn parse_opt_f32(
    kind: &str,
    args: &[&str],
    index: usize,
    (min, max, range): (f32, f32, &'static str),
    default: f32,
) -> Result<f32, CliFilterSpecError> {
    match args.get(index) {
        Some(raw) => parse_f32_in_range(kind, raw, min, max, range),
        None => Ok(default),
    }
}

fn parse_grain_spec(
    kind: &str,
    args: &[&str],
    id: ModifierId,
) -> Result<RecipeModifier, CliFilterSpecError> {
    let first = require_arg(
        kind,
        args,
        0,
        "'strip', '<strength>', or '<gauge>:<strength>'",
    )?;
    let grain_payload = |gauge| RecipeModifierPayload::FilmGrain {
        gauge,
        roughness: 1.0,
        color_correlation: 1.0,
    };
    if is_strip_token(first) {
        return Ok(make_mod(
            id,
            ModifierBlendMode::StripToZero,
            0.0,
            grain_payload(FilmFormatGauge::StockDefault),
        ));
    }
    let (gauge, strength_raw) = match parse_gauge(first) {
        Some(g) => (g, require_arg(kind, args, 1, "'<strength>' after gauge")?),
        None => (FilmFormatGauge::StockDefault, first),
    };
    let (mode, strength) = parse_unit_or_delta(kind, strength_raw)?;
    Ok(make_mod(id, mode, strength, grain_payload(gauge)))
}

fn parse_halation_spec(
    kind: &str,
    args: &[&str],
    id: ModifierId,
) -> Result<RecipeModifier, CliFilterSpecError> {
    let first = require_arg(kind, args, 0, "'strip' or '<strength>[:bounces]'")?;
    if is_strip_token(first) {
        return Ok(make_mod(
            id,
            ModifierBlendMode::StripToZero,
            0.0,
            RecipeModifierPayload::Halation {
                bounces: default_halation_bounces(),
                response_mode: HalationResponseMode::Additive,
            },
        ));
    }
    let (mode, strength) = parse_unit_or_delta(kind, first)?;
    let bounces = match args.get(1) {
        Some(b_raw) => {
            let parsed: u32 =
                b_raw
                    .trim()
                    .parse()
                    .map_err(|_| CliFilterSpecError::InvalidNumber {
                        filter: kind.to_string(),
                        raw: (*b_raw).to_string(),
                    })?;
            if !(MIN_HALATION_BOUNCES..=MAX_HALATION_BOUNCES).contains(&parsed) {
                return Err(CliFilterSpecError::OutOfRange {
                    filter: kind.to_string(),
                    value: (*b_raw).to_string(),
                    range: "[1, 6]",
                });
            }
            parsed
        }
        None => default_halation_bounces(),
    };
    Ok(make_mod(
        id,
        mode,
        strength,
        RecipeModifierPayload::Halation {
            bounces,
            response_mode: HalationResponseMode::Additive,
        },
    ))
}

fn parse_mist_spec(
    kind: &str,
    args: &[&str],
    id: ModifierId,
) -> Result<RecipeModifier, CliFilterSpecError> {
    let first = require_arg(
        kind,
        args,
        0,
        "'strip', '<strength>', or '<profile>:<strength>[:scale[:warmth]]'",
    )?;
    if is_strip_token(first) {
        return Ok(make_mod(
            id,
            ModifierBlendMode::StripToZero,
            0.0,
            RecipeModifierPayload::OpticalMist {
                profile: OpticalMistProfile::ClassicMist,
                scale: default_optical_mist_scale(),
                warmth: 0.0,
            },
        ));
    }
    let (profile, offset) = match parse_mist_profile(first) {
        Some(p) => (p, 1),
        None => (OpticalMistProfile::ClassicMist, 0),
    };
    let strength_raw = require_arg(kind, args, offset, "'<strength>'")?;
    let strength = parse_f32_in_range(
        kind,
        strength_raw,
        0.0,
        MAX_OPTICAL_MIST_STRENGTH,
        "[0.0, 2.0]",
    )?;
    let scale = parse_opt_f32(
        kind,
        args,
        offset + 1,
        (
            MIN_OPTICAL_MIST_SCALE,
            MAX_OPTICAL_MIST_SCALE,
            "[0.25, 4.0]",
        ),
        default_optical_mist_scale(),
    )?;
    let warmth = parse_opt_f32(
        kind,
        args,
        offset + 2,
        (
            MIN_OPTICAL_MIST_WARMTH,
            MAX_OPTICAL_MIST_WARMTH,
            "[-1.0, 1.0]",
        ),
        0.0,
    )?;
    Ok(make_mod(
        id,
        ModifierBlendMode::Override,
        strength,
        RecipeModifierPayload::OpticalMist {
            profile,
            scale,
            warmth,
        },
    ))
}

fn parse_scalar_spec(
    kind: &str,
    args: &[&str],
    id: ModifierId,
    payload: RecipeModifierPayload,
    signed: bool,
) -> Result<RecipeModifier, CliFilterSpecError> {
    let expected = if signed {
        "'strip' or '<delta>' in [-1.0, 1.0]"
    } else {
        "'strip' or '<strength>'"
    };
    let first = require_arg(kind, args, 0, expected)?;
    if is_strip_token(first) {
        return Ok(make_mod(id, ModifierBlendMode::StripToZero, 0.0, payload));
    }
    let (min, range) = if signed {
        (-1.0, "[-1.0, 1.0]")
    } else {
        (0.0, "[0.0, 1.0]")
    };
    let value = parse_f32_in_range(kind, first, min, 1.0, range)?;
    Ok(make_mod(id, ModifierBlendMode::Override, value, payload))
}

fn parse_glass_or_ir_spec(
    kind: &str,
    args: &[&str],
    id: ModifierId,
) -> Result<RecipeModifier, CliFilterSpecError> {
    match kind {
        "glass" | "spectral-glass" => {
            let first = require_arg(
                kind,
                args,
                0,
                "'<filter>' (e.g. yellow, orange, red, green, sodium, strip)",
            )?;
            let filter = parse_spectral_glass(kind, first)?;
            let mode = if filter == SpectralGlassFilter::None {
                ModifierBlendMode::StripToZero
            } else {
                ModifierBlendMode::Override
            };
            Ok(make_mod(
                id,
                mode,
                1.0,
                RecipeModifierPayload::SpectralGlass { filter },
            ))
        }
        "mono-glass" | "mono-filter" => {
            let first = require_arg(
                kind,
                args,
                0,
                "'<filter>' (yellow, orange, red, green, strip)",
            )?;
            let filter = parse_mono_glass(kind, first)?;
            let mode = if filter == MonoContrastFilter::None {
                ModifierBlendMode::StripToZero
            } else {
                ModifierBlendMode::Override
            };
            Ok(make_mod(
                id,
                mode,
                1.0,
                RecipeModifierPayload::MonoContrastGlass { filter },
            ))
        }
        _ => {
            let first = require_arg(
                kind,
                args,
                0,
                "'<mode>[:strength]' (eir, wood, supercolor, strip)",
            )?;
            if is_strip_token(first) {
                return Ok(make_mod(
                    id,
                    ModifierBlendMode::StripToZero,
                    0.0,
                    RecipeModifierPayload::Infrared {
                        mode: InfraredMode::None,
                    },
                ));
            }
            let ir_mode = match norm(first).as_str() {
                "eir" | "aerochrome" | "false-color" => InfraredMode::AerochromeEir,
                "wood" | "wood-effect" => InfraredMode::WoodEffectBw,
                "supercolor" | "590" => InfraredMode::SuperColor590,
                other => {
                    return Err(CliFilterSpecError::UnknownOption {
                        filter: kind.to_string(),
                        raw: other.to_string(),
                        valid: "eir, wood, supercolor, strip",
                    });
                }
            };
            let strength = parse_opt_f32(kind, args, 1, (0.0, 1.0, "[0.0, 1.0]"), 1.0)?;
            Ok(make_mod(
                id,
                ModifierBlendMode::Override,
                strength,
                RecipeModifierPayload::Infrared { mode: ir_mode },
            ))
        }
    }
}

fn parse_toner_spec(
    kind: &str,
    args: &[&str],
    id: ModifierId,
) -> Result<RecipeModifier, CliFilterSpecError> {
    let first = require_arg(
        kind,
        args,
        0,
        "'<toner>[:strength[:balance]]' (selenium, sepia, cyanotype, platinum, gold, strip)",
    )?;
    if is_strip_token(first) {
        return Ok(make_mod(
            id,
            ModifierBlendMode::StripToZero,
            0.0,
            RecipeModifierPayload::PaperToner {
                toner: DarkroomToner::None,
                balance: 0.0,
            },
        ));
    }
    let toner = match norm(first).as_str() {
        "selenium" => DarkroomToner::Selenium,
        "sepia" => DarkroomToner::Sepia,
        "cyanotype" => DarkroomToner::Cyanotype,
        "platinum" | "platinum-palladium" => DarkroomToner::PlatinumPalladium,
        "gold" | "gold-chloride" => DarkroomToner::GoldChloride,
        other => {
            return Err(CliFilterSpecError::UnknownOption {
                filter: kind.to_string(),
                raw: other.to_string(),
                valid: "selenium, sepia, cyanotype, platinum, gold, strip",
            });
        }
    };
    let strength = parse_opt_f32(kind, args, 1, (0.0, 1.0, "[0.0, 1.0]"), 1.0)?;
    let balance = parse_opt_f32(kind, args, 2, (-1.0, 1.0, "[-1.0, 1.0]"), 0.0)?;
    Ok(make_mod(
        id,
        ModifierBlendMode::Override,
        strength,
        RecipeModifierPayload::PaperToner { toner, balance },
    ))
}

fn parse_xproc_spec(
    kind: &str,
    args: &[&str],
    id: ModifierId,
) -> Result<RecipeModifier, CliFilterSpecError> {
    let first = require_arg(
        kind,
        args,
        0,
        "'<mode>' (e6_c41, c41_e6, color-chrome, color-chrome-blue, luma-skin-pro, strip)",
    )?;
    if is_strip_token(first) {
        return Ok(make_mod(
            id,
            ModifierBlendMode::StripToZero,
            0.0,
            RecipeModifierPayload::CrossProcess {
                mode: CrossProcessMode::None,
            },
        ));
    }
    let mode = match norm(first).as_str() {
        "e6-c41" | "e6-in-c41" => CrossProcessMode::E6InC41,
        "c41-e6" | "c41-in-e6" => CrossProcessMode::C41InE6,
        "color-chrome" | "chrome" => CrossProcessMode::ColorChrome,
        "color-chrome-blue" | "chrome-blue" => CrossProcessMode::ColorChromeBlue,
        "luma-skin-pro" | "luma" => CrossProcessMode::LumaSkinPro,
        other => {
            return Err(CliFilterSpecError::UnknownOption {
                filter: kind.to_string(),
                raw: other.to_string(),
                valid: "e6_c41, c41_e6, color-chrome, color-chrome-blue, luma-skin-pro, strip",
            });
        }
    };
    Ok(make_mod(
        id,
        ModifierBlendMode::Override,
        1.0,
        RecipeModifierPayload::CrossProcess { mode },
    ))
}

fn parse_bleach_spec(
    kind: &str,
    args: &[&str],
    id: ModifierId,
) -> Result<RecipeModifier, CliFilterSpecError> {
    let first = require_arg(
        kind,
        args,
        0,
        "'strip', '<strength>', or '<subtle|moderate|full>[:strength]'",
    )?;
    if is_strip_token(first) {
        return Ok(make_mod(
            id,
            ModifierBlendMode::StripToZero,
            0.0,
            RecipeModifierPayload::BleachBypass {
                mode: BleachBypassMode::None,
            },
        ));
    }
    let named = match norm(first).as_str() {
        "subtle" => Some(BleachBypassMode::Subtle25),
        "moderate" => Some(BleachBypassMode::Moderate50),
        "full" => Some(BleachBypassMode::Full100),
        _ => None,
    };
    let (mode, strength) = if let Some(bb) = named {
        (
            bb,
            parse_opt_f32(kind, args, 1, (0.0, 1.0, "[0.0, 1.0]"), 1.0)?,
        )
    } else {
        let s = parse_f32_in_range(kind, first, 0.0, 1.0, "[0.0, 1.0]")?;
        let bb = if s <= f32::EPSILON {
            BleachBypassMode::None
        } else {
            BleachBypassMode::Full100
        };
        (bb, s)
    };
    Ok(make_mod(
        id,
        ModifierBlendMode::Override,
        strength,
        RecipeModifierPayload::BleachBypass { mode },
    ))
}

fn parse_flare_or_denoise_spec(
    kind: &str,
    args: &[&str],
    id: ModifierId,
) -> Result<RecipeModifier, CliFilterSpecError> {
    if kind == "denoise" {
        let first = require_arg(kind, args, 0, "'strip' or '<luma>[:chroma]'")?;
        if is_strip_token(first) {
            return Ok(make_mod(
                id,
                ModifierBlendMode::StripToZero,
                0.0,
                RecipeModifierPayload::Denoise {
                    luma: 0.0,
                    chroma: 0.0,
                },
            ));
        }
        let luma = parse_f32_in_range(kind, first, 0.0, 1.0, "[0.0, 1.0]")?;
        let chroma = parse_opt_f32(kind, args, 1, (0.0, 1.0, "[0.0, 1.0]"), luma)?;
        return Ok(make_mod(
            id,
            ModifierBlendMode::Override,
            1.0,
            RecipeModifierPayload::Denoise { luma, chroma },
        ));
    }
    let first = require_arg(kind, args, 0, "'strip' or '<streak>[:ghost]'")?;
    if is_strip_token(first) {
        return Ok(make_mod(
            id,
            ModifierBlendMode::StripToZero,
            0.0,
            RecipeModifierPayload::LensFlare {
                anamorphic_streak: 0.0,
                streak_tint: AnamorphicCoating::CookeBlue,
                ghost_intensity: 0.0,
                spectral_dispersion: 0.0,
                aperture_blades: ApertureBladeCount::Circular,
            },
        ));
    }
    let streak = parse_f32_in_range(kind, first, 0.0, 1.0, "[0.0, 1.0]")?;
    let ghost = parse_opt_f32(kind, args, 1, (0.0, 1.0, "[0.0, 1.0]"), 0.0)?;
    Ok(make_mod(
        id,
        ModifierBlendMode::Override,
        1.0,
        RecipeModifierPayload::LensFlare {
            anamorphic_streak: streak,
            streak_tint: AnamorphicCoating::CookeBlue,
            ghost_intensity: ghost,
            spectral_dispersion: 0.0,
            aperture_blades: ApertureBladeCount::Six,
        },
    ))
}

fn parse_solarize_spec(
    kind: &str,
    args: &[&str],
    id: ModifierId,
) -> Result<RecipeModifier, CliFilterSpecError> {
    let first = require_arg(
        kind,
        args,
        0,
        "'<subtle|dramatic|strip>[:strength[:threshold]]'",
    )?;
    if is_strip_token(first) {
        return Ok(make_mod(
            id,
            ModifierBlendMode::StripToZero,
            0.0,
            RecipeModifierPayload::Solarization {
                mode: SolarizationMode::None,
                threshold: DEFAULT_MODIFIER_SOLARIZATION_THRESHOLD,
            },
        ));
    }
    let mode = match norm(first).as_str() {
        "subtle" => SolarizationMode::Subtle,
        "dramatic" => SolarizationMode::Dramatic,
        other => {
            return Err(CliFilterSpecError::UnknownOption {
                filter: kind.to_string(),
                raw: other.to_string(),
                valid: "subtle, dramatic, strip",
            });
        }
    };
    let strength = parse_opt_f32(kind, args, 1, (0.0, 1.0, "[0.0, 1.0]"), 1.0)?;
    let threshold = parse_opt_f32(
        kind,
        args,
        2,
        (0.1, 0.9, "[0.1, 0.9]"),
        DEFAULT_MODIFIER_SOLARIZATION_THRESHOLD,
    )?;
    Ok(make_mod(
        id,
        ModifierBlendMode::Override,
        strength,
        RecipeModifierPayload::Solarization { mode, threshold },
    ))
}

fn parse_border_or_lut_spec(
    kind: &str,
    args: &[&str],
    id: ModifierId,
) -> Result<RecipeModifier, CliFilterSpecError> {
    if matches!(kind, "lut" | "cube-lut") {
        let path = require_arg(kind, args, 0, "'<path.cube>[:strength]'")?.trim();
        if path.is_empty() {
            return Err(CliFilterSpecError::MissingArgument {
                filter: kind.to_string(),
                expected: "'<path.cube>[:strength]'",
            });
        }
        let strength = parse_opt_f32(kind, args, 1, (0.0, 1.0, "[0.0, 1.0]"), 1.0)?;
        return Ok(make_mod(
            id,
            ModifierBlendMode::Override,
            strength,
            RecipeModifierPayload::CustomCubeLut {
                title: path.to_string(),
                lut_path: Some(path.to_string()),
            },
        ));
    }
    let first = require_arg(
        kind,
        args,
        0,
        "'35mm', 'gallery-white', 'obsidian-matte', 'instant-caption', or 'strip'",
    )?;
    let make_frame = |mode, strength, style| {
        make_mod(
            id,
            mode,
            strength,
            RecipeModifierPayload::PrintFrame {
                style,
                show_film_simulation: true,
                show_exposure_metadata: true,
                show_caption_label: true,
                caption_label: String::new(),
            },
        )
    };
    if is_strip_token(first) {
        return Ok(make_frame(
            ModifierBlendMode::StripToZero,
            0.0,
            PhotoFrameStyle::None,
        ));
    }
    let style =
        PhotoFrameStyle::parse_slug(first).map_err(|_| CliFilterSpecError::UnknownOption {
            filter: kind.to_string(),
            raw: first.to_string(),
            valid: "35mm, gallery-white, obsidian-matte, instant-caption, strip",
        })?;
    Ok(make_frame(ModifierBlendMode::Override, 1.0, style))
}

/// Parses an inline CLI `--filter <spec>` string into a sanitized [`RecipeModifier`].
///
/// # Errors
///
/// Fails loudly with a structured [`CliFilterSpecError`] containing valid examples whenever the
/// filter name, enum slug, or numeric range is invalid.
pub fn parse_inline_modifier_spec(
    raw: &str,
    id: ModifierId,
) -> Result<RecipeModifier, CliFilterSpecError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CliFilterSpecError::EmptySpec);
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    let kind = norm(parts[0]);
    let args = &parts[1..];

    match kind.as_str() {
        "grain" | "film-grain" => parse_grain_spec(&kind, args, id),
        "halation" => parse_halation_spec(&kind, args, id),
        "mist" | "optical-mist" => parse_mist_spec(&kind, args, id),
        "diffusion" | "diffuse" => parse_scalar_spec(
            &kind,
            args,
            id,
            RecipeModifierPayload::GlassDiffusion,
            false,
        ),
        "glass" | "spectral-glass" | "mono-glass" | "mono-filter" | "ir" | "infrared" => {
            parse_glass_or_ir_spec(&kind, args, id)
        }
        "push" | "push-pull" | "pull" => {
            let first = require_arg(&kind, args, 0, "'<stops>' (e.g. +1.0, -1.0, +2.0)")?;
            let raw_stops = parse_f32_in_range(
                &kind,
                first,
                MIN_PUSH_PULL_STOPS,
                MAX_PUSH_PULL_STOPS,
                "[-2.0, +3.0]",
            )?;
            let stops = if kind == "pull" {
                -raw_stops.abs()
            } else {
                raw_stops
            };
            Ok(make_mod(
                id,
                ModifierBlendMode::RelativeDelta,
                1.0,
                RecipeModifierPayload::PushPull { stops },
            ))
        }
        "toner" | "paper-toner" => parse_toner_spec(&kind, args, id),
        "xproc" | "cross-process" => parse_xproc_spec(&kind, args, id),
        "bleach" | "bleach-bypass" => parse_bleach_spec(&kind, args, id),
        "leak" | "light-leak" => {
            parse_scalar_spec(&kind, args, id, RecipeModifierPayload::LightLeak, false)
        }
        "vignette" => {
            let first = require_arg(&kind, args, 0, "'strip' or '<strength>'")?;
            if is_strip_token(first) {
                return Ok(make_mod(
                    id,
                    ModifierBlendMode::StripToZero,
                    0.0,
                    RecipeModifierPayload::Vignette,
                ));
            }
            let (mode, strength) = parse_unit_or_delta(&kind, first)?;
            Ok(make_mod(
                id,
                mode,
                strength,
                RecipeModifierPayload::Vignette,
            ))
        }
        "flare" | "lens-flare" | "denoise" => parse_flare_or_denoise_spec(&kind, args, id),
        "clarity" => parse_scalar_spec(&kind, args, id, RecipeModifierPayload::Clarity, true),
        "dehaze" => parse_scalar_spec(&kind, args, id, RecipeModifierPayload::Dehaze, true),
        "solarize" | "solarization" => parse_solarize_spec(&kind, args, id),
        "border" | "frame" | "print-frame" | "lut" | "cube-lut" => {
            parse_border_or_lut_spec(&kind, args, id)
        }
        other => Err(CliFilterSpecError::UnknownFilter(other.to_string())),
    }
}

fn spectral_glass_slug(filter: SpectralGlassFilter) -> &'static str {
    match filter {
        SpectralGlassFilter::None => "strip",
        SpectralGlassFilter::Wratten8Yellow => "yellow8",
        SpectralGlassFilter::Wratten21Orange => "orange21",
        SpectralGlassFilter::Wratten25Red => "red25",
        SpectralGlassFilter::Wratten11Green => "green11",
        SpectralGlassFilter::Orthochromatic580 => "ortho580",
        SpectralGlassFilter::Wratten47Blue => "blue47",
        SpectralGlassFilter::DidymiumSodiumNotch => "sodium",
        SpectralGlassFilter::Orthochromatic550 => "ortho550",
        SpectralGlassFilter::YellowGreenFoliage => "yellow-green",
    }
}

fn format_lab_modifier_spec(payload: &RecipeModifierPayload, s: f32, strip: bool) -> String {
    match payload {
        RecipeModifierPayload::PushPull { stops } => format!("push:{:+.2}", stops * s),
        RecipeModifierPayload::CrossProcess { mode }
            if strip || *mode == CrossProcessMode::None =>
        {
            "xproc:strip".to_string()
        }
        RecipeModifierPayload::CrossProcess { mode } => {
            let slug = match mode {
                CrossProcessMode::None => "strip",
                CrossProcessMode::E6InC41 => "e6-in-c41",
                CrossProcessMode::C41InE6 => "c41-in-e6",
                CrossProcessMode::ColorChrome => "color-chrome",
                CrossProcessMode::ColorChromeBlue => "color-chrome-blue",
                CrossProcessMode::LumaSkinPro => "luma-skin-pro",
            };
            format!("xproc:{slug}")
        }
        RecipeModifierPayload::BleachBypass { mode }
            if strip || *mode == BleachBypassMode::None =>
        {
            "bleach:strip".to_string()
        }
        RecipeModifierPayload::BleachBypass { mode } => {
            let slug = match mode {
                BleachBypassMode::None => "strip",
                BleachBypassMode::Subtle25 => "subtle",
                BleachBypassMode::Moderate50 => "moderate",
                BleachBypassMode::Full100 => "full",
            };
            format!("bleach:{slug}:{s:.2}")
        }
        RecipeModifierPayload::PaperToner { toner, .. }
            if strip || *toner == DarkroomToner::None =>
        {
            "toner:strip".to_string()
        }
        RecipeModifierPayload::PaperToner { toner, balance } => {
            let slug = match toner {
                DarkroomToner::None => "strip",
                DarkroomToner::Selenium => "selenium",
                DarkroomToner::Sepia => "sepia",
                DarkroomToner::Cyanotype => "cyanotype",
                DarkroomToner::PlatinumPalladium => "platinum",
                DarkroomToner::GoldChloride => "gold",
            };
            format!("toner:{slug}:{s:.2}:{balance:+.2}")
        }
        RecipeModifierPayload::Solarization { mode, .. }
            if strip || *mode == SolarizationMode::None =>
        {
            "solarize:strip".to_string()
        }
        RecipeModifierPayload::Solarization { mode, threshold } => {
            let slug = match mode {
                SolarizationMode::None => "strip",
                SolarizationMode::Subtle => "subtle",
                SolarizationMode::Dramatic => "dramatic",
            };
            format!("solarize:{slug}:{s:.2}:{threshold:.2}")
        }
        RecipeModifierPayload::CustomCubeLut { title, lut_path } => {
            let label = lut_path.as_deref().unwrap_or(title.as_str());
            format!("lut:{label}:{s:.2}")
        }
        RecipeModifierPayload::PrintFrame { style, .. }
            if strip || *style == PhotoFrameStyle::None =>
        {
            "border:strip".to_string()
        }
        RecipeModifierPayload::PrintFrame { style, .. } => format!("border:{}", style.slug()),
        _ => String::new(),
    }
}

/// Formats a [`RecipeModifier`] back into a concise CLI `--filter` specification string.
#[must_use]
pub fn format_inline_modifier_spec(modifier: &RecipeModifier) -> String {
    let strip = modifier.blend_mode == ModifierBlendMode::StripToZero;
    let s = modifier.strength;
    match &modifier.payload {
        RecipeModifierPayload::FilmGrain { .. } if strip => "grain:strip".to_string(),
        RecipeModifierPayload::FilmGrain { gauge, .. } => {
            let g_slug = match gauge {
                FilmFormatGauge::StockDefault => "",
                FilmFormatGauge::Super8 => "8mm:",
                FilmFormatGauge::HalfFrame18x24 => "half:",
                FilmFormatGauge::FullFrame35mm => "35mm:",
                FilmFormatGauge::Medium6x45 => "6x45:",
                FilmFormatGauge::Medium6x7 => "6x7:",
                FilmFormatGauge::Large4x5 => "4x5:",
            };
            format!("grain:{g_slug}{s:.2}")
        }
        RecipeModifierPayload::Halation { .. } if strip => "halation:strip".to_string(),
        RecipeModifierPayload::Halation { bounces, .. } => format!("halation:{s:.2}:{bounces}"),
        RecipeModifierPayload::OpticalMist { .. } if strip => "mist:strip".to_string(),
        RecipeModifierPayload::OpticalMist { profile, .. } => {
            let p = match profile {
                OpticalMistProfile::ClassicMist => "classic-mist",
                OpticalMistProfile::SoftMicro => "soft-micro",
                OpticalMistProfile::WarmHalo => "warm-halo",
                OpticalMistProfile::AtmosphericBloom => "atmospheric-bloom",
            };
            format!("mist:{p}:{s:.2}")
        }
        RecipeModifierPayload::GlassDiffusion if strip => "diffusion:strip".to_string(),
        RecipeModifierPayload::GlassDiffusion => format!("diffusion:{s:.2}"),
        RecipeModifierPayload::SpectralGlass { filter } => {
            let slug = if strip {
                "strip"
            } else {
                spectral_glass_slug(*filter)
            };
            format!("glass:{slug}")
        }
        RecipeModifierPayload::MonoContrastGlass { filter } => {
            let slug = if strip {
                "strip"
            } else {
                match filter {
                    MonoContrastFilter::None => "strip",
                    MonoContrastFilter::Yellow => "yellow",
                    MonoContrastFilter::Orange => "orange",
                    MonoContrastFilter::Red => "red",
                    MonoContrastFilter::Green => "green",
                }
            };
            format!("mono-glass:{slug}")
        }
        RecipeModifierPayload::Infrared { mode } if strip || *mode == InfraredMode::None => {
            "ir:strip".to_string()
        }
        RecipeModifierPayload::Infrared { mode } => {
            let slug = match mode {
                InfraredMode::None => "strip",
                InfraredMode::AerochromeEir => "eir",
                InfraredMode::WoodEffectBw => "wood",
                InfraredMode::SuperColor590 => "supercolor",
            };
            format!("ir:{slug}:{s:.2}")
        }
        RecipeModifierPayload::LightLeak if strip => "leak:strip".to_string(),
        RecipeModifierPayload::LightLeak => format!("leak:{s:.2}"),
        RecipeModifierPayload::Vignette if strip => "vignette:strip".to_string(),
        RecipeModifierPayload::Vignette => format!("vignette:{s:.2}"),
        RecipeModifierPayload::LensFlare { .. } if strip => "flare:strip".to_string(),
        RecipeModifierPayload::LensFlare {
            anamorphic_streak,
            ghost_intensity,
            ..
        } => format!(
            "flare:{:.2}:{:.2}",
            anamorphic_streak * s,
            ghost_intensity * s
        ),
        RecipeModifierPayload::Clarity if strip => "clarity:strip".to_string(),
        RecipeModifierPayload::Clarity => format!("clarity:{s:+.2}"),
        RecipeModifierPayload::Dehaze if strip => "dehaze:strip".to_string(),
        RecipeModifierPayload::Dehaze => format!("dehaze:{s:+.2}"),
        RecipeModifierPayload::Denoise { .. } if strip => "denoise:strip".to_string(),
        RecipeModifierPayload::Denoise { luma, chroma } => {
            format!("denoise:{:.2}:{:.2}", luma * s, chroma * s)
        }
        other => format_lab_modifier_spec(other, s, strip),
    }
}
