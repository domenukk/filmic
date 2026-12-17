//! `#[wasm_bindgen]` browser bindings for `tonband` audio time-stretching, shared Rust video frame
//! grading, trim/speed timeline parsing, BMP thumbnail encoding, ISO BMFF Log transfer probing, and
//! fast-start H.264/AAC `.mp4` muxing (`img_meta::Mp4Muxer`).

use img_meta::{Mp4AudioTrackConfig, Mp4Muxer, Mp4OpusTrackConfig, Mp4VideoTrackConfig};
use wasm_bindgen::prelude::*;

use super::plan::{
    detect_mp4_log_transfer_wire, encode_rgba8_to_bmp, grade_video_rgba_frame,
    resample_interleaved_f32, serialize_video_trim_range_json,
};
use crate::video_pipeline::{
    OfflineStretchConfig, OfflineStretchSession, time_stretch_interleaved_f32,
};

/// Stateful, zero-seam streaming browser audio time-stretcher backed by `tonband`'s
/// [`OfflineStretchSession`] (eliminates chunk-boundary reflection-padding and crossfade seams).
#[wasm_bindgen(js_name = AudioStretchSession)]
#[derive(Debug)]
pub struct WasmAudioStretchSession {
    inner: OfflineStretchSession,
}

#[wasm_bindgen(js_class = AudioStretchSession)]
impl WasmAudioStretchSession {
    /// Creates a streaming audio time-stretch session for `sample_rate_hz`, `channels`, and `speed`.
    ///
    /// # Errors
    ///
    /// Rejects when `sample_rate_hz`, `channels`, or `speed` are outside supported bounds.
    #[wasm_bindgen(constructor)]
    pub fn new(
        sample_rate_hz: u32,
        channels: u32,
        speed: f64,
    ) -> Result<WasmAudioStretchSession, JsError> {
        let inner = OfflineStretchSession::new(
            sample_rate_hz,
            channels as usize,
            speed,
            OfflineStretchConfig::default(),
        )
        .map_err(|err| JsError::new(&err))?;
        Ok(Self { inner })
    }

    /// Dynamically updates playback `speed` (`0.25..=4.0`) for subsequent frames.
    ///
    /// # Errors
    ///
    /// Rejects if `speed` is non-finite or outside `[0.25, 4.0]`.
    #[wasm_bindgen(js_name = setSpeed)]
    pub fn set_speed(&mut self, speed: f64) -> Result<(), JsError> {
        self.inner
            .set_speed(speed)
            .map_err(|err| JsError::new(&err))
    }

    /// Pushes interleaved `f32` audio samples and returns newly finalized stretched samples.
    ///
    /// # Errors
    ///
    /// Rejects if `input.len()` is not aligned to `channels`.
    #[wasm_bindgen(js_name = pushF32)]
    pub fn push_f32(&mut self, input: &[f32]) -> Result<js_sys::Float32Array, JsError> {
        let out = self
            .inner
            .push_f32(input)
            .map_err(|err| JsError::new(&err))?;
        Ok(js_sys::Float32Array::from(out.as_slice()))
    }

    /// Flushes remaining buffered audio frames and returns the final stretched `f32` tail.
    #[wasm_bindgen(js_name = flushF32)]
    pub fn flush_f32(&mut self) -> js_sys::Float32Array {
        let out = self.inner.flush_f32();
        js_sys::Float32Array::from(out.as_slice())
    }
}

/// Time-stretches interleaved `f32` audio (`1..=8` channels, `8..=192 kHz`) by playback `speed`
/// (`0.25..=4.0`) using `tonband`'s zero-latency-compensated stereo-phase-locked DSP suite.
///
/// # Errors
///
/// Rejects when `channels`, `sample_rate_hz`, `speed`, or slice alignment are outside bounds.
#[wasm_bindgen(js_name = timeStretchInterleavedF32)]
pub fn wasm_time_stretch_interleaved_f32(
    input: &[f32],
    sample_rate_hz: u32,
    channels: u32,
    speed: f64,
) -> Result<js_sys::Float32Array, JsError> {
    let stretched = time_stretch_interleaved_f32(
        input,
        sample_rate_hz,
        channels as usize,
        speed,
        OfflineStretchConfig::default(),
    )
    .map_err(|err| JsError::new(&err))?;
    Ok(js_sys::Float32Array::from(stretched.as_slice()))
}

/// Resamples interleaved `f32` audio (`1..=8` channels, `8..=192 kHz`) using `tonband`'s
/// `128 × 64` Kaiser-windowed polyphase sinc resampler (phase-aligned, anti-aliased).
///
/// # Errors
///
/// Rejects when `channels`, `source_rate_hz`, `target_rate_hz`, or slice alignment are invalid.
#[wasm_bindgen(js_name = resampleInterleavedF32)]
pub fn wasm_resample_interleaved_f32(
    input: &[f32],
    source_rate_hz: u32,
    target_rate_hz: u32,
    channels: u32,
) -> Result<js_sys::Float32Array, JsError> {
    let resampled =
        resample_interleaved_f32(input, source_rate_hz, target_rate_hz, channels as usize)
            .map_err(|err| JsError::new(&err))?;
    Ok(js_sys::Float32Array::from(resampled.as_slice()))
}

/// Parses `video_trim_start_ms`, `video_trim_end_ms`, and `video_playback_speed` from `recipe_json`
/// via the shared Rust `SSoT` and returns JSON (`{start_ms, end_ms, playback_speed, has_trim,
/// has_custom_speed}`).
///
/// # Errors
///
/// Rejects if JSON serialization fails.
#[wasm_bindgen(js_name = parseVideoTrimRangeJson)]
pub fn wasm_parse_video_trim_range_json(recipe_json: &str) -> Result<String, JsError> {
    serialize_video_trim_range_json(recipe_json).map_err(|err| JsError::new(&err))
}

/// Grades a tightly-packed `RGBA8` video frame through the shared flat-Log inverse-OETF
/// (`"appleLog"`, `"filmicLogFromRaw"`) + film-stock + keyframe timeline + bilinear reframe +
/// deterministic grain pipeline, returning opaque `RGBA8` bytes.
///
/// # Errors
///
/// Rejects when dimensions are zero, `rgba` is truncated, `log_source_wire` is unrecognized, or
/// grading fails.
#[wasm_bindgen(js_name = gradeVideoRgbaFrame)]
pub fn wasm_grade_video_rgba_frame(
    rgba: &[u8],
    width: u32,
    height: u32,
    recipe_json: &str,
    stock_name: &str,
    frame_index: u32,
    log_source_wire: &str,
) -> Result<js_sys::Uint8Array, JsError> {
    let graded = grade_video_rgba_frame(
        rgba,
        width,
        height,
        recipe_json,
        stock_name,
        u64::from(frame_index),
        log_source_wire,
    )
    .map_err(|err| JsError::new(&err))?;
    Ok(js_sys::Uint8Array::from(graded.as_slice()))
}

/// Encodes tightly-packed `RGBA8` pixels directly to a 24-bit uncompressed BMP thumbnail.
///
/// # Errors
///
/// Rejects when dimensions are zero or `rgba` is truncated.
#[wasm_bindgen(js_name = encodeRgba8ToBmp)]
pub fn wasm_encode_rgba8_to_bmp(
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<js_sys::Uint8Array, JsError> {
    let bmp = encode_rgba8_to_bmp(rgba, width, height).map_err(|err| JsError::new(&err))?;
    Ok(js_sys::Uint8Array::from(bmp.as_slice()))
}

/// Detects `hlg10` or `appleLog` (or `none`) from ISO BMFF (`.mp4`/`.mov`/`.m4v`) container bytes.
#[wasm_bindgen(js_name = detectMp4LogTransfer)]
#[must_use]
pub fn wasm_detect_mp4_log_transfer(header_bytes: &[u8]) -> String {
    detect_mp4_log_transfer_wire(header_bytes).to_string()
}

/// Fast-start (`ftyp` + `moov` + `mdat`) H.264 (`avc1`) + optional AAC-LC (`mp4a`) `.mp4` muxer
/// exposed to browser `WebCodecs` video render workers.
#[wasm_bindgen(js_name = Mp4Muxer)]
#[derive(Debug)]
pub struct WasmMp4Muxer {
    inner: Option<Mp4Muxer>,
}

#[wasm_bindgen(js_class = Mp4Muxer)]
impl WasmMp4Muxer {
    /// Creates a new fast-start `.mp4` muxer for an H.264 video track.
    ///
    /// # Errors
    ///
    /// Rejects when `width` or `height` is zero or exceeds `u16::MAX`.
    #[wasm_bindgen(constructor)]
    pub fn new(
        width: u32,
        height: u32,
        timescale: u32,
        orientation_degrees: i32,
        avcc: &[u8],
    ) -> Result<WasmMp4Muxer, JsError> {
        let width_u16 = u16::try_from(width)
            .map_err(|_| JsError::new(&format!("MP4 width {width} exceeds u16::MAX")))?;
        let height_u16 = u16::try_from(height)
            .map_err(|_| JsError::new(&format!("MP4 height {height} exceeds u16::MAX")))?;
        let muxer = Mp4Muxer::new(Mp4VideoTrackConfig {
            width: width_u16,
            height: height_u16,
            timescale,
            orientation_degrees,
            avcc: avcc.to_vec(),
            colr_box: None,
        })
        .map_err(|err| JsError::new(&err.to_string()))?;
        Ok(Self { inner: Some(muxer) })
    }

    /// Configures an optional AAC-LC (`mp4a`) audio track.
    ///
    /// # Errors
    ///
    /// Rejects if the muxer was already finalized or audio dimensions are invalid.
    #[wasm_bindgen(js_name = setAudioTrack)]
    pub fn set_audio_track(
        &mut self,
        sample_rate_hz: u32,
        channels: u32,
        audio_specific_config: &[u8],
    ) -> Result<(), JsError> {
        let channels_u16 = u16::try_from(channels).map_err(|_| {
            JsError::new(&format!("MP4 audio channels {channels} exceeds u16::MAX"))
        })?;
        let muxer = self
            .inner
            .as_mut()
            .ok_or_else(|| JsError::new("Mp4Muxer has already been finalized"))?;
        muxer
            .set_audio_track(Mp4AudioTrackConfig {
                sample_rate_hz,
                channels: channels_u16,
                audio_specific_config: audio_specific_config.to_vec(),
            })
            .map_err(|err| JsError::new(&err.to_string()))
    }

    /// Configures an optional Opus (`Opus` + `dOps`) audio track (`48 kHz` timescale per ISO-BMFF
    /// Opus specification). Accepts an Ogg `OpusHead` (`"OpusHead"`), a full `dOps` box, or raw
    /// `dOps` payload in `codec_description`.
    ///
    /// # Errors
    ///
    /// Rejects if the muxer was already finalized or `channels` is outside `1..=8`.
    #[wasm_bindgen(js_name = setOpusAudioTrack)]
    pub fn set_opus_audio_track(
        &mut self,
        input_sample_rate_hz: u32,
        channels: u32,
        pre_skip_samples: u32,
        codec_description: &[u8],
    ) -> Result<(), JsError> {
        let channels_u16 = u16::try_from(channels)
            .map_err(|_| JsError::new(&format!("MP4 Opus channels {channels} exceeds u16::MAX")))?;
        let pre_skip_u16 = u16::try_from(pre_skip_samples).map_err(|_| {
            JsError::new(&format!(
                "MP4 Opus pre_skip_samples {pre_skip_samples} exceeds u16::MAX"
            ))
        })?;
        let muxer = self
            .inner
            .as_mut()
            .ok_or_else(|| JsError::new("Mp4Muxer has already been finalized"))?;
        muxer
            .set_opus_audio_track(&Mp4OpusTrackConfig {
                input_sample_rate_hz,
                channels: channels_u16,
                pre_skip_samples: pre_skip_u16,
                codec_description: codec_description.to_vec(),
            })
            .map_err(|err| JsError::new(&err.to_string()))
    }

    /// Updates the H.264 `AVCDecoderConfigurationRecord` (`avcC`).
    #[wasm_bindgen(js_name = setVideoAvcc)]
    pub fn set_video_avcc(&mut self, avcc: &[u8]) {
        if let Some(ref mut muxer) = self.inner {
            muxer.set_video_avcc(avcc);
        }
    }

    /// Appends one encoded H.264 access unit (`avc` length-prefixed or Annex-B).
    ///
    /// # Errors
    ///
    /// Rejects if the muxer was finalized or `data` is empty.
    #[wasm_bindgen(js_name = pushVideoSample)]
    pub fn push_video_sample(
        &mut self,
        data: &[u8],
        duration_ticks: u32,
        cts_offset_ticks: i32,
        is_sync: bool,
    ) -> Result<(), JsError> {
        let muxer = self
            .inner
            .as_mut()
            .ok_or_else(|| JsError::new("Mp4Muxer has already been finalized"))?;
        muxer
            .push_video_sample(data, duration_ticks, cts_offset_ticks, is_sync)
            .map_err(|err| JsError::new(&err.to_string()))
    }

    /// Appends one encoded AAC-LC audio packet.
    ///
    /// # Errors
    ///
    /// Rejects if the muxer was finalized, no audio track was configured, or `data` is empty.
    #[wasm_bindgen(js_name = pushAudioSample)]
    pub fn push_audio_sample(&mut self, data: &[u8], duration_samples: u32) -> Result<(), JsError> {
        let muxer = self
            .inner
            .as_mut()
            .ok_or_else(|| JsError::new("Mp4Muxer has already been finalized"))?;
        muxer
            .push_audio_sample(data, duration_samples)
            .map_err(|err| JsError::new(&err.to_string()))
    }

    /// Finalizes and returns the complete fast-start `.mp4` container bytes.
    ///
    /// # Errors
    ///
    /// Rejects if already finalized or zero video samples were pushed.
    #[wasm_bindgen(js_name = finalize)]
    pub fn finalize(&mut self) -> Result<js_sys::Uint8Array, JsError> {
        let muxer = self
            .inner
            .take()
            .ok_or_else(|| JsError::new("Mp4Muxer has already been finalized"))?;
        let bytes = muxer
            .finalize()
            .map_err(|err| JsError::new(&err.to_string()))?;
        Ok(js_sys::Uint8Array::from(bytes.as_slice()))
    }
}
