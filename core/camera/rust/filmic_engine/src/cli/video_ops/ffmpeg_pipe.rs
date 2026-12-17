//! Streaming `ffprobe` + `ffmpeg` container video decode/encode pipe for `filmic video develop`.

use std::{
    fs::{self, File, OpenOptions},
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};

use serde::Deserialize;

use super::{
    CliVideoDevelopJsonReport, DEFAULT_RAW_FPS, ResolvedVideoRecipe, VideoDevelopArgs,
    build_frame_pump_spec,
    cinema_log::{CinemaLogPumpContext, VideoInputTransfer, pump_cinema_log_or_pq_p010_frames},
    ensure_parent_dir, finalize_video_recipe_for_transfer, finalize_video_timeline_for_transfer,
    pump_video_frames,
};
use crate::{
    color_science::OutputColorSpace,
    constants::Stopwatch,
    native_video_bridge::develop_session::{NegativeTransfer, VideoDevelopSession},
    presets::FilmStockId,
    video_pipeline::{OfflineStretchConfig, OfflineStretchSession, ParsedVideoTrimRangeUs},
};

const MILLIS_PER_SECOND_F64: f64 = 1_000.0;
const MICROS_PER_MILLI_U64: u64 = 1_000;
const MICROS_PER_SECOND_F64: f64 = 1_000_000.0;
const DEFAULT_RETIMED_AUDIO_BITRATE: &str = "192k";
const DEFAULT_AUDIO_SAMPLE_RATE_HZ: u32 = 48_000;
const MIN_AUDIO_SAMPLE_RATE_HZ: u32 = 8_000;
const MAX_AUDIO_SAMPLE_RATE_HZ: u32 = 192_000;
const DEFAULT_AUDIO_CHANNELS: u32 = 2;
const MIN_AUDIO_CHANNELS: u32 = 1;
const MAX_AUDIO_CHANNELS: u32 = 8;
const AUDIO_STREAM_CHUNK_FRAMES: usize = 16_384;
const BYTES_PER_F32: usize = 4;
const MIN_EXPECTED_TRIM_FRAMES: u64 = 1;

static NEXT_TEMP_AUDIO_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Deserialize)]
struct FfprobeOutput {
    #[serde(default)]
    streams: Vec<FfprobeStream>,
    #[serde(default)]
    format: Option<FfprobeFormat>,
}

#[derive(Deserialize)]
struct FfprobeFormat {
    duration: Option<String>,
}

#[derive(Deserialize)]
struct FfprobeStream {
    codec_type: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    pix_fmt: Option<String>,
    color_transfer: Option<String>,
    nb_frames: Option<String>,
    duration: Option<String>,
    sample_rate: Option<String>,
    channels: Option<u32>,
}

struct ProbedVideoStream {
    width: u32,
    height: u32,
    fps: f64,
    nb_frames: Option<u64>,
    duration_ms: Option<u64>,
    video_stream_duration_ms: Option<u64>,
    pix_fmt: String,
    color_transfer: String,
    has_audio: bool,
    audio_sample_rate_hz: u32,
    audio_channels: u32,
}

struct TempRetimedAudioFile {
    path: PathBuf,
    sample_rate_hz: u32,
    channels: u32,
}

impl Drop for TempRetimedAudioFile {
    fn drop(&mut self) {
        if let Err(err) = fs::remove_file(&self.path)
            && err.kind() != std::io::ErrorKind::NotFound
        {
            log::debug!(
                "failed removing temporary retimed audio '{}': {err}",
                self.path.display()
            );
        }
    }
}

fn parse_duration_ms(raw: &str) -> Option<u64> {
    let seconds = parse_f64_component(raw.trim())?;
    if !seconds.is_finite() || seconds <= 0.0 {
        return None;
    }
    let ms = (seconds * MILLIS_PER_SECOND_F64).round();
    if !ms.is_finite() || ms < 1.0 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "positive finite video duration in milliseconds fits cleanly in u64"
    )]
    Some(ms as u64)
}

fn parse_f64_component(raw: &str) -> Option<f64> {
    match raw.parse::<f64>() {
        Ok(v) => Some(v),
        Err(err) => {
            log::debug!("ignoring unparsable ffprobe frame-rate component {raw:?}: {err}");
            None
        }
    }
}

fn parse_frame_rate(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if let Some((num_s, den_s)) = trimmed.split_once('/') {
        let num = parse_f64_component(num_s)?;
        let den = parse_f64_component(den_s)?;
        if num.is_finite() && den.is_finite() && num > 0.0 && den > 0.0 {
            return Some(num / den);
        }
        return None;
    }
    let fps = parse_f64_component(trimmed)?;
    (fps.is_finite() && fps > 0.0).then_some(fps)
}

fn probe_audio_params(streams: &[FfprobeStream]) -> (bool, u32, u32) {
    let audio_stream = streams
        .iter()
        .find(|s| s.codec_type.as_deref() == Some("audio"));
    let sample_rate_hz = audio_stream
        .and_then(|s| s.sample_rate.as_deref())
        .and_then(|raw| match raw.trim().parse::<u32>() {
            Ok(sr) if sr > 0 => Some(sr),
            Ok(_) => None,
            Err(err) => {
                log::debug!("ignoring unparsable ffprobe audio sample_rate {raw:?}: {err}");
                None
            }
        })
        .unwrap_or(DEFAULT_AUDIO_SAMPLE_RATE_HZ)
        .clamp(MIN_AUDIO_SAMPLE_RATE_HZ, MAX_AUDIO_SAMPLE_RATE_HZ);
    let channels = audio_stream
        .and_then(|s| s.channels)
        .filter(|&ch| ch > 0)
        .unwrap_or(DEFAULT_AUDIO_CHANNELS)
        .clamp(MIN_AUDIO_CHANNELS, MAX_AUDIO_CHANNELS);
    (audio_stream.is_some(), sample_rate_hz, channels)
}

fn probe_video_stream(input_path: &Path) -> Result<ProbedVideoStream, String> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration:stream=codec_type,width,height,avg_frame_rate,r_frame_rate,pix_fmt,color_transfer,nb_frames,duration,sample_rate,channels",
            "-of",
            "json",
        ])
        .arg(input_path)
        .output()
        .map_err(|err| {
            format!(
                "failed to invoke `ffprobe` (install ffmpeg/ffprobe or use --raw-bgra/--raw-p010): {err}"
            )
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "ffprobe failed for '{}': {}",
            input_path.display(),
            stderr.trim()
        ));
    }
    let parsed: FfprobeOutput = serde_json::from_slice(&output.stdout)
        .map_err(|err| format!("failed to parse ffprobe JSON: {err}"))?;
    let format_duration_ms = parsed
        .format
        .as_ref()
        .and_then(|fmt| fmt.duration.as_deref())
        .and_then(parse_duration_ms);
    let (has_audio, audio_sample_rate_hz, audio_channels) = probe_audio_params(&parsed.streams);
    let video = parsed
        .streams
        .into_iter()
        .find(|s| s.codec_type.as_deref() == Some("video"))
        .ok_or_else(|| format!("no video stream found in '{}'", input_path.display()))?;
    let width = video.width.filter(|&w| w > 0).ok_or_else(|| {
        format!(
            "ffprobe reported invalid width for '{}'",
            input_path.display()
        )
    })?;
    let height = video.height.filter(|&h| h > 0).ok_or_else(|| {
        format!(
            "ffprobe reported invalid height for '{}'",
            input_path.display()
        )
    })?;
    let fps = video
        .avg_frame_rate
        .as_deref()
        .and_then(parse_frame_rate)
        .or_else(|| video.r_frame_rate.as_deref().and_then(parse_frame_rate))
        .unwrap_or(DEFAULT_RAW_FPS);
    let nb_frames = video
        .nb_frames
        .as_deref()
        .and_then(|raw| match raw.trim().parse::<u64>() {
            Ok(count) if count > 0 => Some(count),
            Ok(_) | Err(_) => None,
        });
    let derived_video_duration_ms = nb_frames.and_then(|count| {
        #[expect(
            clippy::cast_precision_loss,
            reason = "frame counts fit within f64 mantissa precision"
        )]
        let ms = ((count as f64) / fps * MILLIS_PER_SECOND_F64).round();
        if ms.is_finite() && ms >= 1.0 {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "positive finite derived video duration fits in u64"
            )]
            Some(ms as u64)
        } else {
            None
        }
    });
    let video_stream_duration_ms = video
        .duration
        .as_deref()
        .and_then(parse_duration_ms)
        .or(derived_video_duration_ms);
    let duration_ms = video_stream_duration_ms.or(format_duration_ms);
    Ok(ProbedVideoStream {
        width,
        height,
        fps,
        nb_frames,
        duration_ms,
        video_stream_duration_ms,
        pix_fmt: video.pix_fmt.unwrap_or_default(),
        color_transfer: video.color_transfer.unwrap_or_default(),
        has_audio,
        audio_sample_rate_hz,
        audio_channels,
    })
}

fn write_f32le_samples(writer: &mut BufWriter<File>, samples: &[f32]) -> Result<(), String> {
    for &s in samples {
        writer
            .write_all(&s.to_le_bytes())
            .map_err(|err| format!("failed writing retimed PCM audio: {err}"))?;
    }
    Ok(())
}

fn resolve_audio_decode_duration_secs(
    trim_range: ParsedVideoTrimRangeUs,
    video_stream_duration_ms: Option<u64>,
    max_frames: Option<u64>,
    source_fps: f64,
) -> Option<f64> {
    let start_us = trim_range.start_us.max(0);
    let trim_secs = trim_range.end_us.map(|end_us| {
        let span_us = end_us.saturating_sub(start_us).max(1);
        #[expect(
            clippy::cast_precision_loss,
            reason = "trim span in microseconds fits cleanly within f64 precision"
        )]
        let secs = (span_us as f64) / MICROS_PER_SECOND_F64;
        secs
    });
    let video_stream_secs = video_stream_duration_ms.map(|dur_ms| {
        let dur_us = i64::try_from(dur_ms.saturating_mul(MICROS_PER_MILLI_U64)).unwrap_or(i64::MAX);
        let remaining_us = dur_us.saturating_sub(start_us).max(1);
        #[expect(
            clippy::cast_precision_loss,
            reason = "video stream span in microseconds fits cleanly within f64 precision"
        )]
        let secs = (remaining_us as f64) / MICROS_PER_SECOND_F64;
        secs
    });
    let frame_cap_secs = max_frames.and_then(|limit| {
        if source_fps.is_finite() && source_fps > 0.0 {
            #[expect(
                clippy::cast_precision_loss,
                reason = "frame count cap fits cleanly within f64 mantissa precision"
            )]
            let secs = (limit as f64) / source_fps;
            Some(secs)
        } else {
            None
        }
    });
    [trim_secs, video_stream_secs, frame_cap_secs]
        .into_iter()
        .flatten()
        .reduce(f64::min)
}

fn spawn_audio_f32le_decoder(
    input_path: &Path,
    sample_rate_hz: u32,
    channels: u32,
    trim_range: ParsedVideoTrimRangeUs,
    max_decode_secs: Option<f64>,
) -> Result<Child, String> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error"]);
    if trim_range.start_us > 0 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "trim start in microseconds fits cleanly within f64 precision"
        )]
        let start_secs = (trim_range.start_us as f64) / MICROS_PER_SECOND_F64;
        cmd.args(["-ss", &format!("{start_secs:.6}")]);
    }
    cmd.arg("-i").arg(input_path);
    if let Some(dur_secs) = max_decode_secs {
        cmd.args(["-t", &format!("{dur_secs:.6}")]);
    }
    cmd.args([
        "-map",
        "0:a:0",
        "-vn",
        "-f",
        "f32le",
        "-acodec",
        "pcm_f32le",
        "-ar",
        &sample_rate_hz.to_string(),
        "-ac",
        &channels.to_string(),
        "pipe:1",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .map_err(|err| format!("failed spawning ffmpeg audio decoder: {err}"))
}

/// Decodes the trimmed audio stream via `ffmpeg` as `pcm_f32le` and streams it through `tonband`'s
/// stateful zero-seam [`OfflineStretchSession`] (3-band `MultiResHpss` + zero-phase PGHI) into an
/// auto-deleted temporary file so CLI exports share the exact same audio DSP `SSoT` as Android/Web.
fn retime_audio_with_tonband(
    input_path: &Path,
    probed: &ProbedVideoStream,
    trim_range: ParsedVideoTrimRangeUs,
    max_frames: Option<u64>,
) -> Result<Option<TempRetimedAudioFile>, String> {
    let sr = probed.audio_sample_rate_hz;
    let ch = probed.audio_channels;
    let ch_usize = ch as usize;
    let frame_bytes = ch_usize * BYTES_PER_F32;
    let mut session = OfflineStretchSession::new(
        sr,
        ch_usize,
        trim_range.sanitized_speed(),
        OfflineStretchConfig::default(),
    )
    .map_err(|err| format!("failed initializing tonband audio stretch session: {err}"))?;

    let max_decode_secs = resolve_audio_decode_duration_secs(
        trim_range,
        probed.video_stream_duration_ms,
        max_frames,
        probed.fps,
    );
    let mut dec = spawn_audio_f32le_decoder(input_path, sr, ch, trim_range, max_decode_secs)?;
    let mut stdout = dec
        .stdout
        .take()
        .ok_or_else(|| "ffmpeg audio decoder stdout unavailable".to_string())?;

    let seq = NEXT_TEMP_AUDIO_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp_path = std::env::temp_dir().join(format!(
        "filmic_tonband_audio_{}_{seq}.f32le",
        std::process::id()
    ));
    let out_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp_path)
        .map_err(|err| {
            format!(
                "failed creating temp retimed audio '{}': {err}",
                temp_path.display()
            )
        })?;
    let temp = TempRetimedAudioFile {
        path: temp_path,
        sample_rate_hz: sr,
        channels: ch,
    };
    let mut writer = BufWriter::new(out_file);
    let mut read_buf = vec![0_u8; AUDIO_STREAM_CHUNK_FRAMES * frame_bytes];
    let mut carry = Vec::<u8>::with_capacity(frame_bytes);
    let mut pcm_f32 = Vec::<f32>::with_capacity(AUDIO_STREAM_CHUNK_FRAMES * ch_usize);
    let mut total_out_samples = 0_usize;

    loop {
        let n = stdout
            .read(&mut read_buf)
            .map_err(|err| format!("failed reading decoded PCM audio: {err}"))?;
        if n == 0 {
            break;
        }
        carry.extend_from_slice(&read_buf[..n]);
        let aligned_bytes = (carry.len() / frame_bytes) * frame_bytes;
        if aligned_bytes > 0 {
            pcm_f32.clear();
            for chunk in carry[..aligned_bytes].as_chunks::<BYTES_PER_F32>().0 {
                pcm_f32.push(f32::from_le_bytes(*chunk));
            }
            carry.drain(..aligned_bytes);
            let stretched = session
                .push_f32(&pcm_f32)
                .map_err(|err| format!("tonband audio stretch failed: {err}"))?;
            total_out_samples += stretched.len();
            write_f32le_samples(&mut writer, &stretched)?;
        }
    }
    let tail = session.flush_f32();
    total_out_samples += tail.len();
    write_f32le_samples(&mut writer, &tail)?;
    writer
        .flush()
        .map_err(|err| format!("failed flushing retimed PCM audio: {err}"))?;
    drop(writer);
    drop(stdout);

    let status_out = dec
        .wait_with_output()
        .map_err(|err| format!("failed awaiting ffmpeg audio decoder: {err}"))?;
    if !status_out.status.success() {
        let stderr = String::from_utf8_lossy(&status_out.stderr);
        return Err(format!("ffmpeg audio decoder failed: {}", stderr.trim()));
    }
    if total_out_samples == 0 {
        return Ok(None);
    }
    Ok(Some(temp))
}

fn resolve_transfer(args: &VideoDevelopArgs, probed: &ProbedVideoStream) -> VideoInputTransfer {
    if let Some(explicit) = args.log_profile.explicit_input_transfer() {
        return explicit;
    }
    let trc = probed.color_transfer.to_ascii_lowercase();
    let fmt = probed.pix_fmt.to_ascii_lowercase();
    if trc.contains("smpte2084") {
        VideoInputTransfer::PqSt2084
    } else if trc.contains("arib-std-b67") || fmt.contains("10le") || fmt.contains("p010") {
        VideoInputTransfer::Native(NegativeTransfer::Hlg10)
    } else {
        VideoInputTransfer::Native(NegativeTransfer::Sdr)
    }
}

fn configure_encoder_audio(
    cmd: &mut Command,
    input_path: &Path,
    include_audio: bool,
    trim_range: ParsedVideoTrimRangeUs,
    retimed_audio: Option<&TempRetimedAudioFile>,
) {
    if let Some(ra) = retimed_audio {
        cmd.args([
            "-f",
            "f32le",
            "-ar",
            &ra.sample_rate_hz.to_string(),
            "-ac",
            &ra.channels.to_string(),
            "-i",
        ])
        .arg(&ra.path)
        .args([
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-c:a",
            "aac",
            "-b:a",
            DEFAULT_RETIMED_AUDIO_BITRATE,
        ]);
    } else if include_audio && !trim_range.has_custom_speed() {
        cmd.arg("-i")
            .arg(input_path)
            .args(["-map", "0:v:0", "-map", "1:a:0?"]);
        if let Some(audio_filter) = trim_range.build_ffmpeg_audio_filter() {
            cmd.args([
                "-af",
                &audio_filter,
                "-c:a",
                "aac",
                "-b:a",
                DEFAULT_RETIMED_AUDIO_BITRATE,
                "-shortest",
            ]);
        } else {
            cmd.args(["-c:a", "copy", "-shortest"]);
        }
    } else {
        cmd.args(["-map", "0:v:0", "-an"]);
    }
}

fn spawn_encoder(
    input_path: &Path,
    args: &VideoDevelopArgs,
    probed: &ProbedVideoStream,
    target_space: OutputColorSpace,
    trim_range: ParsedVideoTrimRangeUs,
    retimed_audio: Option<&TempRetimedAudioFile>,
) -> Result<Child, String> {
    let size_arg = format!("{}x{}", probed.width, probed.height);
    let has_custom_speed = trim_range.has_custom_speed();
    let input_pipe_fps = if has_custom_speed {
        probed.fps * trim_range.sanitized_speed()
    } else {
        probed.fps
    };
    let input_fps_arg = format!("{input_pipe_fps:.6}");
    let output_fps_arg = format!("{:.6}", probed.fps);
    let crf_arg = args.crf.to_string();
    let (colorspace, primaries, trc) = match target_space {
        OutputColorSpace::Srgb => ("bt709", "bt709", "bt709"),
        OutputColorSpace::DisplayP3 => ("bt2020nc", "bt2020", "bt709"),
    };

    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "bgra",
        "-s",
        &size_arg,
        "-r",
        &input_fps_arg,
        "-i",
        "pipe:0",
    ]);
    configure_encoder_audio(
        &mut cmd,
        input_path,
        !args.no_audio && probed.has_audio,
        trim_range,
        retimed_audio,
    );
    if has_custom_speed {
        cmd.args(["-r", &output_fps_arg]);
    }
    if args.emulsion.strip_metadata {
        cmd.args([
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
            "-fflags",
            "+bitexact",
        ]);
    }
    cmd.args([
        "-c:v",
        args.codec.ffmpeg_encoder(),
        "-crf",
        &crf_arg,
        "-pix_fmt",
        "yuv420p",
        "-colorspace",
        colorspace,
        "-color_primaries",
        primaries,
        "-color_trc",
        trc,
        "-movflags",
        "+faststart",
    ])
    .arg(&args.output)
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());

    cmd.spawn()
        .map_err(|err| format!("failed to spawn ffmpeg encoder: {err}"))
}

fn scrub_encoded_video_in_place(output: &Path) -> Result<(), String> {
    let scrub_res = (|| -> Result<(), String> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(output)
            .map_err(|err| {
                format!(
                    "failed reopening '{}' for metadata scrub: {err}",
                    output.display()
                )
            })?;
        img_meta::scrub_video_stream_in_place(&mut file).map_err(|err| err.to_string())?;
        file.sync_data()
            .map_err(|err| format!("failed flushing scrubbed video: {err}"))
    })();
    if let Err(err) = scrub_res {
        if let Err(rm_err) = fs::remove_file(output)
            && rm_err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(format!(
                "video metadata scrub failed: {err} (cleanup of '{}' also failed: {rm_err})",
                output.display()
            ));
        }
        return Err(format!("video metadata scrub failed: {err}"));
    }
    Ok(())
}

fn spawn_rawvideo_decoder(
    input_path: &Path,
    decode_pix_fmt: &str,
    trim_range: ParsedVideoTrimRangeUs,
) -> Result<Child, String> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(input_path);
    if trim_range.start_us > 0 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "trim start timestamp in microseconds stays exact to sub-millisecond in f64"
        )]
        let start_s = (trim_range.start_us as f64) / MICROS_PER_SECOND_F64;
        cmd.args(["-ss", &format!("{start_s:.6}")]);
    }
    if let Some(end_us) = trim_range.end_us {
        let span_us = end_us.saturating_sub(trim_range.start_us.max(0)).max(1);
        #[expect(
            clippy::cast_precision_loss,
            reason = "trim duration in microseconds stays exact to sub-millisecond in f64"
        )]
        let duration_secs = (span_us as f64) / MICROS_PER_SECOND_F64;
        cmd.args(["-t", &format!("{duration_secs:.6}")]);
    }
    cmd.args([
        "-map",
        "0:v:0",
        "-f",
        "rawvideo",
        "-pix_fmt",
        decode_pix_fmt,
        "pipe:1",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .map_err(|err| format!("failed to spawn ffmpeg decoder: {err}"))
}

fn estimate_trimmed_frame_count(
    trim_range: ParsedVideoTrimRangeUs,
    probed: &ProbedVideoStream,
) -> Option<u64> {
    if !trim_range.has_trim() {
        return None;
    }
    let span_ms = trim_range.span_ms(probed.duration_ms)?;
    #[expect(
        clippy::cast_precision_loss,
        reason = "video clip duration in milliseconds fits cleanly within f64 mantissa"
    )]
    let est = ((span_ms as f64) * probed.fps / MILLIS_PER_SECOND_F64).round();
    if !est.is_finite() || est < 1.0 {
        return Some(MIN_EXPECTED_TRIM_FRAMES);
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "positive finite estimated frame count fits cleanly in u64"
    )]
    Some((est as u64).max(MIN_EXPECTED_TRIM_FRAMES))
}

struct FfmpegStreamSpec<'a> {
    transfer: VideoInputTransfer,
    recipe: &'a crate::recipe::FilmRecipe,
    recipe_json: &'a str,
    stock_id: Option<FilmStockId>,
    timeline: Option<crate::video_pipeline::VideoGradeTimelineEnvelope>,
    dims: (u32, u32),
}

fn stream_ffmpeg_frames(
    stream: FfmpegStreamSpec<'_>,
    reader: &mut impl Read,
    writer: &mut impl Write,
    spec: &super::FramePumpSpec,
) -> Result<super::FramePumpOutcome, String> {
    match stream.transfer {
        VideoInputTransfer::Native(native) => {
            let mut session = VideoDevelopSession::new_with_timeline(
                stream.recipe_json,
                stream.stock_id.map(FilmStockId::id_str),
                native,
                stream.dims.0,
                stream.dims.1,
                stream.timeline,
            )
            .map_err(|err| format!("failed to initialize video develop session: {err}"))?;
            pump_video_frames(&mut session, reader, writer, spec)
        }
        VideoInputTransfer::CinemaLog(_) | VideoInputTransfer::PqSt2084 => {
            let ctx = CinemaLogPumpContext {
                transfer: stream.transfer,
                base_recipe: stream.recipe,
                stock_id: stream.stock_id,
                timeline: stream.timeline.as_ref(),
                dims: stream.dims,
            };
            pump_cinema_log_or_pq_p010_frames(&ctx, reader, writer, spec)
        }
    }
}

fn prepare_trimmed_timeline(
    resolved: &ResolvedVideoRecipe,
    recipe_transfer: NegativeTransfer,
    probed: &ProbedVideoStream,
    trim_range: ParsedVideoTrimRangeUs,
    max_frames: Option<u64>,
) -> Option<crate::video_pipeline::VideoGradeTimelineEnvelope> {
    let expected_trimmed_frames = estimate_trimmed_frame_count(trim_range, probed);
    let total_frames_hint = max_frames.or(expected_trimmed_frames).or(probed.nb_frames);
    let mut timeline = finalize_video_timeline_for_transfer(
        resolved.timeline.as_ref(),
        recipe_transfer,
        resolved.deferred.glass_filter,
        total_frames_hint,
    );
    if let Some(ref mut env) = timeline {
        if env.video_source_duration_ms.is_none() {
            env.video_source_duration_ms = probed.duration_ms;
        }
        if trim_range.has_trim()
            && let Some(trimmed_count) = max_frames.or(expected_trimmed_frames)
        {
            env.video_total_frames = trimmed_count;
            env.video_trim_start_ms = Some(trim_range.start_ms());
            env.video_trim_end_ms = trim_range.end_ms();
        }
    }
    timeline
}

fn validate_ffmpeg_outputs(
    input_path: &Path,
    require_decoder_ok: bool,
    enc_out: &std::process::Output,
    dec_out: &std::process::Output,
    frames_processed: u64,
) -> Result<(), String> {
    if !enc_out.status.success() {
        let stderr = String::from_utf8_lossy(&enc_out.stderr);
        return Err(format!("ffmpeg encoder failed: {}", stderr.trim()));
    }
    if require_decoder_ok && !dec_out.status.success() {
        let stderr = String::from_utf8_lossy(&dec_out.stderr);
        return Err(format!("ffmpeg decoder failed: {}", stderr.trim()));
    }
    if frames_processed == 0 {
        return Err(format!(
            "no video frames decoded from '{}'",
            input_path.display()
        ));
    }
    Ok(())
}

pub(super) fn develop_with_ffmpeg(
    input_path: &Path,
    args: &VideoDevelopArgs,
    resolved: &ResolvedVideoRecipe,
    stopwatch: &Stopwatch,
) -> Result<CliVideoDevelopJsonReport, String> {
    if let Some(0) = args.frames {
        return Err("--frames must be at least 1".to_string());
    }
    let probed = probe_video_stream(input_path)?;
    let transfer = resolve_transfer(args, &probed);
    let recipe_transfer = transfer.recipe_transfer();
    let (sanitized_recipe, recipe_json) = finalize_video_recipe_for_transfer(
        &resolved.base_recipe,
        recipe_transfer,
        resolved.deferred.glass_filter,
    )?;
    let target_space = sanitized_recipe.color_space;
    let decode_p010 = transfer.is_p010();
    let decode_pix_fmt = if decode_p010 { "p010le" } else { "bgra" };
    let spec = build_frame_pump_spec(
        probed.width,
        probed.height,
        decode_p010,
        args.frames.unwrap_or(u64::MAX),
    )?;

    let trim_range = match probed.duration_ms {
        Some(dur_ms) => resolved.trim_range.clamped_to_source_duration_ms(dur_ms)?,
        None => resolved.trim_range,
    };

    ensure_parent_dir(&args.output)?;
    let timeline =
        prepare_trimmed_timeline(resolved, recipe_transfer, &probed, trim_range, args.frames);
    let retimed_audio = if !args.no_audio && probed.has_audio && trim_range.has_custom_speed() {
        retime_audio_with_tonband(input_path, &probed, trim_range, args.frames)?
    } else {
        None
    };
    let mut decoder = spawn_rawvideo_decoder(input_path, decode_pix_fmt, trim_range)?;
    let mut encoder = spawn_encoder(
        input_path,
        args,
        &probed,
        target_space,
        trim_range,
        retimed_audio.as_ref(),
    )?;
    let dec_stdout = decoder
        .stdout
        .take()
        .ok_or_else(|| "ffmpeg decoder stdout unavailable".to_string())?;
    let enc_stdin = encoder
        .stdin
        .take()
        .ok_or_else(|| "ffmpeg encoder stdin unavailable".to_string())?;

    let mut reader = BufReader::new(dec_stdout);
    let mut writer = BufWriter::new(enc_stdin);
    let stream_res = stream_ffmpeg_frames(
        FfmpegStreamSpec {
            transfer,
            recipe: &sanitized_recipe,
            recipe_json: &recipe_json,
            stock_id: resolved.stock_id,
            timeline,
            dims: (probed.width, probed.height),
        },
        &mut reader,
        &mut writer,
        &spec,
    );
    drop(writer);
    drop(reader);

    let (enc_out, dec_out) = (
        encoder
            .wait_with_output()
            .map_err(|err| format!("failed awaiting ffmpeg encoder: {err}"))?,
        decoder
            .wait_with_output()
            .map_err(|err| format!("failed awaiting ffmpeg decoder: {err}"))?,
    );
    let pump = stream_res?;
    validate_ffmpeg_outputs(
        input_path,
        args.frames.is_none() && !pump.encoder_closed_early,
        &enc_out,
        &dec_out,
        pump.frames_processed,
    )?;

    if args.emulsion.strip_metadata {
        scrub_encoded_video_in_place(&args.output)?;
    }

    let bytes_written = fs::metadata(&args.output)
        .map_err(|err| format!("failed to stat '{}': {err}", args.output.display()))?
        .len();
    Ok(CliVideoDevelopJsonReport {
        input: input_path.to_path_buf(),
        output: args.output.clone(),
        width: probed.width,
        height: probed.height,
        fps: probed.fps,
        frames_processed: pump.frames_processed,
        mode: "ffmpeg-mp4".to_string(),
        transfer: transfer.label().to_string(),
        bytes_written,
        elapsed_ms: stopwatch.elapsed_ms(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_decode_duration_caps_to_tightest_of_trim_video_stream_and_frame_limit() {
        let untrimmed = ParsedVideoTrimRangeUs::default();
        assert_eq!(
            resolve_audio_decode_duration_secs(untrimmed, Some(2_000), None, 24.0),
            Some(2.0)
        );
        assert_eq!(
            resolve_audio_decode_duration_secs(untrimmed, Some(2_000), Some(12), 24.0),
            Some(0.5)
        );
        let start_only = ParsedVideoTrimRangeUs {
            start_us: 500_000,
            end_us: None,
            playback_speed: 2.0,
        };
        assert_eq!(
            resolve_audio_decode_duration_secs(start_only, Some(2_000), None, 24.0),
            Some(1.5)
        );
        let trimmed = ParsedVideoTrimRangeUs {
            start_us: 500_000,
            end_us: 1_250_000.into(),
            playback_speed: 2.0,
        };
        assert_eq!(
            resolve_audio_decode_duration_secs(trimmed, Some(2_000), None, 24.0),
            Some(0.75)
        );
        assert_eq!(
            resolve_audio_decode_duration_secs(untrimmed, None, None, 24.0),
            None
        );
    }
}
