//! ISO/IEC 14496-12 box serialization helpers for [`super::Mp4Muxer`].

use super::{
    BOX_HEADER_LEN, FTYP_BOX_LEN, ISOM_MINOR_VERSION, MOVIE_TIMESCALE_MS, Mp4AudioCodec,
    Mp4AudioTrackConfig, Mp4VideoTrackConfig, OPUS_MP4_TIMESCALE_HZ, ResolvedAudioTrack,
    TrackSampleEntry, build_aac_lc_audio_specific_config,
};

const FIXED_16_16_ONE: i32 = 0x0001_0000;
const FIXED_2_30_ONE: i32 = 0x4000_0000;
const RATE_1X_16_16: u32 = 0x0001_0000;
const VOLUME_FULL_8_8: u16 = 0x0100;
const TKHD_FLAGS_ENABLED_IN_MOVIE: u32 = 0x0000_0003;
const VMHD_FLAGS_NO_LEAN_AHEAD: u32 = 0x0000_0001;
const DREF_URL_SELF_CONTAINED_FLAGS: u32 = 0x0000_0001;
const FULLBOX_VERSION_1_FLAGS: u32 = 0x0100_0000;
const UND_LANGUAGE_CODE: u16 = 0x55C4;
const HORIZONTAL_DPI_16_16: u32 = 0x0048_0000;
const VERTICAL_DPI_16_16: u32 = 0x0048_0000;
const VISUAL_DEPTH_24BIT: u16 = 0x0018;
const VISUAL_PREDEFINED_MINUS_ONE: i16 = -1;
const VISUAL_COMPRESSOR_BYTES: usize = 32;
const AUDIO_SAMPLE_SIZE_BITS: u16 = 16;
const MVHD_PREDEFINED_WORDS: usize = 6;

const MP4_ES_DESCR_TAG: u8 = 0x03;
const MP4_DEC_CONFIG_DESCR_TAG: u8 = 0x04;
const MP4_DEC_SPECIFIC_DESCR_TAG: u8 = 0x05;
const MP4_SL_CONFIG_DESCR_TAG: u8 = 0x06;
const MP4_OBJECT_TYPE_AAC: u8 = 0x40;
const MP4_STREAM_TYPE_AUDIO: u8 = 0x15;
const AAC_DEFAULT_MAX_BITRATE: u32 = 192_000;
const AAC_DEFAULT_AVG_BITRATE: u32 = 128_000;

/// Per Xiph ISO-BMFF Opus spec §4.4: 80 ms preroll duration (`3,840` samples at `48 kHz`).
const OPUS_PREROLL_SAMPLES_48KHZ: u32 = 3_840;
/// Fallback Opus frame duration (`20 ms` = `960` samples at `48 kHz`) when computing roll distance.
const OPUS_DEFAULT_PACKET_TICKS_48KHZ: u32 = 960;
const ROLL_ENTRY_DEFAULT_LEN: u32 = 2;

/// Computes exact negative `roll_distance` covering at least `80 ms` (`3,840` ticks @ `48 kHz`)
/// across Opus frame sizes (`2.5, 5, 10, 20, 40, 60 ms`).
fn compute_opus_roll_distance(samples: &[TrackSampleEntry]) -> i16 {
    let min_ticks = samples
        .iter()
        .map(|s| s.duration_ticks)
        .filter(|&d| d > 0)
        .min()
        .unwrap_or(OPUS_DEFAULT_PACKET_TICKS_48KHZ);
    let packets = OPUS_PREROLL_SAMPLES_48KHZ.div_ceil(min_ticks).max(1);
    let clamped = i16::try_from(packets).unwrap_or(i16::MAX);
    -clamped
}

pub(super) fn scale_duration_ms_ceil(ticks: u64, timescale: u32) -> u32 {
    let ts = u64::from(timescale.max(1));
    let ms = ticks
        .saturating_mul(u64::from(MOVIE_TIMESCALE_MS))
        .div_ceil(ts);
    u32::try_from(ms).unwrap_or(u32::MAX)
}

pub(super) fn scale_duration_ms(ticks: u64, timescale: u32) -> u32 {
    let ts = u64::from(timescale.max(1));
    let ms = (ticks.saturating_mul(u64::from(MOVIE_TIMESCALE_MS)) + ts / 2) / ts;
    u32::try_from(ms).unwrap_or(u32::MAX)
}

pub(super) fn wrap_box(fourcc: [u8; 4], payload: &[u8]) -> Vec<u8> {
    let total = u32::try_from(BOX_HEADER_LEN + payload.len()).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(BOX_HEADER_LEN + payload.len());
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(&fourcc);
    out.extend_from_slice(payload);
    out
}

pub(super) fn build_ftyp_box() -> [u8; FTYP_BOX_LEN as usize] {
    let mut out = [0_u8; FTYP_BOX_LEN as usize];
    out[0..4].copy_from_slice(&FTYP_BOX_LEN.to_be_bytes());
    out[4..8].copy_from_slice(b"ftyp");
    out[8..12].copy_from_slice(b"isom");
    out[12..16].copy_from_slice(&ISOM_MINOR_VERSION.to_be_bytes());
    out[16..20].copy_from_slice(b"isom");
    out[20..24].copy_from_slice(b"iso2");
    out[24..28].copy_from_slice(b"avc1");
    out[28..32].copy_from_slice(b"mp41");
    out
}

const fn orientation_matrix(degrees: i32) -> [i32; 9] {
    match degrees.rem_euclid(360) {
        90 => [
            0,
            FIXED_16_16_ONE,
            0,
            -FIXED_16_16_ONE,
            0,
            0,
            0,
            0,
            FIXED_2_30_ONE,
        ],
        180 => [
            -FIXED_16_16_ONE,
            0,
            0,
            0,
            -FIXED_16_16_ONE,
            0,
            0,
            0,
            FIXED_2_30_ONE,
        ],
        270 => [
            0,
            -FIXED_16_16_ONE,
            0,
            FIXED_16_16_ONE,
            0,
            0,
            0,
            0,
            FIXED_2_30_ONE,
        ],
        _ => [
            FIXED_16_16_ONE,
            0,
            0,
            0,
            FIXED_16_16_ONE,
            0,
            0,
            0,
            FIXED_2_30_ONE,
        ],
    }
}

pub(super) fn push_mvhd_box(out: &mut Vec<u8>, duration_ms: u32, next_track_id: u32) {
    let mut p = Vec::with_capacity(100);
    p.extend_from_slice(&0_u32.to_be_bytes());
    p.extend_from_slice(&0_u32.to_be_bytes());
    p.extend_from_slice(&0_u32.to_be_bytes());
    p.extend_from_slice(&MOVIE_TIMESCALE_MS.to_be_bytes());
    p.extend_from_slice(&duration_ms.to_be_bytes());
    p.extend_from_slice(&RATE_1X_16_16.to_be_bytes());
    p.extend_from_slice(&VOLUME_FULL_8_8.to_be_bytes());
    p.extend_from_slice(&0_u16.to_be_bytes());
    p.extend_from_slice(&0_u64.to_be_bytes());
    for elem in orientation_matrix(0) {
        p.extend_from_slice(&elem.to_be_bytes());
    }
    for _ in 0..MVHD_PREDEFINED_WORDS {
        p.extend_from_slice(&0_u32.to_be_bytes());
    }
    p.extend_from_slice(&next_track_id.to_be_bytes());
    out.extend_from_slice(&wrap_box(*b"mvhd", &p));
}

fn build_tkhd_box(
    track_id: u32,
    duration_ms: u32,
    width: u16,
    height: u16,
    volume_8_8: u16,
    matrix: &[i32; 9],
) -> Vec<u8> {
    let mut p = Vec::with_capacity(84);
    p.extend_from_slice(&TKHD_FLAGS_ENABLED_IN_MOVIE.to_be_bytes());
    p.extend_from_slice(&0_u32.to_be_bytes());
    p.extend_from_slice(&0_u32.to_be_bytes());
    p.extend_from_slice(&track_id.to_be_bytes());
    p.extend_from_slice(&0_u32.to_be_bytes());
    p.extend_from_slice(&duration_ms.to_be_bytes());
    p.extend_from_slice(&0_u64.to_be_bytes());
    p.extend_from_slice(&0_u16.to_be_bytes());
    p.extend_from_slice(&0_u16.to_be_bytes());
    p.extend_from_slice(&volume_8_8.to_be_bytes());
    p.extend_from_slice(&0_u16.to_be_bytes());
    for &elem in matrix {
        p.extend_from_slice(&elem.to_be_bytes());
    }
    p.extend_from_slice(&(u32::from(width) << 16).to_be_bytes());
    p.extend_from_slice(&(u32::from(height) << 16).to_be_bytes());
    wrap_box(*b"tkhd", &p)
}

fn build_edts_pre_skip_box(segment_duration_ms: u32, media_time_ticks: i32) -> Vec<u8> {
    let mut elst_p = Vec::with_capacity(20);
    elst_p.extend_from_slice(&0_u32.to_be_bytes()); // version 0, flags 0
    elst_p.extend_from_slice(&1_u32.to_be_bytes()); // entry_count = 1
    elst_p.extend_from_slice(&segment_duration_ms.to_be_bytes());
    elst_p.extend_from_slice(&media_time_ticks.to_be_bytes());
    elst_p.extend_from_slice(&1_i16.to_be_bytes()); // media_rate_integer = 1
    elst_p.extend_from_slice(&0_i16.to_be_bytes()); // media_rate_fraction = 0
    wrap_box(*b"edts", &wrap_box(*b"elst", &elst_p))
}

fn build_mdhd_box(timescale: u32, duration_ticks: u64) -> Vec<u8> {
    let mut p = Vec::with_capacity(32);
    if let Ok(dur32) = u32::try_from(duration_ticks) {
        p.extend_from_slice(&0_u32.to_be_bytes());
        p.extend_from_slice(&0_u32.to_be_bytes());
        p.extend_from_slice(&0_u32.to_be_bytes());
        p.extend_from_slice(&timescale.max(1).to_be_bytes());
        p.extend_from_slice(&dur32.to_be_bytes());
    } else {
        p.extend_from_slice(&FULLBOX_VERSION_1_FLAGS.to_be_bytes());
        p.extend_from_slice(&0_u64.to_be_bytes());
        p.extend_from_slice(&0_u64.to_be_bytes());
        p.extend_from_slice(&timescale.max(1).to_be_bytes());
        p.extend_from_slice(&duration_ticks.to_be_bytes());
    }
    p.extend_from_slice(&UND_LANGUAGE_CODE.to_be_bytes());
    p.extend_from_slice(&0_u16.to_be_bytes());
    wrap_box(*b"mdhd", &p)
}

fn build_hdlr_box(handler_type: [u8; 4], name_ascii_nul: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(24 + name_ascii_nul.len());
    p.extend_from_slice(&0_u32.to_be_bytes());
    p.extend_from_slice(&0_u32.to_be_bytes());
    p.extend_from_slice(&handler_type);
    p.extend_from_slice(&[0_u8; 12]);
    p.extend_from_slice(name_ascii_nul);
    wrap_box(*b"hdlr", &p)
}

fn build_dinf_box() -> Vec<u8> {
    let url_box = wrap_box(*b"url ", &DREF_URL_SELF_CONTAINED_FLAGS.to_be_bytes());
    let mut dref_p = Vec::with_capacity(8 + url_box.len());
    dref_p.extend_from_slice(&0_u32.to_be_bytes());
    dref_p.extend_from_slice(&1_u32.to_be_bytes());
    dref_p.extend_from_slice(&url_box);
    wrap_box(*b"dinf", &wrap_box(*b"dref", &dref_p))
}

fn build_video_stsd_box(cfg: &Mp4VideoTrackConfig) -> Vec<u8> {
    let decoder_cfg_box = wrap_box(*b"avcC", &cfg.avcc);
    let mut visual_payload = Vec::with_capacity(78 + decoder_cfg_box.len() + 24);
    visual_payload.extend_from_slice(&[0_u8; 6]);
    visual_payload.extend_from_slice(&1_u16.to_be_bytes());
    visual_payload.extend_from_slice(&0_u16.to_be_bytes());
    visual_payload.extend_from_slice(&0_u16.to_be_bytes());
    visual_payload.extend_from_slice(&[0_u8; 12]);
    visual_payload.extend_from_slice(&cfg.width.to_be_bytes());
    visual_payload.extend_from_slice(&cfg.height.to_be_bytes());
    visual_payload.extend_from_slice(&HORIZONTAL_DPI_16_16.to_be_bytes());
    visual_payload.extend_from_slice(&VERTICAL_DPI_16_16.to_be_bytes());
    visual_payload.extend_from_slice(&0_u32.to_be_bytes());
    visual_payload.extend_from_slice(&1_u16.to_be_bytes());
    visual_payload.extend_from_slice(&[0_u8; VISUAL_COMPRESSOR_BYTES]);
    visual_payload.extend_from_slice(&VISUAL_DEPTH_24BIT.to_be_bytes());
    visual_payload.extend_from_slice(&VISUAL_PREDEFINED_MINUS_ONE.to_be_bytes());
    visual_payload.extend_from_slice(&decoder_cfg_box);
    if let Some(ref colr) = cfg.colr_box
        && colr.len() >= BOX_HEADER_LEN
        && u32::from_be_bytes([colr[0], colr[1], colr[2], colr[3]]) as usize == colr.len()
        && &colr[4..8] == b"colr"
    {
        visual_payload.extend_from_slice(colr);
    }
    let visual_entry_box = wrap_box(*b"avc1", &visual_payload);
    wrap_stsd_single_entry(&visual_entry_box)
}

fn build_audio_sample_entry(
    fourcc: [u8; 4],
    channels: u16,
    sample_rate_hz: u32,
    config_child_box: &[u8],
) -> Vec<u8> {
    let mut entry = Vec::with_capacity(28 + config_child_box.len());
    entry.extend_from_slice(&[0_u8; 6]);
    entry.extend_from_slice(&1_u16.to_be_bytes()); // data_reference_index
    entry.extend_from_slice(&[0_u8; 8]); // reserved[2]
    entry.extend_from_slice(&channels.to_be_bytes());
    entry.extend_from_slice(&AUDIO_SAMPLE_SIZE_BITS.to_be_bytes());
    entry.extend_from_slice(&0_u16.to_be_bytes()); // pre_defined
    entry.extend_from_slice(&0_u16.to_be_bytes()); // reserved
    let sr_hi = sample_rate_hz.min(u32::from(u16::MAX)) << 16;
    entry.extend_from_slice(&sr_hi.to_be_bytes());
    entry.extend_from_slice(config_child_box);
    wrap_box(fourcc, &entry)
}

fn wrap_stsd_single_entry(entry_box: &[u8]) -> Vec<u8> {
    let mut desc_table_payload = Vec::with_capacity(8 + entry_box.len());
    desc_table_payload.extend_from_slice(&0_u32.to_be_bytes());
    desc_table_payload.extend_from_slice(&1_u32.to_be_bytes());
    desc_table_payload.extend_from_slice(entry_box);
    wrap_box(*b"stsd", &desc_table_payload)
}

fn build_aac_stsd_box(cfg: &Mp4AudioTrackConfig) -> Vec<u8> {
    let esds_box = build_aac_esds_box(&cfg.audio_specific_config);
    let entry = build_audio_sample_entry(*b"mp4a", cfg.channels, cfg.sample_rate_hz, &esds_box);
    wrap_stsd_single_entry(&entry)
}

fn build_opus_stsd_box(channels: u16, dops_payload: &[u8]) -> Vec<u8> {
    let dops_box = wrap_box(*b"dOps", dops_payload);
    let entry = build_audio_sample_entry(*b"Opus", channels, OPUS_MP4_TIMESCALE_HZ, &dops_box);
    wrap_stsd_single_entry(&entry)
}

fn push_mp4_descr_len(out: &mut Vec<u8>, len: usize) {
    const MAX_VLQ_28BIT: u32 = 0x0FFF_FFFF;
    const VLQ_CONT_BIT: u8 = 0x80;
    const VLQ_DATA_MASK: u8 = 0x7F;
    let clamped = u32::try_from(len)
        .unwrap_or(MAX_VLQ_28BIT)
        .min(MAX_VLQ_28BIT);
    for shift in [21_u32, 14, 7] {
        if clamped >= (1_u32 << shift) {
            let septet = (clamped >> shift).to_le_bytes()[0] & VLQ_DATA_MASK;
            out.push(VLQ_CONT_BIT | septet);
        }
    }
    out.push(clamped.to_le_bytes()[0] & VLQ_DATA_MASK);
}

fn build_aac_esds_box(asc: &[u8]) -> Vec<u8> {
    let asc_bytes = if asc.is_empty() {
        build_aac_lc_audio_specific_config(OPUS_MP4_TIMESCALE_HZ, 2)
    } else {
        asc.to_vec()
    };
    let mut dec_specific = Vec::with_capacity(5 + asc_bytes.len());
    dec_specific.push(MP4_DEC_SPECIFIC_DESCR_TAG);
    push_mp4_descr_len(&mut dec_specific, asc_bytes.len());
    dec_specific.extend_from_slice(&asc_bytes);

    let dec_cfg_payload_len = 13 + dec_specific.len();
    let mut dec_cfg = Vec::with_capacity(5 + dec_cfg_payload_len);
    dec_cfg.push(MP4_DEC_CONFIG_DESCR_TAG);
    push_mp4_descr_len(&mut dec_cfg, dec_cfg_payload_len);
    dec_cfg.push(MP4_OBJECT_TYPE_AAC);
    dec_cfg.push(MP4_STREAM_TYPE_AUDIO);
    dec_cfg.extend_from_slice(&[0x00, 0x18, 0x00]); // 24-bit bufferSizeDB = 6144
    dec_cfg.extend_from_slice(&AAC_DEFAULT_MAX_BITRATE.to_be_bytes());
    dec_cfg.extend_from_slice(&AAC_DEFAULT_AVG_BITRATE.to_be_bytes());
    dec_cfg.extend_from_slice(&dec_specific);

    // ISO/IEC 14496-1 SLConfigDescriptor (`predefined = 2` for MP4).
    let sl_cfg = [MP4_SL_CONFIG_DESCR_TAG, 0x01, 0x02];
    let es_payload_len = 3 + dec_cfg.len() + sl_cfg.len();

    let mut esds_p = Vec::with_capacity(9 + es_payload_len);
    esds_p.extend_from_slice(&0_u32.to_be_bytes());
    esds_p.push(MP4_ES_DESCR_TAG);
    push_mp4_descr_len(&mut esds_p, es_payload_len);
    esds_p.extend_from_slice(&2_u16.to_be_bytes());
    esds_p.push(0x00);
    esds_p.extend_from_slice(&dec_cfg);
    esds_p.extend_from_slice(&sl_cfg);
    wrap_box(*b"esds", &esds_p)
}

fn push_opus_roll_sample_groups(
    stbl_p: &mut Vec<u8>,
    sample_count: u32,
    samples: &[TrackSampleEntry],
) {
    let roll_distance = compute_opus_roll_distance(samples);
    let mut sgpd_p = Vec::with_capacity(18);
    sgpd_p.extend_from_slice(&FULLBOX_VERSION_1_FLAGS.to_be_bytes());
    sgpd_p.extend_from_slice(b"roll");
    sgpd_p.extend_from_slice(&ROLL_ENTRY_DEFAULT_LEN.to_be_bytes());
    sgpd_p.extend_from_slice(&1_u32.to_be_bytes());
    sgpd_p.extend_from_slice(&roll_distance.to_be_bytes());
    stbl_p.extend_from_slice(&wrap_box(*b"sgpd", &sgpd_p));

    let mut sbgp_p = Vec::with_capacity(20);
    sbgp_p.extend_from_slice(&0_u32.to_be_bytes());
    sbgp_p.extend_from_slice(b"roll");
    sbgp_p.extend_from_slice(&1_u32.to_be_bytes());
    sbgp_p.extend_from_slice(&sample_count.to_be_bytes());
    sbgp_p.extend_from_slice(&1_u32.to_be_bytes());
    stbl_p.extend_from_slice(&wrap_box(*b"sbgp", &sbgp_p));
}

fn push_stts_box(stbl_p: &mut Vec<u8>, samples: &[TrackSampleEntry]) {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for s in samples {
        if let Some(last) = runs.last_mut()
            && last.1 == s.duration_ticks
        {
            last.0 = last.0.saturating_add(1);
        } else {
            runs.push((1, s.duration_ticks));
        }
    }
    let mut time_table_payload = Vec::with_capacity(8 + runs.len() * 8);
    time_table_payload.extend_from_slice(&0_u32.to_be_bytes());
    time_table_payload
        .extend_from_slice(&u32::try_from(runs.len()).unwrap_or(u32::MAX).to_be_bytes());
    for (count, delta) in runs {
        time_table_payload.extend_from_slice(&count.to_be_bytes());
        time_table_payload.extend_from_slice(&delta.to_be_bytes());
    }
    stbl_p.extend_from_slice(&wrap_box(*b"stts", &time_table_payload));
}

fn push_ctts_box_if_needed(stbl_p: &mut Vec<u8>, samples: &[TrackSampleEntry]) {
    if !samples.iter().any(|s| s.cts_offset_ticks != 0) {
        return;
    }
    let mut cts_runs: Vec<(u32, i32)> = Vec::new();
    for s in samples {
        if let Some(last) = cts_runs.last_mut()
            && last.1 == s.cts_offset_ticks
        {
            last.0 = last.0.saturating_add(1);
        } else {
            cts_runs.push((1, s.cts_offset_ticks));
        }
    }
    let mut comp_offset_payload = Vec::with_capacity(8 + cts_runs.len() * 8);
    comp_offset_payload.extend_from_slice(&FULLBOX_VERSION_1_FLAGS.to_be_bytes());
    comp_offset_payload.extend_from_slice(
        &u32::try_from(cts_runs.len())
            .unwrap_or(u32::MAX)
            .to_be_bytes(),
    );
    for (count, offset) in cts_runs {
        comp_offset_payload.extend_from_slice(&count.to_be_bytes());
        comp_offset_payload.extend_from_slice(&offset.to_be_bytes());
    }
    stbl_p.extend_from_slice(&wrap_box(*b"ctts", &comp_offset_payload));
}

fn build_sample_table_box(
    stsd_box: &[u8],
    samples: &[TrackSampleEntry],
    include_stss: bool,
    include_opus_roll: bool,
    mdat_data_offset: u64,
    use_co64: bool,
) -> Vec<u8> {
    let mut stbl_p = Vec::with_capacity(stsd_box.len() + samples.len() * 16 + 192);
    stbl_p.extend_from_slice(stsd_box);
    push_stts_box(&mut stbl_p, samples);
    push_ctts_box_if_needed(&mut stbl_p, samples);

    if include_stss {
        let sync_indices: Vec<u32> = samples
            .iter()
            .enumerate()
            .filter(|(_, sample)| sample.is_sync)
            .map(|(idx, _)| u32::try_from(idx + 1).unwrap_or(u32::MAX))
            .collect();
        let mut sync_table_payload = Vec::with_capacity(8 + sync_indices.len() * 4);
        sync_table_payload.extend_from_slice(&0_u32.to_be_bytes());
        sync_table_payload.extend_from_slice(
            &u32::try_from(sync_indices.len())
                .unwrap_or(u32::MAX)
                .to_be_bytes(),
        );
        for idx in sync_indices {
            sync_table_payload.extend_from_slice(&idx.to_be_bytes());
        }
        stbl_p.extend_from_slice(&wrap_box(*b"stss", &sync_table_payload));
    }

    let mut chunk_map_payload = Vec::with_capacity(20);
    chunk_map_payload.extend_from_slice(&0_u32.to_be_bytes());
    chunk_map_payload.extend_from_slice(&1_u32.to_be_bytes());
    chunk_map_payload.extend_from_slice(&1_u32.to_be_bytes());
    chunk_map_payload.extend_from_slice(&1_u32.to_be_bytes());
    chunk_map_payload.extend_from_slice(&1_u32.to_be_bytes());
    stbl_p.extend_from_slice(&wrap_box(*b"stsc", &chunk_map_payload));

    let sample_count = u32::try_from(samples.len()).unwrap_or(u32::MAX);
    let mut size_table_payload = Vec::with_capacity(12 + samples.len() * 4);
    size_table_payload.extend_from_slice(&0_u32.to_be_bytes());
    size_table_payload.extend_from_slice(&0_u32.to_be_bytes());
    size_table_payload.extend_from_slice(&sample_count.to_be_bytes());
    for s in samples {
        size_table_payload.extend_from_slice(&s.byte_len.to_be_bytes());
    }
    stbl_p.extend_from_slice(&wrap_box(*b"stsz", &size_table_payload));

    if use_co64 {
        let mut offset64_payload = Vec::with_capacity(8 + samples.len() * 8);
        offset64_payload.extend_from_slice(&0_u32.to_be_bytes());
        offset64_payload.extend_from_slice(&sample_count.to_be_bytes());
        for s in samples {
            offset64_payload.extend_from_slice(&(mdat_data_offset + s.rel_offset).to_be_bytes());
        }
        stbl_p.extend_from_slice(&wrap_box(*b"co64", &offset64_payload));
    } else {
        let mut offset32_payload = Vec::with_capacity(8 + samples.len() * 4);
        offset32_payload.extend_from_slice(&0_u32.to_be_bytes());
        offset32_payload.extend_from_slice(&sample_count.to_be_bytes());
        for s in samples {
            let off32 = u32::try_from(mdat_data_offset + s.rel_offset).unwrap_or(u32::MAX);
            offset32_payload.extend_from_slice(&off32.to_be_bytes());
        }
        stbl_p.extend_from_slice(&wrap_box(*b"stco", &offset32_payload));
    }

    if include_opus_roll {
        push_opus_roll_sample_groups(&mut stbl_p, sample_count, samples);
    }

    wrap_box(*b"stbl", &stbl_p)
}

pub(super) fn push_video_trak_box(
    out: &mut Vec<u8>,
    cfg: &Mp4VideoTrackConfig,
    samples: &[TrackSampleEntry],
    duration_ticks: u64,
    duration_ms: u32,
    mdat_data_offset: u64,
    use_co64: bool,
) {
    let matrix = orientation_matrix(cfg.orientation_degrees);
    let tkhd = build_tkhd_box(1, duration_ms, cfg.width, cfg.height, 0, &matrix);

    let mut vmhd_p = Vec::with_capacity(12);
    vmhd_p.extend_from_slice(&VMHD_FLAGS_NO_LEAN_AHEAD.to_be_bytes());
    vmhd_p.extend_from_slice(&0_u64.to_be_bytes());
    let vmhd = wrap_box(*b"vmhd", &vmhd_p);
    let dinf = build_dinf_box();
    let stsd = build_video_stsd_box(cfg);
    let stbl = build_sample_table_box(&stsd, samples, true, false, mdat_data_offset, use_co64);

    let mut minf_p = Vec::with_capacity(vmhd.len() + dinf.len() + stbl.len());
    minf_p.extend_from_slice(&vmhd);
    minf_p.extend_from_slice(&dinf);
    minf_p.extend_from_slice(&stbl);
    let minf = wrap_box(*b"minf", &minf_p);

    let mdhd = build_mdhd_box(cfg.timescale, duration_ticks);
    let hdlr = build_hdlr_box(*b"vide", b"VideoHandler\0");
    let mut mdia_p = Vec::with_capacity(mdhd.len() + hdlr.len() + minf.len());
    mdia_p.extend_from_slice(&mdhd);
    mdia_p.extend_from_slice(&hdlr);
    mdia_p.extend_from_slice(&minf);
    let mdia = wrap_box(*b"mdia", &mdia_p);

    let mut trak_p = Vec::with_capacity(tkhd.len() + mdia.len());
    trak_p.extend_from_slice(&tkhd);
    trak_p.extend_from_slice(&mdia);
    out.extend_from_slice(&wrap_box(*b"trak", &trak_p));
}

pub(super) fn push_audio_trak_box(
    out: &mut Vec<u8>,
    track: &ResolvedAudioTrack,
    samples: &[TrackSampleEntry],
    duration_ticks: u64,
    duration_ms: u32,
    mdat_data_offset: u64,
    use_co64: bool,
) {
    let matrix = orientation_matrix(0);
    let tkhd = build_tkhd_box(2, duration_ms, 0, 0, VOLUME_FULL_8_8, &matrix);
    let pre_skip = track.pre_skip_samples();
    let edts = (pre_skip > 0 && u64::from(pre_skip) < duration_ticks)
        .then(|| build_edts_pre_skip_box(duration_ms, i32::from(pre_skip)));

    let smhd = wrap_box(*b"smhd", &[0_u8; 8]);
    let dinf = build_dinf_box();
    let stsd = match track {
        ResolvedAudioTrack::AacLc(cfg) => build_aac_stsd_box(cfg),
        ResolvedAudioTrack::Opus {
            channels,
            dops_payload,
            ..
        } => build_opus_stsd_box(*channels, dops_payload),
    };
    let is_opus = track.codec() == Mp4AudioCodec::Opus;
    let stbl = build_sample_table_box(&stsd, samples, false, is_opus, mdat_data_offset, use_co64);

    let mut minf_p = Vec::with_capacity(smhd.len() + dinf.len() + stbl.len());
    minf_p.extend_from_slice(&smhd);
    minf_p.extend_from_slice(&dinf);
    minf_p.extend_from_slice(&stbl);
    let minf = wrap_box(*b"minf", &minf_p);

    let mdhd = build_mdhd_box(track.timescale(), duration_ticks);
    let hdlr = build_hdlr_box(*b"soun", b"SoundHandler\0");
    let mut mdia_p = Vec::with_capacity(mdhd.len() + hdlr.len() + minf.len());
    mdia_p.extend_from_slice(&mdhd);
    mdia_p.extend_from_slice(&hdlr);
    mdia_p.extend_from_slice(&minf);
    let mdia = wrap_box(*b"mdia", &mdia_p);

    let edts_len = edts.as_ref().map_or(0, Vec::len);
    let mut trak_p = Vec::with_capacity(tkhd.len() + edts_len + mdia.len());
    trak_p.extend_from_slice(&tkhd);
    if let Some(ref edts_box) = edts {
        trak_p.extend_from_slice(edts_box);
    }
    trak_p.extend_from_slice(&mdia);
    out.extend_from_slice(&wrap_box(*b"trak", &trak_p));
}
