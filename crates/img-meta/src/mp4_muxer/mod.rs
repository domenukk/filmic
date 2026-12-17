//! Pure-Rust fast-start (`ftyp` + `moov` + `mdat`) ISO/IEC 14496-12 MP4 muxer for H.264 (`avc1`)
//! video and optional AAC-LC (`mp4a`) or Opus (`Opus` / `dOps`) audio streams.
//!
//! Designed for deterministic offline browser (`WebCodecs`) and host video development:
//! - Emits fast-start `moov` ahead of `mdat` with exact `stco` / `co64` chunk offsets.
//! - Accepts either raw ISO/IEC 14496-15 `AVCDecoderConfigurationRecord` bytes (`avcC` payload),
//!   a full `avcC` box, or Annex-B H.264 byte streams (validating length-prefixed `avc` framing
//!   first so `256..=511` byte P/B-frames starting with `00 00 01 XX` are never corrupted).
//! - Supports both AAC-LC (`mp4a` + `esds`) and RFC 7845 / Xiph ISO-BMFF Opus (`Opus` + `dOps` +
//!   `48 kHz` media timescale + `roll` preroll sample group + optional `elst` pre-skip trimming).
//! - Produces strict-allowlist containers accepted cleanly by
//!   [`crate::scrub_isobmff_bytes_for_share`].

mod boxes;
#[cfg(test)]
mod tests;

use crate::error::ImgMetaError;

pub(super) const BOX_HEADER_LEN: usize = 8;
pub(super) const EXT_BOX_HEADER_LEN: usize = 16;
pub(super) const FTYP_BOX_LEN: u32 = 32;
pub(super) const ISOM_MINOR_VERSION: u32 = 0x0000_0200;
pub(super) const MOVIE_TIMESCALE_MS: u32 = 1_000;
pub(super) const DEFAULT_VIDEO_TIMESCALE: u32 = 90_000;
pub(super) const CO64_SLACK_BYTES: u32 = 16 * 1024 * 1024;

/// Mandatory ISO-BMFF media timescale (`48,000 Hz`) for encapsulated Opus audio tracks.
pub const OPUS_MP4_TIMESCALE_HZ: u32 = 48_000;
/// Standard `libopus` encoder lookahead pre-skip at `48 kHz` (`6.5 ms`).
pub const DEFAULT_OPUS_PRE_SKIP_SAMPLES: u16 = 312;

const H264_NAL_FORBIDDEN_BIT_MASK: u8 = 0x80;
const H264_NAL_TYPE_MASK: u8 = 0x1F;
const H264_NAL_SPS: u8 = 7;
const H264_NAL_PPS: u8 = 8;
const AVC_LENGTH_PREFIX_BYTES: usize = 4;
const ADTS_HEADER_NO_CRC_BYTES: usize = 7;
const ADTS_HEADER_WITH_CRC_BYTES: usize = 9;
const ADTS_SYNC_LAYER_MASK: u8 = 0xF6;
const ADTS_SYNC_LAYER_VALUE: u8 = 0xF0;

const AVCC_CONFIG_VERSION: u8 = 1;
const AVCC_LENGTH_SIZE_MINUS_ONE_4B: u8 = 0xFF;
const AVCC_NUM_SPS_MASK: u8 = 0xE0;
const DEFAULT_AVC_PROFILE_HIGH: u8 = 0x64;
const DEFAULT_AVC_COMPAT: u8 = 0x00;
const DEFAULT_AVC_LEVEL_4_0: u8 = 0x28;

const AAC_LC_AUDIO_OBJECT_TYPE: u16 = 2;
const AAC_SAMPLE_RATE_TABLE: [u32; 13] = [
    96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000,
    7_350,
];

const OPUS_HEAD_MAGIC: &[u8; 8] = b"OpusHead";
const OPUS_HEAD_MIN_BYTES: usize = 19;
const DOPS_MIN_BYTES: usize = 11;
const DOPS_VERSION: u8 = 0;
const MAX_OPUS_CHANNELS: u16 = 8;

/// Vorbis / RFC 7845 §5.1.1.2 mapping-family-1 `(stream_count, coupled_count, mapping)` for `3..=8` channels.
/// Verified against `libopus` (`ffmpeg -c:a libopus -mapping_family 1`).
const OPUS_VORBIS_MAPPINGS: [(u8, u8, &[u8]); 6] = [
    (2, 1, &[0, 2, 1]),                // 3.0: FL, C, FR
    (2, 2, &[0, 1, 2, 3]),             // 4.0 (quad): FL, FR, RL, RR
    (3, 2, &[0, 4, 1, 2, 3]),          // 5.0: FL, C, FR, RL, RR
    (4, 2, &[0, 4, 1, 2, 3, 5]),       // 5.1: FL, C, FR, RL, RR, LFE
    (4, 3, &[0, 4, 1, 2, 3, 5, 6]),    // 6.1: FL, C, FR, SL, SR, BC, LFE
    (5, 3, &[0, 6, 1, 2, 3, 4, 5, 7]), // 7.1: FL, C, FR, SL, SR, RL, RR, LFE
];

/// Supported audio elementary stream codecs inside [`Mp4Muxer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mp4AudioCodec {
    /// ISO/IEC 14496-3 Low-Complexity AAC (`mp4a` + `esds`).
    AacLc,
    /// RFC 6716 / Xiph ISO-BMFF Opus (`Opus` + `dOps`, `48 kHz` media timescale).
    Opus,
}

/// Configuration for the primary H.264 (`avc1`) video track in [`Mp4Muxer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mp4VideoTrackConfig {
    /// Encoded frame width in pixels (`1..=65535`).
    pub width: u16,
    /// Encoded frame height in pixels (`1..=65535`).
    pub height: u16,
    /// Media timescale in ticks per second (defaults to `90_000` if `0`).
    pub timescale: u32,
    /// Display rotation in degrees (`0`, `90`, `180`, `270`, `-90`).
    pub orientation_degrees: i32,
    /// Raw `AVCDecoderConfigurationRecord` bytes (or full `avcC` box); if empty, synthesized from
    /// Annex-B SPS/PPS NALUs on the first keyframe.
    pub avcc: Vec<u8>,
    /// Optional 18/19-byte ISO-BMFF `colr` box (`nclx` / `nclc`).
    pub colr_box: Option<Vec<u8>>,
}

/// Configuration for an optional AAC-LC (`mp4a`) audio track in [`Mp4Muxer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mp4AudioTrackConfig {
    /// Audio sample rate in Hz (e.g. `48_000` or `44_100`).
    pub sample_rate_hz: u32,
    /// Channel count (`1..=8`).
    pub channels: u16,
    /// Raw ISO/IEC 14496-3 `AudioSpecificConfig` bytes; synthesized automatically for AAC-LC when empty.
    pub audio_specific_config: Vec<u8>,
}

/// Configuration for an optional Opus (`Opus` / `dOps`) audio track in [`Mp4Muxer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mp4OpusTrackConfig {
    /// Original input PCM sample rate recorded in `dOps.InputSampleRate` (e.g. `48_000`).
    /// Per ISO-BMFF Opus encapsulation spec, the track `mdhd` timescale is always `48_000 Hz`.
    pub input_sample_rate_hz: u32,
    /// Output channel count (`1..=8`).
    pub channels: u16,
    /// Encoder lookahead samples to trim at `48 kHz` (defaults to `312` when `0` and no `OpusHead`/`dOps` overrides it).
    pub pre_skip_samples: u16,
    /// Optional `WebCodecs` `decoderConfig.description`: accepts an Ogg `OpusHead` packet (LE fields
    /// converted automatically to BE), a full `dOps` box, or a raw `dOps` payload.
    pub codec_description: Vec<u8>,
}

#[derive(Debug, Clone)]
pub(super) enum ResolvedAudioTrack {
    AacLc(Mp4AudioTrackConfig),
    Opus {
        channels: u16,
        pre_skip_samples: u16,
        dops_payload: Vec<u8>,
    },
}

impl ResolvedAudioTrack {
    pub(super) const fn codec(&self) -> Mp4AudioCodec {
        match self {
            Self::AacLc(_) => Mp4AudioCodec::AacLc,
            Self::Opus { .. } => Mp4AudioCodec::Opus,
        }
    }

    pub(super) const fn timescale(&self) -> u32 {
        match self {
            Self::AacLc(cfg) => cfg.sample_rate_hz,
            Self::Opus { .. } => OPUS_MP4_TIMESCALE_HZ,
        }
    }

    pub(super) const fn pre_skip_samples(&self) -> u16 {
        match self {
            Self::AacLc(_) => 0,
            Self::Opus {
                pre_skip_samples, ..
            } => *pre_skip_samples,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct TrackSampleEntry {
    pub(super) rel_offset: u64,
    pub(super) byte_len: u32,
    pub(super) duration_ticks: u32,
    pub(super) cts_offset_ticks: i32,
    pub(super) is_sync: bool,
}

/// Pure-Rust fast-start ISO-BMFF `.mp4` container muxer (`avc1` + optional `mp4a` or `Opus`).
#[derive(Debug)]
pub struct Mp4Muxer {
    video_cfg: Mp4VideoTrackConfig,
    audio_track: Option<ResolvedAudioTrack>,
    video_samples: Vec<TrackSampleEntry>,
    audio_samples: Vec<TrackSampleEntry>,
    mdat_payload: Vec<u8>,
    inferred_sps: Option<Vec<u8>>,
    inferred_pps: Option<Vec<u8>>,
}

impl Mp4Muxer {
    /// Creates a new fast-start `.mp4` muxer with the given H.264 video track config.
    ///
    /// # Errors
    ///
    /// Returns [`ImgMetaError::MalformedContainer`] if `width` or `height` is zero.
    pub fn new(mut video_cfg: Mp4VideoTrackConfig) -> Result<Self, ImgMetaError> {
        if video_cfg.width == 0 || video_cfg.height == 0 {
            return Err(ImgMetaError::MalformedContainer(format!(
                "MP4 video dimensions must be positive, got {}x{}",
                video_cfg.width, video_cfg.height
            )));
        }
        if video_cfg.timescale == 0 {
            video_cfg.timescale = DEFAULT_VIDEO_TIMESCALE;
        }
        video_cfg.avcc = strip_box_header_if_matches(&video_cfg.avcc, *b"avcC");
        Ok(Self {
            video_cfg,
            audio_track: None,
            video_samples: Vec::new(),
            audio_samples: Vec::new(),
            mdat_payload: Vec::new(),
            inferred_sps: None,
            inferred_pps: None,
        })
    }

    /// Configures an optional AAC-LC (`mp4a`) audio track before sample ingestion.
    ///
    /// # Errors
    ///
    /// Returns [`ImgMetaError::MalformedContainer`] if `sample_rate_hz` or `channels` is zero.
    pub fn set_audio_track(
        &mut self,
        mut audio_cfg: Mp4AudioTrackConfig,
    ) -> Result<(), ImgMetaError> {
        if audio_cfg.sample_rate_hz == 0 || audio_cfg.channels == 0 {
            return Err(ImgMetaError::MalformedContainer(format!(
                "MP4 audio sample_rate_hz ({}) and channels ({}) must be positive",
                audio_cfg.sample_rate_hz, audio_cfg.channels
            )));
        }
        if audio_cfg.audio_specific_config.is_empty() {
            audio_cfg.audio_specific_config =
                build_aac_lc_audio_specific_config(audio_cfg.sample_rate_hz, audio_cfg.channels);
        }
        self.audio_track = Some(ResolvedAudioTrack::AacLc(audio_cfg));
        Ok(())
    }

    /// Configures an optional Opus (`Opus` + `dOps`) audio track (`48 kHz` timescale per ISO-BMFF
    /// Opus encapsulation specification) before sample ingestion.
    ///
    /// # Errors
    ///
    /// Returns [`ImgMetaError::MalformedContainer`] if `channels` is not in `1..=8`.
    pub fn set_opus_audio_track(&mut self, cfg: &Mp4OpusTrackConfig) -> Result<(), ImgMetaError> {
        if cfg.channels == 0 || cfg.channels > MAX_OPUS_CHANNELS {
            return Err(ImgMetaError::MalformedContainer(format!(
                "MP4 Opus audio channels ({}) must be in 1..={MAX_OPUS_CHANNELS}",
                cfg.channels
            )));
        }
        let dops_payload = build_opus_specific_box_payload(cfg);
        let resolved_channels = dops_payload
            .get(1)
            .copied()
            .filter(|&c| c >= 1 && u16::from(c) <= MAX_OPUS_CHANNELS)
            .map_or(cfg.channels, u16::from);
        let pre_skip_samples = if dops_payload.len() >= 4 {
            u16::from_be_bytes([dops_payload[2], dops_payload[3]])
        } else {
            cfg.pre_skip_samples
        };
        self.audio_track = Some(ResolvedAudioTrack::Opus {
            channels: resolved_channels,
            pre_skip_samples,
            dops_payload,
        });
        Ok(())
    }

    /// Updates the H.264 `AVCDecoderConfigurationRecord` (`avcC`) when `VideoEncoder` emits it on
    /// the first encoded chunk callback.
    pub fn set_video_avcc(&mut self, avcc: &[u8]) {
        if !avcc.is_empty() {
            self.video_cfg.avcc = strip_box_header_if_matches(avcc, *b"avcC");
        }
    }

    /// Appends one encoded H.264 access unit (either 4-byte length-prefixed `avc` or Annex-B).
    ///
    /// # Errors
    ///
    /// Returns [`ImgMetaError::MalformedContainer`] if `data` contains zero valid NAL payload bytes
    /// or [`ImgMetaError::PayloadLimit`] if a single sample exceeds `u32::MAX` bytes.
    pub fn push_video_sample(
        &mut self,
        data: &[u8],
        duration_ticks: u32,
        cts_offset_ticks: i32,
        is_sync: bool,
    ) -> Result<(), ImgMetaError> {
        if data.is_empty() {
            return Err(ImgMetaError::MalformedContainer(
                "cannot mux empty H.264 video sample".to_owned(),
            ));
        }
        let rel_offset = self.mdat_payload.len() as u64;
        if is_annex_b_stream(data) && !is_valid_avc_length_prefixed(data) {
            for nalu in split_annex_b_nalus(data) {
                if nalu.is_empty() {
                    continue;
                }
                let nal_type = nalu[0] & H264_NAL_TYPE_MASK;
                if nal_type == H264_NAL_SPS && self.inferred_sps.is_none() {
                    self.inferred_sps = Some(nalu.to_vec());
                } else if nal_type == H264_NAL_PPS && self.inferred_pps.is_none() {
                    self.inferred_pps = Some(nalu.to_vec());
                }
                let nalu_len = u32::try_from(nalu.len()).map_err(|_| {
                    ImgMetaError::PayloadLimit("H.264 NALU exceeds u32::MAX bytes".to_owned())
                })?;
                self.mdat_payload.extend_from_slice(&nalu_len.to_be_bytes());
                self.mdat_payload.extend_from_slice(nalu);
            }
        } else {
            self.mdat_payload.extend_from_slice(data);
        }
        let written = self.mdat_payload.len() as u64 - rel_offset;
        if written == 0 {
            return Err(ImgMetaError::MalformedContainer(
                "H.264 sample contained no non-empty NAL units".to_owned(),
            ));
        }
        let byte_len = u32::try_from(written).map_err(|_| {
            ImgMetaError::PayloadLimit("H.264 video sample exceeds u32::MAX bytes".to_owned())
        })?;
        self.video_samples.push(TrackSampleEntry {
            rel_offset,
            byte_len,
            duration_ticks: duration_ticks.max(1),
            cts_offset_ticks,
            is_sync,
        });
        Ok(())
    }

    /// Appends one encoded audio packet (`AAC-LC` raw frame or length-matched ADTS packet when
    /// configured with [`Self::set_audio_track`], or raw Opus packet at `48 kHz` ticks when
    /// configured with [`Self::set_opus_audio_track`]).
    ///
    /// # Errors
    ///
    /// Returns [`ImgMetaError::MalformedContainer`] if no audio track was configured or `data` is
    /// empty, or [`ImgMetaError::PayloadLimit`] if `data.len() > u32::MAX`.
    pub fn push_audio_sample(
        &mut self,
        data: &[u8],
        duration_samples: u32,
    ) -> Result<(), ImgMetaError> {
        let Some(ref audio_track) = self.audio_track else {
            return Err(ImgMetaError::MalformedContainer(
                "audio track must be configured before push_audio_sample".to_owned(),
            ));
        };
        if data.is_empty() {
            return Err(ImgMetaError::MalformedContainer(
                "cannot mux empty audio sample".to_owned(),
            ));
        }
        let payload = match audio_track.codec() {
            Mp4AudioCodec::AacLc => strip_adts_header_if_present(data),
            Mp4AudioCodec::Opus => data,
        };
        if payload.is_empty() {
            return Err(ImgMetaError::MalformedContainer(
                "ADTS AAC packet contained empty payload".to_owned(),
            ));
        }
        let byte_len = u32::try_from(payload.len()).map_err(|_| {
            ImgMetaError::PayloadLimit("audio packet exceeds u32::MAX bytes".to_owned())
        })?;
        let rel_offset = self.mdat_payload.len() as u64;
        self.mdat_payload.extend_from_slice(payload);
        self.audio_samples.push(TrackSampleEntry {
            rel_offset,
            byte_len,
            duration_ticks: duration_samples.max(1),
            cts_offset_ticks: 0,
            is_sync: true,
        });
        Ok(())
    }

    /// Finalizes and returns the complete fast-start (`ftyp` + `moov` + `mdat`) `.mp4` byte vector.
    ///
    /// # Errors
    ///
    /// Returns [`ImgMetaError::MalformedContainer`] when zero video frames were muxed.
    pub fn finalize(mut self) -> Result<Vec<u8>, ImgMetaError> {
        if self.video_samples.is_empty() {
            return Err(ImgMetaError::MalformedContainer(
                "cannot finalize MP4 container with zero video samples".to_owned(),
            ));
        }
        if self.video_cfg.avcc.is_empty() {
            self.video_cfg.avcc =
                build_avcc_record(self.inferred_sps.as_deref(), self.inferred_pps.as_deref());
        }

        let ftyp = boxes::build_ftyp_box();
        let mdat_use_64 = (self.mdat_payload.len() + BOX_HEADER_LEN) > (u32::MAX as usize);
        let mdat_hdr_len = if mdat_use_64 {
            EXT_BOX_HEADER_LEN
        } else {
            BOX_HEADER_LEN
        };
        let use_co64 = (self.mdat_payload.len() as u64) > u64::from(u32::MAX - CO64_SLACK_BYTES);

        let dummy_moov = self.build_moov_box(0, use_co64);
        let mdat_data_offset = (ftyp.len() + dummy_moov.len() + mdat_hdr_len) as u64;
        let moov = self.build_moov_box(mdat_data_offset, use_co64);
        debug_assert_eq!(moov.len(), dummy_moov.len());

        let total_len = ftyp.len() + moov.len() + mdat_hdr_len + self.mdat_payload.len();
        let mut out = Vec::with_capacity(total_len);
        out.extend_from_slice(&ftyp);
        out.extend_from_slice(&moov);
        if mdat_use_64 {
            let box_len = (EXT_BOX_HEADER_LEN + self.mdat_payload.len()) as u64;
            out.extend_from_slice(&1_u32.to_be_bytes());
            out.extend_from_slice(b"mdat");
            out.extend_from_slice(&box_len.to_be_bytes());
        } else {
            let box_len =
                u32::try_from(BOX_HEADER_LEN + self.mdat_payload.len()).unwrap_or(u32::MAX);
            out.extend_from_slice(&box_len.to_be_bytes());
            out.extend_from_slice(b"mdat");
        }
        out.extend_from_slice(&self.mdat_payload);
        Ok(out)
    }

    fn build_moov_box(&self, mdat_data_offset: u64, use_co64: bool) -> Vec<u8> {
        let video_ticks: u64 = self
            .video_samples
            .iter()
            .map(|s| u64::from(s.duration_ticks))
            .sum();
        let video_ms = boxes::scale_duration_ms(video_ticks, self.video_cfg.timescale);

        let has_audio = self.audio_track.is_some() && !self.audio_samples.is_empty();
        let (audio_ticks, audio_ms) = if let Some(ref track) = self.audio_track
            && !self.audio_samples.is_empty()
        {
            let total: u64 = self
                .audio_samples
                .iter()
                .map(|s| u64::from(s.duration_ticks))
                .sum();
            let pre_skip = u64::from(track.pre_skip_samples());
            let audible = if pre_skip > 0 && pre_skip < total {
                total - pre_skip
            } else {
                total
            };
            (
                total,
                boxes::scale_duration_ms_ceil(audible, track.timescale()),
            )
        } else {
            (0, 0)
        };
        let movie_duration_ms = video_ms.max(audio_ms).max(1);
        let next_track_id = if has_audio { 3_u32 } else { 2_u32 };

        let mut payload = Vec::with_capacity(2048 + self.video_samples.len() * 16);
        boxes::push_mvhd_box(&mut payload, movie_duration_ms, next_track_id);
        boxes::push_video_trak_box(
            &mut payload,
            &self.video_cfg,
            &self.video_samples,
            video_ticks,
            video_ms.max(1),
            mdat_data_offset,
            use_co64,
        );
        if let Some(ref track) = self.audio_track
            && !self.audio_samples.is_empty()
        {
            boxes::push_audio_trak_box(
                &mut payload,
                track,
                &self.audio_samples,
                audio_ticks,
                audio_ms.max(1),
                mdat_data_offset,
                use_co64,
            );
        }
        boxes::wrap_box(*b"moov", &payload)
    }
}

fn strip_box_header_if_matches(bytes: &[u8], fourcc: [u8; 4]) -> Vec<u8> {
    if bytes.len() > BOX_HEADER_LEN
        && u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize == bytes.len()
        && bytes[4..8] == fourcc
    {
        bytes[BOX_HEADER_LEN..].to_vec()
    } else {
        bytes.to_vec()
    }
}

fn is_valid_avc_length_prefixed(data: &[u8]) -> bool {
    let mut pos = 0_usize;
    let mut nalu_count = 0_usize;
    while pos < data.len() {
        if data.len() - pos <= AVC_LENGTH_PREFIX_BYTES {
            return false;
        }
        let nalu_len =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        pos += AVC_LENGTH_PREFIX_BYTES;
        if nalu_len == 0 || nalu_len > data.len() - pos {
            return false;
        }
        let hdr = data[pos];
        let nal_type = hdr & H264_NAL_TYPE_MASK;
        if (hdr & H264_NAL_FORBIDDEN_BIT_MASK) != 0 || nal_type == 0 {
            return false;
        }
        pos += nalu_len;
        nalu_count += 1;
    }
    nalu_count > 0
}

fn is_annex_b_stream(data: &[u8]) -> bool {
    (data.len() >= 4 && data[..4] == [0, 0, 0, 1]) || (data.len() >= 3 && data[..3] == [0, 0, 1])
}

fn split_annex_b_nalus(data: &[u8]) -> Vec<&[u8]> {
    let mut nalus = Vec::new();
    let mut i = 0_usize;
    let mut nal_start: Option<usize> = None;
    while i < data.len() {
        let sc_len = if i + 4 <= data.len() && data[i..i + 4] == [0, 0, 0, 1] {
            4
        } else if i + 3 <= data.len() && data[i..i + 3] == [0, 0, 1] {
            3
        } else {
            0
        };
        if sc_len > 0 {
            if let Some(start) = nal_start
                && i > start
            {
                nalus.push(&data[start..i]);
            }
            i += sc_len;
            nal_start = Some(i);
        } else {
            i += 1;
        }
    }
    if let Some(start) = nal_start
        && start < data.len()
    {
        nalus.push(&data[start..]);
    }
    nalus
}

fn build_avcc_record(sps: Option<&[u8]>, pps: Option<&[u8]>) -> Vec<u8> {
    let (profile, compat, level) = match sps {
        Some(s) if s.len() >= 4 => (s[1], s[2], s[3]),
        _ => (
            DEFAULT_AVC_PROFILE_HIGH,
            DEFAULT_AVC_COMPAT,
            DEFAULT_AVC_LEVEL_4_0,
        ),
    };
    let mut rec = Vec::with_capacity(32);
    rec.push(AVCC_CONFIG_VERSION);
    rec.push(profile);
    rec.push(compat);
    rec.push(level);
    rec.push(AVCC_LENGTH_SIZE_MINUS_ONE_4B);
    if let Some(s) = sps
        && let Ok(len16) = u16::try_from(s.len())
    {
        rec.push(AVCC_NUM_SPS_MASK | 1);
        rec.extend_from_slice(&len16.to_be_bytes());
        rec.extend_from_slice(s);
    } else {
        rec.push(AVCC_NUM_SPS_MASK);
    }
    if let Some(p) = pps
        && let Ok(len16) = u16::try_from(p.len())
    {
        rec.push(1);
        rec.extend_from_slice(&len16.to_be_bytes());
        rec.extend_from_slice(p);
    } else {
        rec.push(0);
    }
    rec
}

/// Synthesizes the 2-byte ISO/IEC 14496-3 AAC-LC `AudioSpecificConfig` for `(sample_rate_hz, channels)`.
#[must_use]
pub fn build_aac_lc_audio_specific_config(sample_rate_hz: u32, channels: u16) -> Vec<u8> {
    let freq_idx = AAC_SAMPLE_RATE_TABLE
        .iter()
        .enumerate()
        .min_by_key(|(_, sr)| sr.abs_diff(sample_rate_hz))
        .map_or(3_u16, |(idx, _)| u16::try_from(idx).unwrap_or(3));
    let ch_cfg = channels.clamp(1, 7);
    let packed: u16 = (AAC_LC_AUDIO_OBJECT_TYPE << 11) | (freq_idx << 7) | (ch_cfg << 3);
    packed.to_be_bytes().to_vec()
}

/// Builds a big-endian ISO-BMFF `dOps` (`OpusSpecificBox`) payload from [`Mp4OpusTrackConfig`],
/// converting an Ogg `OpusHead` (`"OpusHead"`, little-endian fields) when supplied by `WebCodecs`.
#[must_use]
pub fn build_opus_specific_box_payload(cfg: &Mp4OpusTrackConfig) -> Vec<u8> {
    let raw = strip_box_header_if_matches(&cfg.codec_description, *b"dOps");
    if raw.len() >= OPUS_HEAD_MIN_BYTES && &raw[0..8] == OPUS_HEAD_MAGIC {
        let out_ch = raw[9];
        let mapping_family = raw[18];
        let required_len = if mapping_family == 0 {
            OPUS_HEAD_MIN_BYTES
        } else {
            OPUS_HEAD_MIN_BYTES + 2 + usize::from(out_ch)
        };
        if out_ch >= 1 && u16::from(out_ch) <= MAX_OPUS_CHANNELS && raw.len() >= required_len {
            let pre_skip = u16::from_le_bytes([raw[10], raw[11]]);
            let input_sr = u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]);
            let output_gain = i16::from_le_bytes([raw[16], raw[17]]);
            let mut dops = Vec::with_capacity(
                DOPS_MIN_BYTES
                    + if mapping_family == 0 {
                        0
                    } else {
                        2 + usize::from(out_ch)
                    },
            );
            dops.push(DOPS_VERSION);
            dops.push(out_ch);
            dops.extend_from_slice(&pre_skip.to_be_bytes());
            dops.extend_from_slice(&input_sr.to_be_bytes());
            dops.extend_from_slice(&output_gain.to_be_bytes());
            dops.push(mapping_family);
            if mapping_family != 0 {
                dops.extend_from_slice(&raw[OPUS_HEAD_MIN_BYTES..required_len]);
            }
            return dops;
        }
    }
    let ch_u8 = u8::try_from(cfg.channels.clamp(1, MAX_OPUS_CHANNELS)).unwrap_or(2);
    if raw.len() >= DOPS_MIN_BYTES && raw[0] == DOPS_VERSION && raw[1] == ch_u8 {
        let mapping_family = raw[10];
        let expected_len = if mapping_family == 0 {
            DOPS_MIN_BYTES
        } else {
            DOPS_MIN_BYTES + 2 + usize::from(ch_u8)
        };
        if raw.len() >= expected_len {
            return raw[..expected_len].to_vec();
        }
    }
    let input_sr = if cfg.input_sample_rate_hz == 0 {
        OPUS_MP4_TIMESCALE_HZ
    } else {
        cfg.input_sample_rate_hz
    };
    let pre_skip = if cfg.pre_skip_samples == 0 {
        DEFAULT_OPUS_PRE_SKIP_SAMPLES
    } else {
        cfg.pre_skip_samples
    };
    let mut dops = Vec::with_capacity(DOPS_MIN_BYTES + 2 + usize::from(ch_u8));
    dops.push(DOPS_VERSION);
    dops.push(ch_u8);
    dops.extend_from_slice(&pre_skip.to_be_bytes());
    dops.extend_from_slice(&input_sr.to_be_bytes());
    dops.extend_from_slice(&0_i16.to_be_bytes()); // output_gain = 0 dB
    if ch_u8 <= 2 {
        dops.push(0); // RTP/stereo mapping family
    } else {
        let (streams, coupled, table) = OPUS_VORBIS_MAPPINGS[usize::from(ch_u8 - 3)];
        dops.push(1); // Vorbis channel mapping family
        dops.push(streams);
        dops.push(coupled);
        dops.extend_from_slice(table);
    }
    dops
}

pub(super) fn strip_adts_header_if_present(data: &[u8]) -> &[u8] {
    if data.len() > ADTS_HEADER_NO_CRC_BYTES
        && data[0] == 0xFF
        && (data[1] & ADTS_SYNC_LAYER_MASK) == ADTS_SYNC_LAYER_VALUE
    {
        let protection_absent = (data[1] & 0x01) != 0;
        let hdr_len = if protection_absent {
            ADTS_HEADER_NO_CRC_BYTES
        } else {
            ADTS_HEADER_WITH_CRC_BYTES
        };
        let frame_len = (usize::from(data[3] & 0x03) << 11)
            | (usize::from(data[4]) << 3)
            | (usize::from(data[5] & 0xE0) >> 5);
        if frame_len == data.len() && data.len() > hdr_len {
            return &data[hdr_len..];
        }
    }
    data
}
