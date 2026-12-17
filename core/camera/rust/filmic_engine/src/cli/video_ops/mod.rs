//! Video clip and raw-frame development CLI subcommand (`filmic video develop`).
//!
//! Supports two deterministic execution paths sharing [`VideoDevelopSession`]:
//! - Real container clips via `ffprobe` + `ffmpeg` streaming pipes (`p010le` for 10-bit Log/HLG10
//!   and `bgra` for 8-bit SDR -> graded `BGRA8` -> H.264/HEVC MP4 with BT.709/BT.2020 tags,
//!   `+faststart`, and optional audio passthrough).
//! - Hermetic raw-frame development (`--raw-bgra` / `--raw-p010` with `--width` & `--height`)
//!   exercising the full [`VideoDevelopSession`] pipeline without requiring external binaries.

mod cinema_log;
#[cfg(not(target_arch = "wasm32"))]
mod ffmpeg_pipe;

use std::{
    fs::{self, File},
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
};

use cinema_log::{CinemaLogPumpContext, VideoInputTransfer, pump_cinema_log_or_pq_p010_frames};
use clap::{Args, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use yuv_log::CinemaLogCurve;

use crate::{
    cli::{
        args::EmulsionOverrideArgs,
        dng_ops::load_custom_lut,
        emulsion::{DeferredCliOverrides, apply_emulsion_overrides_deferred},
        preset_ops::{resolve_preset_by_query, resolve_recipe},
        resolve_single_input_target,
    },
    color_science::SpectralGlassFilter,
    constants::{BYTES_PER_KIB, Stopwatch},
    native_video_bridge::develop_session::{
        NegativeTransfer, P010FramePlanes, VideoDevelopSession,
    },
    presets::{FilmStockId, with_scoped_custom_lut},
    recipe::{FilmRecipe, sanitize_recipe},
    video_pipeline::{
        ParsedVideoTrimRangeUs, VideoGradeTimelineEnvelope, parse_video_timeline_from_json,
        parse_video_trim_range_us,
    },
};

/// Default output file path for `filmic video develop`.
pub const DEFAULT_OUTPUT_VIDEO: &str = "output.mp4";
/// Default CRF quality factor for H.264 / HEVC output.
pub const DEFAULT_VIDEO_CRF: u8 = 18;
/// Maximum valid CRF value (`0..=51`).
pub const MAX_VIDEO_CRF: u8 = 51;

const BGRA_CHANNELS: usize = 4;
const P010_BYTES_PER_SAMPLE: usize = 2;
const P010_CHROMA_PAIR_BYTES: usize = 4;
pub(super) const DEFAULT_RAW_FPS: f64 = 24.0;
const DECIMAL_BASE: u64 = 10;

/// Video transfer / log profile selector (`--log-profile` / `--log-source`).
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VideoLogProfileArg {
    /// Detect automatically from container transfer/pixel format (or hlg10 for --raw-p010,
    /// sdr for --raw-bgra).
    #[default]
    #[value(name = "auto")]
    Auto,
    /// Display-referred 8-bit SDR (BGRA).
    #[value(name = "sdr")]
    Sdr,
    /// ITU-R BT.2100 10-bit HLG (P010, BT.2020).
    #[value(name = "hlg10", alias = "hlg")]
    Hlg10,
    /// Academy S-2016-001 10-bit `ACEScct` / AP1 (`P010`).
    #[value(
        name = "aces-cct",
        alias = "acescct",
        alias = "filmic-log",
        help = "Academy S-2016-001 10-bit ACEScct / AP1 (P010)."
    )]
    AcesCct,
    /// 10-bit Apple Log / BT.2020 (P010).
    #[value(name = "apple-log", alias = "applelog")]
    AppleLog,
    /// 10-bit Sony S-Log3 / BT.2020 (P010).
    #[value(name = "s-log3", alias = "slog3")]
    SLog3,
    /// 10-bit Fujifilm F-Log2 / BT.2020 (P010).
    #[value(name = "f-log2", alias = "flog2")]
    FLog2,
    /// 10-bit Panasonic V-Log / BT.2020 (P010).
    #[value(name = "v-log", alias = "vlog")]
    VLog,
    /// 10-bit ARRI `LogC3` (EI 800) / BT.2020 (P010).
    #[value(name = "arri-logc3", alias = "logc3")]
    ArriLogC3,
    /// 10-bit ARRI `LogC4` / ARRI Wide Gamut 4 (ALEXA 35, P010).
    #[value(name = "arri-logc4", alias = "logc4")]
    ArriLogC4,
    /// 10-bit RED `Log3G10` / `REDWideGamutRGB` (IPP2, P010).
    #[value(name = "red-log3g10", alias = "log3g10")]
    RedLog3G10,
    /// 10-bit `DaVinci` Intermediate / `DaVinci` Wide Gamut (P010).
    #[value(name = "davinci-intermediate", alias = "davinci", alias = "dwg")]
    DaVinciIntermediate,
    /// 10-bit `FilmLight` T-Log / E-Gamut (P010).
    #[value(name = "filmlight-tlog", alias = "t-log", alias = "tlog")]
    FilmLightTLog,
    /// ITU-R BT.2100 10-bit PQ (SMPTE ST-2084, BT.2020, 203 nits diffuse white, P010).
    #[value(name = "pq-st2084", alias = "pq", alias = "pq10", alias = "st2084")]
    PqSt2084,
}

impl VideoLogProfileArg {
    const fn explicit_input_transfer(self) -> Option<VideoInputTransfer> {
        match self {
            Self::Auto => None,
            Self::Sdr => Some(VideoInputTransfer::Native(NegativeTransfer::Sdr)),
            Self::Hlg10 => Some(VideoInputTransfer::Native(NegativeTransfer::Hlg10)),
            Self::AcesCct => Some(VideoInputTransfer::Native(NegativeTransfer::AcesCct)),
            Self::AppleLog => Some(VideoInputTransfer::Native(NegativeTransfer::AppleLog)),
            Self::SLog3 => Some(VideoInputTransfer::CinemaLog(CinemaLogCurve::SonySLog3)),
            Self::FLog2 => Some(VideoInputTransfer::CinemaLog(CinemaLogCurve::FujiFLog2)),
            Self::VLog => Some(VideoInputTransfer::CinemaLog(CinemaLogCurve::PanasonicVLog)),
            Self::ArriLogC3 => Some(VideoInputTransfer::CinemaLog(CinemaLogCurve::ArriLogC3)),
            Self::ArriLogC4 => Some(VideoInputTransfer::CinemaLog(CinemaLogCurve::ArriLogC4)),
            Self::RedLog3G10 => Some(VideoInputTransfer::CinemaLog(CinemaLogCurve::RedLog3G10)),
            Self::DaVinciIntermediate => Some(VideoInputTransfer::CinemaLog(
                CinemaLogCurve::DaVinciIntermediate,
            )),
            Self::FilmLightTLog => {
                Some(VideoInputTransfer::CinemaLog(CinemaLogCurve::FilmLightTLog))
            }
            Self::PqSt2084 => Some(VideoInputTransfer::PqSt2084),
        }
    }
}

/// Output video codec selector (`--codec`) for `ffmpeg` MP4 transcoding.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VideoCodecArg {
    /// H.264 / AVC (libx264).
    #[default]
    #[value(name = "h264", alias = "avc")]
    H264,
    /// H.265 / HEVC (libx265).
    #[value(name = "hevc", alias = "h265")]
    Hevc,
}

#[cfg(not(target_arch = "wasm32"))]
impl VideoCodecArg {
    pub(super) const fn ffmpeg_encoder(self) -> &'static str {
        match self {
            Self::H264 => "libx264",
            Self::Hevc => "libx265",
        }
    }
}

/// Subcommands under `filmic video`.
#[derive(Subcommand, Debug)]
pub enum VideoCommands {
    /// Develop a video clip (via ffmpeg/ffprobe) or raw BGRA/P010 frame stream through a film recipe
    Develop(Box<VideoDevelopArgs>),
}

/// Arguments for `filmic video develop`.
#[derive(Args, Debug, Clone)]
pub struct VideoDevelopArgs {
    /// Input video clip (.mp4, .mov, etc.) or raw frame stream (--raw-bgra / --raw-p010)
    #[arg(value_name = "INPUT")]
    pub input: Option<PathBuf>,
    /// Input file path via -i / --input
    #[arg(short = 'i', long = "input", value_name = "INPUT")]
    pub input_flag: Option<PathBuf>,
    /// Output MP4 clip or graded raw BGRA8 file path
    #[arg(short, long, default_value = DEFAULT_OUTPUT_VIDEO)]
    pub output: PathBuf,
    /// Built-in film stock preset (slug, code like CH-64 or TG-800T, or name)
    #[arg(short, long, conflicts_with = "recipe")]
    pub preset: Option<String>,
    /// Path to a .filmic recipe file
    #[arg(short, long)]
    pub recipe: Option<PathBuf>,
    /// Optional path to a custom .cube 3D LUT file
    #[arg(long = "lut", value_name = "PATH")]
    pub lut: Option<PathBuf>,
    /// Grading, emulsion, and darkroom overrides
    #[command(flatten)]
    pub emulsion: EmulsionOverrideArgs,
    /// Input log/transfer profile (auto, sdr, hlg10, aces-cct, apple-log, s-log3, f-log2, v-log, arri-logc3, arri-logc4, red-log3g10, davinci-intermediate, filmlight-tlog, pq-st2084)
    #[arg(
        long = "log-profile",
        alias = "log-source",
        value_enum,
        default_value_t = VideoLogProfileArg::Auto
    )]
    pub log_profile: VideoLogProfileArg,
    /// Output MP4 video codec (h264 or hevc)
    #[arg(long = "codec", value_enum, default_value_t = VideoCodecArg::H264)]
    pub codec: VideoCodecArg,
    /// Encoder CRF quality (0..=51, lower is higher quality)
    #[arg(long = "crf", default_value_t = DEFAULT_VIDEO_CRF)]
    pub crf: u8,
    /// Strip audio instead of copying the input audio track when transcoding MP4
    #[arg(long = "no-audio")]
    pub no_audio: bool,
    /// Treat input as tightly packed raw BGRA8 frames (writes graded BGRA8 frames)
    #[arg(long = "raw-bgra", conflicts_with = "raw_p010")]
    pub raw_bgra: bool,
    /// Treat input as tightly packed raw 10-bit P010 (Y + interleaved UV) frames
    #[arg(long = "raw-p010", conflicts_with = "raw_bgra")]
    pub raw_p010: bool,
    /// Frame width in pixels (required with --raw-bgra or --raw-p010)
    #[arg(long = "width")]
    pub width: Option<u32>,
    /// Frame height in pixels (required with --raw-bgra or --raw-p010)
    #[arg(long = "height")]
    pub height: Option<u32>,
    /// Optional maximum number of frames to process
    #[arg(long = "frames")]
    pub frames: Option<u64>,
    /// Optional non-destructive cut-in timestamp in milliseconds (overrides recipe JSON)
    #[arg(long = "trim-start-ms", value_name = "MS")]
    pub trim_start_ms: Option<u64>,
    /// Optional non-destructive cut-out timestamp in milliseconds (overrides recipe JSON)
    #[arg(long = "trim-end-ms", value_name = "MS")]
    pub trim_end_ms: Option<u64>,
    /// Optional playback speed multiplier (`0.25..=4.0`, preserves audio pitch via `tonband`)
    #[arg(long = "speed", value_name = "FACTOR")]
    pub speed: Option<f64>,
}

/// Structured JSON report emitted by `filmic video develop --json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CliVideoDevelopJsonReport {
    pub input: PathBuf,
    pub output: PathBuf,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub frames_processed: u64,
    pub mode: String,
    pub transfer: String,
    pub bytes_written: u64,
    pub elapsed_ms: f32,
}

pub(super) struct ResolvedVideoRecipe {
    pub(super) base_recipe: FilmRecipe,
    pub(super) stock_id: Option<FilmStockId>,
    pub(super) deferred: DeferredCliOverrides,
    pub(super) timeline: Option<VideoGradeTimelineEnvelope>,
    pub(super) trim_range: ParsedVideoTrimRangeUs,
}

pub(super) struct FramePumpSpec {
    pub(super) bgra_stride: usize,
    pub(super) bgra_bytes: usize,
    pub(super) in_frame_bytes: usize,
    pub(super) p010_layout: Option<(usize, usize, usize)>,
    pub(super) frame_limit: u64,
}

pub(super) fn build_frame_pump_spec(
    width: u32,
    height: u32,
    is_p010: bool,
    frame_limit: u64,
) -> Result<FramePumpSpec, String> {
    let bgra_stride = (width as usize)
        .checked_mul(BGRA_CHANNELS)
        .ok_or_else(|| format!("BGRA row stride overflow for width {width}"))?;
    let bgra_bytes = bgra_stride
        .checked_mul(height as usize)
        .ok_or_else(|| format!("BGRA frame byte size overflow for {width}x{height}"))?;
    if !is_p010 {
        return Ok(FramePumpSpec {
            bgra_stride,
            bgra_bytes,
            in_frame_bytes: bgra_bytes,
            p010_layout: None,
            frame_limit,
        });
    }
    let w = width as usize;
    let h = height as usize;
    let y_stride = w
        .checked_mul(P010_BYTES_PER_SAMPLE)
        .ok_or_else(|| format!("P010 luma stride overflow for width {width}"))?;
    let y_bytes = y_stride
        .checked_mul(h)
        .ok_or_else(|| format!("P010 luma plane overflow for {width}x{height}"))?;
    let uv_stride = w
        .div_ceil(2)
        .checked_mul(P010_CHROMA_PAIR_BYTES)
        .ok_or_else(|| format!("P010 chroma stride overflow for width {width}"))?;
    let uv_bytes = uv_stride
        .checked_mul(h.div_ceil(2))
        .ok_or_else(|| format!("P010 chroma plane overflow for {width}x{height}"))?;
    let in_frame_bytes = y_bytes
        .checked_add(uv_bytes)
        .ok_or_else(|| "P010 frame byte count overflow".to_string())?;
    Ok(FramePumpSpec {
        bgra_stride,
        bgra_bytes,
        in_frame_bytes,
        p010_layout: Some((y_stride, y_bytes, uv_stride)),
        frame_limit,
    })
}

pub(super) fn read_exact_or_eof(reader: &mut impl Read, buf: &mut [u8]) -> Result<bool, String> {
    let mut filled = 0_usize;
    while filled < buf.len() {
        let n = reader
            .read(&mut buf[filled..])
            .map_err(|err| format!("failed to read video frame bytes: {err}"))?;
        if n == 0 {
            if filled == 0 {
                return Ok(false);
            }
            return Err(format!(
                "truncated video frame: read {filled} of {} bytes",
                buf.len()
            ));
        }
        filled += n;
    }
    Ok(true)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FramePumpOutcome {
    pub(super) frames_processed: u64,
    pub(super) encoder_closed_early: bool,
}

pub(super) fn pump_video_frames(
    session: &mut VideoDevelopSession,
    reader: &mut impl Read,
    writer: &mut impl Write,
    spec: &FramePumpSpec,
) -> Result<FramePumpOutcome, String> {
    let mut in_buf = vec![0_u8; spec.in_frame_bytes];
    let mut out_bgra = vec![0_u8; spec.bgra_bytes];
    let mut frames_processed = 0_u64;
    let mut encoder_closed_early = false;
    while frames_processed < spec.frame_limit && read_exact_or_eof(reader, &mut in_buf)? {
        if let Some((y_stride, y_bytes, uv_stride)) = spec.p010_layout {
            let planes = P010FramePlanes {
                y: &in_buf[..y_bytes],
                y_stride,
                uv: &in_buf[y_bytes..],
                uv_stride,
            };
            session
                .develop_p010(&planes, &mut out_bgra, spec.bgra_stride, frames_processed)
                .map_err(|err| format!("frame {frames_processed} P010 develop failed: {err}"))?;
        } else {
            session
                .develop_bgra(
                    &in_buf,
                    spec.bgra_stride,
                    &mut out_bgra,
                    spec.bgra_stride,
                    frames_processed,
                )
                .map_err(|err| format!("frame {frames_processed} BGRA develop failed: {err}"))?;
        }
        match writer.write_all(&out_bgra) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::BrokenPipe && frames_processed > 0 => {
                // Encoder exited early (e.g. `-shortest` reached audio EOF at high playback speed);
                // caller validates `encoder.wait_with_output()` to distinguish clean EOF from failure.
                encoder_closed_early = true;
                break;
            }
            Err(err) => {
                return Err(format!(
                    "failed writing graded frame {frames_processed}: {err}"
                ));
            }
        }
        frames_processed += 1;
    }
    match writer.flush() {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::BrokenPipe && frames_processed > 0 => {
            encoder_closed_early = true;
        }
        Err(err) => {
            return Err(format!("failed flushing video output stream: {err}"));
        }
    }
    Ok(FramePumpOutcome {
        frames_processed,
        encoder_closed_early,
    })
}

pub(super) fn ensure_parent_dir(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "failed to create output directory '{}': {err}",
                parent.display()
            )
        })?;
    }
    Ok(())
}

fn finalize_recipe_in_transfer_space(
    base_recipe: &FilmRecipe,
    transfer: NegativeTransfer,
    glass_filter: Option<SpectralGlassFilter>,
) -> FilmRecipe {
    let mut recipe = match transfer {
        NegativeTransfer::Sdr => base_recipe.for_rgb_input(),
        NegativeTransfer::AcesCct | NegativeTransfer::Hlg10 | NegativeTransfer::AppleLog => {
            base_recipe.for_raw_input()
        }
    };
    if let Some(flt) = glass_filter {
        if flt == SpectralGlassFilter::DidymiumSodiumNotch {
            recipe.spectral_glass_filter = flt;
        } else {
            recipe.spectral_glass_filter = SpectralGlassFilter::None;
            flt.apply_to_recipe_matrix(&mut recipe);
        }
    }
    sanitize_recipe(recipe)
}

/// Applies deferred working-space optical overrides (`--glass-filter`) to `base_recipe` for
/// `transfer` (`Linear Rec.709` for [`NegativeTransfer::Sdr`] vs `Linear Rec.2020` for 10-bit
/// Log/HLG profiles), returning the sanitized [`FilmRecipe`] and its serialized JSON.
///
/// # Errors
///
/// Returns an error string if serializing the sanitized recipe to JSON fails.
pub fn finalize_video_recipe_for_transfer(
    base_recipe: &FilmRecipe,
    transfer: NegativeTransfer,
    glass_filter: Option<SpectralGlassFilter>,
) -> Result<(FilmRecipe, String), String> {
    let sanitized = finalize_recipe_in_transfer_space(base_recipe, transfer, glass_filter);
    let recipe_json = sanitized
        .to_json()
        .map_err(|err| format!("failed to serialize sanitized recipe: {err}"))?;
    Ok((sanitized, recipe_json))
}

pub(super) fn finalize_video_timeline_for_transfer(
    timeline: Option<&VideoGradeTimelineEnvelope>,
    transfer: NegativeTransfer,
    glass_filter: Option<SpectralGlassFilter>,
    total_frames_fallback: Option<u64>,
) -> Option<VideoGradeTimelineEnvelope> {
    let mut env = timeline?.clone();
    for keyframe in &mut env.video_grade_keyframes {
        keyframe.recipe =
            finalize_recipe_in_transfer_space(&keyframe.recipe, transfer, glass_filter);
    }
    if env.video_total_frames == 0
        && let Some(total) = total_frames_fallback.filter(|&count| count > 0)
    {
        env.video_total_frames = total;
    }
    Some(env)
}

fn resolve_video_recipe(args: &VideoDevelopArgs) -> Result<ResolvedVideoRecipe, String> {
    crate::cli::emulsion::reject_raw_develop_overrides_if_active(
        &args.emulsion.raw_develop,
        "video development (`filmic video develop`)",
    )?;
    let mut base_recipe = resolve_recipe(args.preset.as_deref(), args.recipe.as_deref())?;
    let stock_id = match args.preset.as_deref() {
        Some(query) => Some(resolve_preset_by_query(query)?.id),
        None => FilmStockId::from_name(&base_recipe.name),
    };
    let (mut timeline, recipe_trim) = match args.recipe.as_deref() {
        Some(recipe_path) => {
            let raw = fs::read_to_string(recipe_path).map_err(|err| {
                format!(
                    "failed to read recipe file '{}': {err}",
                    recipe_path.display()
                )
            })?;
            (
                parse_video_timeline_from_json(&raw),
                parse_video_trim_range_us(&raw),
            )
        }
        None => (None, ParsedVideoTrimRangeUs::default()),
    };
    let trim_range =
        recipe_trim.with_cli_overrides(args.trim_start_ms, args.trim_end_ms, args.speed)?;
    if let Some(ref mut env) = timeline {
        if args.trim_start_ms.is_some() {
            env.video_trim_start_ms = Some(trim_range.start_ms());
        }
        if args.trim_end_ms.is_some() {
            env.video_trim_end_ms = trim_range.end_ms();
        }
        if args.speed.is_some() {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "bounded playback speed [0.25, 4.0] fits cleanly in f32"
            )]
            let speed_f32 = trim_range.sanitized_speed() as f32;
            env.video_playback_speed = Some(speed_f32);
        }
    }
    let deferred = apply_emulsion_overrides_deferred(&mut base_recipe, &args.emulsion)?;
    if let Some((mist_profile, mist_strength)) = deferred.optical_mist {
        base_recipe = base_recipe.with_optical_mist(mist_profile, mist_strength);
    }
    if let Some(ref mut env) = timeline {
        for keyframe in &mut env.video_grade_keyframes {
            let kf_deferred =
                apply_emulsion_overrides_deferred(&mut keyframe.recipe, &args.emulsion)?;
            if let Some((mist_profile, mist_strength)) = kf_deferred.optical_mist {
                keyframe.recipe = keyframe
                    .recipe
                    .clone()
                    .with_optical_mist(mist_profile, mist_strength);
            }
        }
    }
    Ok(ResolvedVideoRecipe {
        base_recipe,
        stock_id,
        deferred,
        timeline,
        trim_range,
    })
}

fn resolve_raw_mode_params(
    args: &VideoDevelopArgs,
) -> Result<(u32, u32, VideoInputTransfer, &'static str), String> {
    let width = args
        .width
        .filter(|&w| w > 0)
        .ok_or_else(|| "raw video mode requires a positive --width".to_string())?;
    let height = args
        .height
        .filter(|&h| h > 0)
        .ok_or_else(|| "raw video mode requires a positive --height".to_string())?;
    if args.raw_bgra {
        let transfer = match args.log_profile.explicit_input_transfer() {
            None | Some(VideoInputTransfer::Native(NegativeTransfer::Sdr)) => {
                VideoInputTransfer::Native(NegativeTransfer::Sdr)
            }
            Some(other) => {
                return Err(format!(
                    "--raw-bgra only supports --log-profile auto|sdr, got {}",
                    other.label()
                ));
            }
        };
        Ok((width, height, transfer, "raw-bgra"))
    } else {
        let transfer = match args.log_profile.explicit_input_transfer() {
            None => VideoInputTransfer::Native(NegativeTransfer::Hlg10),
            Some(VideoInputTransfer::Native(NegativeTransfer::Sdr)) => {
                return Err(
                    "--raw-p010 requires a 10-bit log/PQ profile (auto, hlg10, aces-cct, apple-log, s-log3, f-log2, v-log, arri-logc3, arri-logc4, red-log3g10, davinci-intermediate, filmlight-tlog, or pq-st2084)"
                        .to_string(),
                );
            }
            Some(log_transfer) => log_transfer,
        };
        Ok((width, height, transfer, "raw-p010"))
    }
}

fn develop_raw_stream(
    input_path: &Path,
    args: &VideoDevelopArgs,
    resolved: &ResolvedVideoRecipe,
    stopwatch: &Stopwatch,
) -> Result<CliVideoDevelopJsonReport, String> {
    if args.trim_start_ms.is_some() || args.trim_end_ms.is_some() || args.speed.is_some() {
        return Err(
            "--trim-start-ms, --trim-end-ms, and --speed require container MP4 input (not --raw-bgra/--raw-p010)"
                .to_string(),
        );
    }
    let (width, height, transfer, mode) = resolve_raw_mode_params(args)?;
    let recipe_transfer = transfer.recipe_transfer();
    let (sanitized_recipe, recipe_json) = finalize_video_recipe_for_transfer(
        &resolved.base_recipe,
        recipe_transfer,
        resolved.deferred.glass_filter,
    )?;
    let mut spec = build_frame_pump_spec(width, height, args.raw_p010, u64::MAX)?;
    let meta = fs::metadata(input_path).map_err(|err| {
        format!(
            "failed to read input file '{}': {err}",
            input_path.display()
        )
    })?;
    let in_len = usize::try_from(meta.len()).map_err(|_| {
        format!(
            "input file '{}' exceeds addressable size",
            input_path.display()
        )
    })?;
    if in_len == 0 || !in_len.is_multiple_of(spec.in_frame_bytes) {
        return Err(format!(
            "raw input '{}' has {in_len} bytes, which is not a positive multiple of {}-byte frames",
            input_path.display(),
            spec.in_frame_bytes
        ));
    }
    let available_frames = u64::try_from(in_len / spec.in_frame_bytes).unwrap_or(0);
    spec.frame_limit = match args.frames {
        Some(0) => return Err("--frames must be at least 1".to_string()),
        Some(limit) => available_frames.min(limit),
        None => available_frames,
    };

    ensure_parent_dir(&args.output)?;
    let mut reader = BufReader::new(
        File::open(input_path)
            .map_err(|err| format!("failed to open '{}': {err}", input_path.display()))?,
    );
    let mut writer = BufWriter::new(
        File::create(&args.output)
            .map_err(|err| format!("failed to create '{}': {err}", args.output.display()))?,
    );
    let timeline = finalize_video_timeline_for_transfer(
        resolved.timeline.as_ref(),
        recipe_transfer,
        resolved.deferred.glass_filter,
        Some(spec.frame_limit),
    );
    let pump_outcome = match transfer {
        VideoInputTransfer::Native(native_transfer) => {
            let mut session = VideoDevelopSession::new_with_timeline(
                &recipe_json,
                resolved.stock_id.map(FilmStockId::id_str),
                native_transfer,
                width,
                height,
                timeline,
            )
            .map_err(|err| format!("failed to initialize video develop session: {err}"))?;
            pump_video_frames(&mut session, &mut reader, &mut writer, &spec)?
        }
        VideoInputTransfer::CinemaLog(_) | VideoInputTransfer::PqSt2084 => {
            let pump_ctx = CinemaLogPumpContext {
                transfer,
                base_recipe: &sanitized_recipe,
                stock_id: resolved.stock_id,
                timeline: timeline.as_ref(),
                dims: (width, height),
            };
            pump_cinema_log_or_pq_p010_frames(&pump_ctx, &mut reader, &mut writer, &spec)?
        }
    };
    let frames_processed = pump_outcome.frames_processed;
    let bytes_written = fs::metadata(&args.output)
        .map_err(|err| format!("failed to stat '{}': {err}", args.output.display()))?
        .len();
    Ok(CliVideoDevelopJsonReport {
        input: input_path.to_path_buf(),
        output: args.output.clone(),
        width,
        height,
        fps: DEFAULT_RAW_FPS,
        frames_processed,
        mode: mode.to_string(),
        transfer: transfer.label().to_string(),
        bytes_written,
        elapsed_ms: stopwatch.elapsed_ms(),
    })
}

/// Develops a video clip or raw `BGRA`/`P010` frame sequence and returns the structured report.
///
/// # Errors
///
/// Returns a descriptive error string on missing inputs, invalid flags/CRF/dimensions, malformed
/// raw frame files, or `ffmpeg`/`ffprobe` failures.
pub fn develop_video_clip(args: &VideoDevelopArgs) -> Result<CliVideoDevelopJsonReport, String> {
    if args.crf > MAX_VIDEO_CRF {
        return Err(format!(
            "--crf must be between 0 and {MAX_VIDEO_CRF}, got {}",
            args.crf
        ));
    }
    let input_path = resolve_single_input_target(
        args.input.clone(),
        args.input_flag.clone(),
        None,
        "video develop",
    )?;
    if !input_path.exists() {
        return Err(format!(
            "input video file '{}' does not exist",
            input_path.display()
        ));
    }
    let stopwatch = Stopwatch::start();
    let custom_lut = load_custom_lut(args.lut.as_deref())?;
    let resolved = resolve_video_recipe(args)?;

    with_scoped_custom_lut(custom_lut.as_ref(), || {
        if args.raw_bgra || args.raw_p010 {
            develop_raw_stream(&input_path, args, &resolved, &stopwatch)
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            {
                ffmpeg_pipe::develop_with_ffmpeg(&input_path, args, &resolved, &stopwatch)
            }
            #[cfg(target_arch = "wasm32")]
            {
                Err(format!(
                    "ffmpeg container video transcoding is unavailable on wasm32 (color space '{}'); pass --raw-bgra or --raw-p010",
                    resolved.base_recipe.color_space.canonical_label()
                ))
            }
        }
    })
}

/// CLI entrypoint for `filmic video develop`, printing either a JSON report or a human summary.
///
/// # Errors
///
/// Propagates errors from [`develop_video_clip`] or JSON serialization.
pub fn execute_video_develop(args: &VideoDevelopArgs, as_json: bool) -> Result<(), String> {
    let report = develop_video_clip(args)?;
    if as_json {
        let json = serde_json::to_string_pretty(&report)
            .map_err(|err| format!("JSON serialization failed: {err}"))?;
        println!("{json}");
    } else {
        let kib = u64::try_from(BYTES_PER_KIB).unwrap_or(1_024);
        let whole_kb = report.bytes_written / kib;
        let frac_kb = (report.bytes_written % kib) * DECIMAL_BASE / kib;
        eprintln!(
            "✓ Developed {} frame(s) ({}x{}, {}, {}) → {} ({whole_kb}.{frac_kb} KB, {:.1} ms)",
            report.frames_processed,
            report.width,
            report.height,
            report.mode,
            report.transfer,
            report.output.display(),
            report.elapsed_ms,
        );
    }
    Ok(())
}
