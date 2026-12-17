use super::*;
use crate::{inspect_mp4_boxes, scrub_isobmff_bytes_for_share};

#[test]
fn muxes_annex_b_video_and_aac_audio_into_fast_start_scrubbable_mp4() {
    let mut muxer = Mp4Muxer::new(Mp4VideoTrackConfig {
        width: 1280,
        height: 720,
        timescale: 24_000,
        orientation_degrees: 0,
        avcc: Vec::new(),
        colr_box: None,
    })
    .expect("valid video config");
    muxer
        .set_audio_track(Mp4AudioTrackConfig {
            sample_rate_hz: 48_000,
            channels: 2,
            audio_specific_config: Vec::new(),
        })
        .expect("valid audio config");

    let annex_b_idr = [
        0, 0, 0, 1, 0x67, 0x64, 0x00, 0x1F, 0xAC, // SPS
        0, 0, 0, 1, 0x68, 0xEB, 0xE3, 0xCB, // PPS
        0, 0, 0, 1, 0x65, 0x88, 0x84, 0x21, // IDR slice
    ];
    let annex_b_p = [0, 0, 0, 1, 0x41, 0x9A, 0x22, 0x11];
    muxer
        .push_video_sample(&annex_b_idr, 1_000, 0, true)
        .expect("push keyframe");
    muxer
        .push_video_sample(&annex_b_p, 1_000, 0, false)
        .expect("push p-frame");
    muxer
        .push_audio_sample(&[0x21, 0x10, 0x04, 0x60, 0x8C, 0x1C], 1_024)
        .expect("push aac packet");

    let mp4 = muxer.finalize().expect("finalize mp4");
    let boxes = inspect_mp4_boxes(&mp4);
    assert_eq!(boxes.len(), 3);
    assert_eq!(&boxes[0].fourcc, b"ftyp");
    assert_eq!(&boxes[1].fourcc, b"moov");
    assert_eq!(&boxes[2].fourcc, b"mdat");

    let scrubbed = scrub_isobmff_bytes_for_share(&mp4).expect("strict isobmff scrub");
    assert_eq!(scrubbed.len(), mp4.len());
}

#[test]
fn muxes_opus_in_mp4_with_dops_roll_group_and_edts_scrubbable() {
    let mut opus_head = Vec::with_capacity(19);
    opus_head.extend_from_slice(b"OpusHead");
    opus_head.push(1); // Ogg version 1
    opus_head.push(2); // stereo
    opus_head.extend_from_slice(&384_u16.to_le_bytes()); // LE pre-skip -> must convert to BE
    opus_head.extend_from_slice(&44_100_u32.to_le_bytes()); // LE input sr -> must convert to BE
    opus_head.extend_from_slice(&(-128_i16).to_le_bytes()); // LE output gain -> must convert to BE
    opus_head.push(0); // mapping family 0

    let mut muxer = Mp4Muxer::new(Mp4VideoTrackConfig {
        width: 1280,
        height: 720,
        timescale: 90_000,
        orientation_degrees: 0,
        avcc: vec![1, 0x64, 0x00, 0x28, 0xFF, 0xE0, 0x00],
        colr_box: None,
    })
    .expect("valid video config");
    muxer
        .set_opus_audio_track(&Mp4OpusTrackConfig {
            input_sample_rate_hz: 48_000,
            channels: 2,
            pre_skip_samples: 0,
            codec_description: opus_head,
        })
        .expect("valid opus track");

    let sample_idr = [0, 0, 0, 5, 0x65, 0x88, 0x84, 0x21, 0x10];
    // Opus packet deliberately starting with 0xFF 0xF1 must NOT be ADTS-stripped.
    let opus_pkt = [0xFF, 0xF1, 0x50, 0x80, 0x01, 0x5F, 0xFC, 0xAA, 0xBB, 0xCC];
    muxer
        .push_video_sample(&sample_idr, 3_750, 0, true)
        .expect("push video");
    muxer
        .push_audio_sample(&opus_pkt, 960)
        .expect("push opus packet");

    let mp4 = muxer.finalize().expect("finalize opus mp4");
    assert!(mp4.windows(4).any(|w| w == b"Opus"));
    assert!(mp4.windows(4).any(|w| w == b"dOps"));
    assert!(mp4.windows(4).any(|w| w == b"roll"));
    assert!(mp4.windows(4).any(|w| w == b"elst"));
    assert!(mp4.windows(opus_pkt.len()).any(|w| w == opus_pkt));

    // Confirm LE -> BE conversion inside `dOps`.
    let dops_pos = mp4
        .windows(4)
        .position(|w| w == b"dOps")
        .expect("dOps box present");
    let dops = &mp4[dops_pos + 4..dops_pos + 4 + 11];
    assert_eq!(dops[0], 0); // dOps version 0
    assert_eq!(dops[1], 2); // stereo
    assert_eq!(u16::from_be_bytes([dops[2], dops[3]]), 384);
    assert_eq!(
        u32::from_be_bytes([dops[4], dops[5], dops[6], dops[7]]),
        44_100
    );
    assert_eq!(i16::from_be_bytes([dops[8], dops[9]]), -128);
    assert_eq!(dops[10], 0);

    let scrubbed = scrub_isobmff_bytes_for_share(&mp4).expect("strict isobmff scrub for opus");
    assert_eq!(scrubbed.len(), mp4.len());
}

#[test]
fn synthesizes_multichannel_vorbis_mapping_dops() {
    let expected: [(u16, u8, u8, &[u8]); 6] = [
        (3, 2, 1, &[0, 2, 1]),
        (4, 2, 2, &[0, 1, 2, 3]),
        (5, 3, 2, &[0, 4, 1, 2, 3]),
        (6, 4, 2, &[0, 4, 1, 2, 3, 5]),
        (7, 4, 3, &[0, 4, 1, 2, 3, 5, 6]),
        (8, 5, 3, &[0, 6, 1, 2, 3, 4, 5, 7]),
    ];
    for (ch, streams, coupled, map) in expected {
        let dops = build_opus_specific_box_payload(&Mp4OpusTrackConfig {
            input_sample_rate_hz: 48_000,
            channels: ch,
            pre_skip_samples: 312,
            codec_description: Vec::new(),
        });
        assert_eq!(dops.len(), 13 + usize::from(ch), "ch={ch}");
        assert_eq!(dops[1], u8::try_from(ch).unwrap_or(0), "ch={ch}");
        assert_eq!(dops[10], 1, "Vorbis family for ch={ch}");
        assert_eq!(dops[11], streams, "streams for ch={ch}");
        assert_eq!(dops[12], coupled, "coupled for ch={ch}");
        assert_eq!(&dops[13..], map, "mapping table for ch={ch}");
    }
}

#[test]
fn computes_dynamic_opus_roll_distance_for_10ms_and_40ms_packets() {
    for (packet_ticks, expected_roll) in [(480_u32, -8_i16), (960, -4), (1_920, -2)] {
        let mut muxer = Mp4Muxer::new(Mp4VideoTrackConfig {
            width: 320,
            height: 180,
            timescale: 90_000,
            orientation_degrees: 0,
            avcc: vec![1, 0x64, 0x00, 0x28, 0xFF, 0xE0, 0x00],
            colr_box: None,
        })
        .expect("video cfg");
        muxer
            .set_opus_audio_track(&Mp4OpusTrackConfig {
                input_sample_rate_hz: 48_000,
                channels: 2,
                pre_skip_samples: 312,
                codec_description: Vec::new(),
            })
            .expect("opus cfg");
        muxer
            .push_video_sample(&[0, 0, 0, 5, 0x65, 1, 2, 3, 4], 3_750, 0, true)
            .expect("video");
        muxer
            .push_audio_sample(&[0xFC, 0x01, 0x02], packet_ticks)
            .expect("audio");
        let mp4 = muxer.finalize().expect("finalize");
        let sgpd_pos = mp4
            .windows(4)
            .position(|w| w == b"sgpd")
            .expect("sgpd present");
        let roll_offset = sgpd_pos + 4 + 4 + 4 + 4 + 4;
        let roll = i16::from_be_bytes([mp4[roll_offset], mp4[roll_offset + 1]]);
        assert_eq!(roll, expected_roll, "packet_ticks={packet_ticks}");
    }
}

#[test]
fn preserves_avc_length_prefixed_sample_starting_with_00_00_01() {
    let mut avc_p_frame = vec![0x00, 0x00, 0x01, 0x2C, 0x41];
    avc_p_frame.resize(4 + 0x12C, 0xAB);
    let mut muxer = Mp4Muxer::new(Mp4VideoTrackConfig {
        width: 1280,
        height: 720,
        timescale: 90_000,
        orientation_degrees: 0,
        avcc: vec![1, 0x64, 0x00, 0x28, 0xFF, 0xE0, 0x00],
        colr_box: None,
    })
    .expect("valid video config");
    muxer
        .push_video_sample(&avc_p_frame, 3_750, 0, false)
        .expect("push 300-byte avc sample");
    let mp4 = muxer.finalize().expect("finalize mp4");
    assert!(
        mp4.windows(avc_p_frame.len()).any(|w| w == avc_p_frame),
        "256..=511 byte length-prefixed AVC sample must not be corrupted as Annex-B"
    );
}

#[test]
fn strips_only_length_matched_adts_headers() {
    let raw_aac = [0xFF, 0xF1, 0x50, 0x80, 0x01, 0x7F, 0xFC, 0x21, 0x10, 0x04];
    assert_eq!(strip_adts_header_if_present(&raw_aac), &raw_aac);

    let payload = [0x21_u8, 0x10, 0x04];
    let total = u16::try_from(7 + payload.len()).expect("ADTS frame length fits in u16");
    let adts = [
        0xFF,
        0xF1,
        0x50,
        0x80 | ((total >> 11).to_le_bytes()[0] & 0x03),
        (total >> 3).to_le_bytes()[0],
        ((total.to_le_bytes()[0] & 0x07) << 5) | 0x1F,
        0xFC,
        payload[0],
        payload[1],
        payload[2],
    ];
    assert_eq!(strip_adts_header_if_present(&adts), &payload);
}
