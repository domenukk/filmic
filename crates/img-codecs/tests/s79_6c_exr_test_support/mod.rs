//! Shared synthetic HDR scene generators and raw `OpenEXR` 2.0 binary header/chunk craft helpers
//! for `s79_6c_exr_test`.

#![cfg(feature = "exr")]

use std::io::Cursor;

use exr::{
    compression::Compression,
    image::{
        AnyChannel, AnyChannels, Blocks, Encoding, FlatSamples, Image, Layer, Levels, RipMaps,
        write::WritableImage as _,
    },
    math::{RoundingMode, Vec2},
    meta::{
        attribute::{LineOrder, Text},
        compute_level_count,
        header::LayerAttributes,
        mip_map_levels, rip_map_levels,
    },
    prelude::{SmallVec, f16},
};
use img_codecs::EXR_MAGIC_BYTES;

pub const EXTREME_HDR_VAL: f32 = 120_000.0;

pub fn build_hdr_signed_scene(width: u32, height: u32) -> Vec<[f32; 3]> {
    let cols = width as usize;
    let rows = height as usize;
    let mut pixels = Vec::with_capacity(cols * rows);
    for row in 0..rows {
        for col in 0..cols {
            let idx = row * cols + col;
            let px = match idx {
                0 => [-0.375, -0.125, -12.5],
                1 => [0.0, 0.18, 1.0],
                2 => [4.25, 18.75, 128.5],
                3 => [42_000.0, 12_345.0, -3_210.0],
                4 => [EXTREME_HDR_VAL, -EXTREME_HDR_VAL, 0.5],
                _ => {
                    let fx = f32::from(u16::try_from(col).expect("col fits u16"))
                        / f32::from(u16::try_from(cols).expect("cols fits u16"));
                    let fy = f32::from(u16::try_from(row).expect("row fits u16"))
                        / f32::from(u16::try_from(rows).expect("rows fits u16"));
                    let red = (fx * 6.5) - 0.5;
                    let green = (fy * 12.0) + 0.02;
                    let blue = ((fx + fy) * 3.25) - 0.25;
                    [red, green, blue]
                }
            };
            pixels.push(px);
        }
    }
    pixels
}

pub fn patch_exr_data_window_max(bytes: &mut [u8], new_max_x: i32, new_max_y: i32) -> bool {
    const NEEDLE: &[u8] = b"dataWindow\0box2i\0";
    const CHUNK_NEEDLE: &[u8] = b"chunkCount\0int\0";
    let Some(pos) = bytes.windows(NEEDLE.len()).position(|w| w == NEEDLE) else {
        return false;
    };
    let box_start = pos + NEEDLE.len() + 4;
    if box_start + 16 > bytes.len() {
        return false;
    }
    bytes[box_start..box_start + 4].copy_from_slice(&0_i32.to_le_bytes());
    bytes[box_start + 4..box_start + 8].copy_from_slice(&0_i32.to_le_bytes());
    bytes[box_start + 8..box_start + 12].copy_from_slice(&new_max_x.to_le_bytes());
    bytes[box_start + 12..box_start + 16].copy_from_slice(&new_max_y.to_le_bytes());

    if let Some(chunk_pos) = bytes
        .windows(CHUNK_NEEDLE.len())
        .position(|w| w == CHUNK_NEEDLE)
    {
        let val_start = chunk_pos + CHUNK_NEEDLE.len() + 4;
        if val_start + 4 <= bytes.len() {
            let height_u32 =
                u32::try_from(new_max_y.saturating_add(1).max(1)).expect("height fits u32");
            let zip16_chunks =
                i32::try_from(height_u32.div_ceil(16)).expect("zip16 chunk count fits i32");
            bytes[val_start..val_start + 4].copy_from_slice(&zip16_chunks.to_le_bytes());
        }
    }
    true
}

pub fn push_exr_attr(buf: &mut Vec<u8>, name: &[u8], kind: &[u8], payload: &[u8]) {
    buf.extend_from_slice(name);
    buf.push(0);
    buf.extend_from_slice(kind);
    buf.push(0);
    let len_i32 = i32::try_from(payload.len()).expect("test attribute length fits i32");
    buf.extend_from_slice(&len_i32.to_le_bytes());
    buf.extend_from_slice(payload);
}

pub fn single_channel_chlist(name: &[u8], pixel_type: i32) -> Vec<u8> {
    let mut ch = Vec::new();
    ch.extend_from_slice(name);
    ch.push(0);
    ch.extend_from_slice(&pixel_type.to_le_bytes());
    ch.push(0);
    ch.extend_from_slice(&[0_u8; 3]);
    ch.extend_from_slice(&1_i32.to_le_bytes());
    ch.extend_from_slice(&1_i32.to_le_bytes());
    ch.push(0);
    ch
}

pub fn push_raw_part_header(
    buf: &mut Vec<u8>,
    name: Option<&[u8]>,
    chlist: &[u8],
    dims: (i32, i32),
    tile_dims: Option<(u32, u32)>,
    compression: u8,
    extra_attr: Option<(&[u8], &[u8], &[u8])>,
) {
    if let Some(part_name) = name {
        push_exr_attr(buf, b"name", b"string", part_name);
        let block_ty = if tile_dims.is_some() {
            b"tiledimage".as_slice()
        } else {
            b"scanlineimage".as_slice()
        };
        push_exr_attr(buf, b"type", b"string", block_ty);
    }
    push_exr_attr(buf, b"channels", b"chlist", chlist);
    push_exr_attr(buf, b"compression", b"compression", &[compression]);
    let mut box2i = Vec::with_capacity(16);
    box2i.extend_from_slice(&0_i32.to_le_bytes());
    box2i.extend_from_slice(&0_i32.to_le_bytes());
    box2i.extend_from_slice(&(dims.0 - 1).to_le_bytes());
    box2i.extend_from_slice(&(dims.1 - 1).to_le_bytes());
    push_exr_attr(buf, b"dataWindow", b"box2i", &box2i);
    push_exr_attr(buf, b"displayWindow", b"box2i", &box2i);
    push_exr_attr(buf, b"lineOrder", b"lineOrder", &[0_u8]);
    push_exr_attr(buf, b"pixelAspectRatio", b"float", &1.0_f32.to_le_bytes());
    push_exr_attr(buf, b"screenWindowCenter", b"v2f", &[0_u8; 8]);
    push_exr_attr(buf, b"screenWindowWidth", b"float", &1.0_f32.to_le_bytes());
    if let Some((tw, th)) = tile_dims {
        let mut tiledesc = [0_u8; 9];
        tiledesc[0..4].copy_from_slice(&tw.to_le_bytes());
        tiledesc[4..8].copy_from_slice(&th.to_le_bytes());
        push_exr_attr(buf, b"tiles", b"tiledesc", &tiledesc);
    }
    if let Some((attr_name, attr_type, attr_val)) = extra_attr {
        push_exr_attr(buf, attr_name, attr_type, attr_val);
    }
    buf.push(0);
}

pub fn craft_raw_tiled_y_half_exr(
    width: i32,
    height: i32,
    tile_w: u32,
    tile_h: u32,
    level_mode: u8,
    compression: u8,
) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&EXR_MAGIC_BYTES);
    let version_flags: u32 = 2 | (1 << 9);
    buf.extend_from_slice(&version_flags.to_le_bytes());
    let y_ch = single_channel_chlist(b"Y", 1);
    push_exr_attr(&mut buf, b"channels", b"chlist", &y_ch);
    push_exr_attr(&mut buf, b"compression", b"compression", &[compression]);

    let mut box2i = Vec::with_capacity(16);
    box2i.extend_from_slice(&0_i32.to_le_bytes());
    box2i.extend_from_slice(&0_i32.to_le_bytes());
    box2i.extend_from_slice(&(width - 1).to_le_bytes());
    box2i.extend_from_slice(&(height - 1).to_le_bytes());
    push_exr_attr(&mut buf, b"dataWindow", b"box2i", &box2i);
    push_exr_attr(&mut buf, b"displayWindow", b"box2i", &box2i);
    push_exr_attr(&mut buf, b"lineOrder", b"lineOrder", &[0_u8]);
    push_exr_attr(
        &mut buf,
        b"pixelAspectRatio",
        b"float",
        &1.0_f32.to_le_bytes(),
    );
    push_exr_attr(&mut buf, b"screenWindowCenter", b"v2f", &[0_u8; 8]);
    push_exr_attr(
        &mut buf,
        b"screenWindowWidth",
        b"float",
        &1.0_f32.to_le_bytes(),
    );
    let mut tiledesc = [0_u8; 9];
    tiledesc[0..4].copy_from_slice(&tile_w.to_le_bytes());
    tiledesc[4..8].copy_from_slice(&tile_h.to_le_bytes());
    tiledesc[8] = level_mode;
    push_exr_attr(&mut buf, b"tiles", b"tiledesc", &tiledesc);
    buf.push(0);

    let offset_after_table = u64::try_from(buf.len() + 8).expect("offset fits u64");
    buf.extend_from_slice(&offset_after_table.to_le_bytes());
    buf
}

/// Extracts one real `ZIP16`-compressed chunk payload from a valid small `Y` `HALF` EXR for
/// crafting realistic duplicate-offset-table attack fixtures.
pub fn extract_single_zip16_y_half_chunk(width: usize, height: usize, tiled: bool) -> Vec<u8> {
    let encoding = Encoding {
        compression: Compression::ZIP16,
        blocks: if tiled {
            Blocks::Tiles(Vec2(width, height))
        } else {
            Blocks::ScanLines
        },
        line_order: LineOrder::Increasing,
    };
    let layer = Layer::new(
        (width, height),
        LayerAttributes::default(),
        encoding,
        AnyChannels::sort(SmallVec::from_vec(vec![AnyChannel::new(
            Text::from("Y"),
            FlatSamples::F16(vec![f16::ZERO; width * height]),
        )])),
    );
    let mut raw = Cursor::new(Vec::new());
    Image::from_layer(layer)
        .write()
        .non_parallel()
        .to_buffered(&mut raw)
        .expect("encode seed ZIP16 chunk");
    let bytes = raw.into_inner();
    // Walk past single-part header terminator (`0x00` right after last attribute) to offset table.
    let mut cur = 8_usize;
    while bytes[cur] != 0 {
        while bytes[cur] != 0 {
            cur += 1;
        }
        cur += 1;
        while bytes[cur] != 0 {
            cur += 1;
        }
        cur += 1;
        let len = i32::from_le_bytes([bytes[cur], bytes[cur + 1], bytes[cur + 2], bytes[cur + 3]]);
        cur += 4 + usize::try_from(len).expect("positive attr len");
    }
    cur += 1;
    let chunk_off = usize::try_from(u64::from_le_bytes([
        bytes[cur],
        bytes[cur + 1],
        bytes[cur + 2],
        bytes[cur + 3],
        bytes[cur + 4],
        bytes[cur + 5],
        bytes[cur + 6],
        bytes[cur + 7],
    ]))
    .expect("chunk offset fits usize");
    bytes[chunk_off..].to_vec()
}

/// Crafts a hostile `16x16` `Y` `HALF` EXR carrying a `DwaHeader` payload with attacker-chosen
/// `unknown_uncompressed_size` and `dc_count` under `DWAA (8)`, `DWAB (9)`, or `HTJ2K (10/11)`.
pub fn craft_dwa_or_htj2k_exr(
    comp_code: u8,
    tiled: bool,
    unknown_uncompressed_size: i64,
    dc_count: i64,
) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&EXR_MAGIC_BYTES);
    let flags: u32 = if tiled { 2 | (1 << 9) } else { 2 };
    buf.extend_from_slice(&flags.to_le_bytes());
    let y_ch = single_channel_chlist(b"Y", 1);
    let tile_dims = if tiled { Some((16_u32, 16_u32)) } else { None };
    push_raw_part_header(&mut buf, None, &y_ch, (16, 16), tile_dims, comp_code, None);

    // 1 chunk offset pointing immediately after the 8-byte offset table.
    let chunk_off = u64::try_from(buf.len() + 8).expect("offset fits u64");
    buf.extend_from_slice(&chunk_off.to_le_bytes());

    // Build an 88-byte `DwaHeader` (version=2 + 10 i64 fields) with attacker sizes.
    let mut dwa_payload = Vec::with_capacity(88);
    dwa_payload.extend_from_slice(&2_i64.to_le_bytes()); // version
    dwa_payload.extend_from_slice(&unknown_uncompressed_size.to_le_bytes());
    dwa_payload.extend_from_slice(&0_i64.to_le_bytes()); // unknown_compressed_size
    dwa_payload.extend_from_slice(&0_i64.to_le_bytes()); // ac_compressed_size
    dwa_payload.extend_from_slice(&0_i64.to_le_bytes()); // dc_compressed_size
    dwa_payload.extend_from_slice(&0_i64.to_le_bytes()); // rle_compressed_size
    dwa_payload.extend_from_slice(&0_i64.to_le_bytes()); // rle_uncompressed_size
    dwa_payload.extend_from_slice(&0_i64.to_le_bytes()); // rle_raw_size
    dwa_payload.extend_from_slice(&0_i64.to_le_bytes()); // ac_count
    dwa_payload.extend_from_slice(&dc_count.to_le_bytes());
    dwa_payload.extend_from_slice(&0_i64.to_le_bytes()); // ac_compression

    if tiled {
        buf.extend_from_slice(&[0_u8; 16]); // tx, ty, lx, ly
    } else {
        buf.extend_from_slice(&0_i32.to_le_bytes()); // y = 0
    }
    let payload_len = i32::try_from(dwa_payload.len()).expect("dwa payload len fits i32");
    buf.extend_from_slice(&payload_len.to_le_bytes());
    buf.extend_from_slice(&dwa_payload);
    buf
}

/// Crafts the Round-4 parser-differential bomb: single-part `6400x6400` `Y` `HALF` `ZIP16` with
/// `version_flags = 2 | (1 << 11)` (`EXR_FLAG_NON_IMAGE_DEEP`) and NO `type` attribute.
pub fn craft_deep_flag_parser_differential_exr() -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&EXR_MAGIC_BYTES);
    let flags: u32 = 2 | (1 << 11);
    buf.extend_from_slice(&flags.to_le_bytes());
    let y_ch = single_channel_chlist(b"Y", 1);
    push_raw_part_header(&mut buf, None, &y_ch, (6_400, 6_400), None, 3, None);
    let past_eof = u64::try_from(buf.len() + 400 * 8).expect("offset fits u64");
    for _ in 0..400 {
        buf.extend_from_slice(&past_eof.to_le_bytes());
    }
    buf
}

/// Crafts a multi-part EXR declaring a deep flag or `type = "deepscanline"` / `"deeptile"`.
pub fn craft_deep_multipart_exr(set_deep_flag: bool, part_type: &[u8]) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&EXR_MAGIC_BYTES);
    let flags: u32 = 2 | (1 << 12) | if set_deep_flag { 1 << 11 } else { 0 };
    buf.extend_from_slice(&flags.to_le_bytes());
    let y_ch = single_channel_chlist(b"Y", 1);
    push_exr_attr(&mut buf, b"name", b"string", b"deep_layer");
    push_exr_attr(&mut buf, b"type", b"string", part_type);
    push_exr_attr(&mut buf, b"channels", b"chlist", &y_ch);
    push_exr_attr(&mut buf, b"compression", b"compression", &[0_u8]);
    let mut box2i = Vec::with_capacity(16);
    box2i.extend_from_slice(&0_i32.to_le_bytes());
    box2i.extend_from_slice(&0_i32.to_le_bytes());
    box2i.extend_from_slice(&3_i32.to_le_bytes());
    box2i.extend_from_slice(&3_i32.to_le_bytes());
    push_exr_attr(&mut buf, b"dataWindow", b"box2i", &box2i);
    push_exr_attr(&mut buf, b"displayWindow", b"box2i", &box2i);
    push_exr_attr(&mut buf, b"lineOrder", b"lineOrder", &[0_u8]);
    push_exr_attr(
        &mut buf,
        b"pixelAspectRatio",
        b"float",
        &1.0_f32.to_le_bytes(),
    );
    push_exr_attr(&mut buf, b"screenWindowCenter", b"v2f", &[0_u8; 8]);
    push_exr_attr(
        &mut buf,
        b"screenWindowWidth",
        b"float",
        &1.0_f32.to_le_bytes(),
    );
    if part_type == b"deeptile" {
        let mut tiledesc = [0_u8; 9];
        tiledesc[0..4].copy_from_slice(&4_u32.to_le_bytes());
        tiledesc[4..8].copy_from_slice(&4_u32.to_le_bytes());
        push_exr_attr(&mut buf, b"tiles", b"tiledesc", &tiledesc);
    }
    buf.push(0); // end of part 0
    buf.push(0); // end of multi-part headers
    buf
}

/// Crafts a single-tile `RLE` overshoot bomb: misaligned `[126, 0]` (`127` B) followed by repeated
/// `[127, 0]` (`128` B) tokens designed to jump past `expected_byte_size` in upstream `exr 1.74.3`'s
/// `!=` loop and expand `64x`.
pub fn craft_rle_overshoot_tile_exr(
    side: u32,
    channel_count: usize,
    pixel_type: i32,
    extra_overshoot_pairs: usize,
) -> Vec<u8> {
    let mut chlist = Vec::new();
    for ch_idx in 0..channel_count {
        let name = if ch_idx == 0 {
            "Y".to_owned()
        } else {
            format!("Z{ch_idx:02}")
        };
        chlist.extend_from_slice(name.as_bytes());
        chlist.push(0);
        chlist.extend_from_slice(&pixel_type.to_le_bytes());
        chlist.push(0);
        chlist.extend_from_slice(&[0_u8; 3]);
        chlist.extend_from_slice(&1_i32.to_le_bytes());
        chlist.extend_from_slice(&1_i32.to_le_bytes());
    }
    chlist.push(0);

    let bpp: usize = if pixel_type == 1 { 2 } else { 4 } * channel_count;
    let expected_bytes = (side as usize) * (side as usize) * bpp;
    // Start with `[126, 0]` = 127 B (misaligned mod 128), then enough `[127, 0]` = 128 B pairs
    // to jump strictly past `expected_bytes` + `extra_overshoot_pairs`.
    let pairs_to_pass = (expected_bytes / 128) + 1 + extra_overshoot_pairs;
    let mut rle_payload = Vec::with_capacity(2 + pairs_to_pass * 2);
    rle_payload.extend_from_slice(&[126_u8, 0]);
    for _ in 0..pairs_to_pass {
        rle_payload.extend_from_slice(&[127_u8, 0]);
    }
    assert!(
        rle_payload.len() < expected_bytes,
        "RLE overshoot bomb must stay strictly smaller than raw block to bypass raw fallback"
    );

    let mut buf = Vec::new();
    buf.extend_from_slice(&EXR_MAGIC_BYTES);
    let flags: u32 = 2 | (1 << 9);
    buf.extend_from_slice(&flags.to_le_bytes());
    let side_i32 = i32::try_from(side).expect("side fits i32");
    push_raw_part_header(
        &mut buf,
        None,
        &chlist,
        (side_i32, side_i32),
        Some((side, side)),
        1, // RLE
        None,
    );
    let chunk_off = u64::try_from(buf.len() + 8).expect("offset fits u64");
    buf.extend_from_slice(&chunk_off.to_le_bytes());
    buf.extend_from_slice(&[0_u8; 16]); // tx=0, ty=0, lx=0, ly=0
    let data_len = i32::try_from(rle_payload.len()).expect("rle payload fits i32");
    buf.extend_from_slice(&data_len.to_le_bytes());
    buf.extend_from_slice(&rle_payload);
    buf
}

/// Encodes a valid `RLE` tiled `MipMap` or `RipMap` RGB `f32` EXR on arbitrary (including odd)
/// dimensions with the requested [`RoundingMode`].
pub fn encode_rle_mip_or_rip_exr(
    width: usize,
    height: usize,
    tile_size: usize,
    ripmap: bool,
    rounding_mode: RoundingMode,
) -> Vec<u8> {
    let full_size = Vec2(width, height);
    let make_levels = |fill: f32| -> Levels<FlatSamples> {
        if ripmap {
            let levels: Vec<FlatSamples> = rip_map_levels(rounding_mode, full_size)
                .map(|(_, sz)| FlatSamples::F32(vec![fill; sz.area()]))
                .collect();
            let lx = compute_level_count(rounding_mode, width);
            let ly = compute_level_count(rounding_mode, height);
            Levels::Rip {
                rounding_mode,
                level_data: RipMaps {
                    map_data: levels,
                    level_count: Vec2(lx, ly),
                },
            }
        } else {
            let levels: Vec<FlatSamples> = mip_map_levels(rounding_mode, full_size)
                .map(|(_, sz)| FlatSamples::F32(vec![fill; sz.area()]))
                .collect();
            Levels::Mip {
                rounding_mode,
                level_data: levels,
            }
        }
    };
    let channels = AnyChannels::sort(SmallVec::from_vec(vec![
        AnyChannel::new("R", make_levels(1.5)),
        AnyChannel::new("G", make_levels(-0.25)),
        AnyChannel::new("B", make_levels(4.25)),
    ]));
    let layer = Layer::new(
        full_size,
        LayerAttributes::default(),
        Encoding {
            compression: Compression::RLE,
            blocks: Blocks::Tiles(Vec2(tile_size, tile_size)),
            line_order: LineOrder::Unspecified,
        },
        channels,
    );
    let mut raw = Cursor::new(Vec::new());
    Image::from_layer(layer)
        .write()
        .non_parallel()
        .to_buffered(&mut raw)
        .expect("write RLE mip/rip EXR");
    raw.into_inner()
}

/// Crafts a single-part `RLE` `128x2` `Y` `HALF` scanline EXR with configurable inter-chunk gaps
/// (`1..=15` bytes trigger upstream `exr 1.74.3` `Tracking::seek_read_to` double-increment desync).
pub fn craft_single_part_short_seek_gap_rle_exr(
    gap_before_c0: usize,
    gap_before_c1: usize,
) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&EXR_MAGIC_BYTES);
    buf.extend_from_slice(&2_u32.to_le_bytes());
    let y_ch = single_channel_chlist(b"Y", 1);
    push_raw_part_header(&mut buf, None, &y_ch, (128, 2), None, 1, None);
    let ot_pos = buf.len();
    buf.extend_from_slice(&[0_u8; 16]); // 2 chunk offsets

    buf.resize(buf.len() + gap_before_c0, 0);
    let c0_off = u64::try_from(buf.len()).expect("c0 offset fits u64");
    buf.extend_from_slice(&0_i32.to_le_bytes()); // y = 0
    buf.extend_from_slice(&4_i32.to_le_bytes()); // 4 B RLE -> 256 B
    buf.extend_from_slice(&[127_u8, 0, 127, 0]);

    buf.resize(buf.len() + gap_before_c1, 0);
    let c1_off = u64::try_from(buf.len()).expect("c1 offset fits u64");
    buf.extend_from_slice(&1_i32.to_le_bytes()); // y = 1
    buf.extend_from_slice(&4_i32.to_le_bytes()); // 4 B RLE -> 256 B
    buf.extend_from_slice(&[127_u8, 0, 127, 0]);

    buf[ot_pos..ot_pos + 8].copy_from_slice(&c0_off.to_le_bytes());
    buf[ot_pos + 8..ot_pos + 16].copy_from_slice(&c1_off.to_le_bytes());
    buf
}

/// Crafts a zero-gap, zero-trailing-byte multi-part EXR whose unselected Part 0 is `14` bytes
/// (`1x1` `Z` `HALF`, `4` part + `4` y + `4` size + `2` data), optionally followed by an `18`-byte
/// unselected Part 1 (`3x1` `Z` `HALF`) before the final `Y` `HALF` `RLE` beauty part.
pub fn craft_multipart_14b_zero_gap_desync_exr(three_parts: bool) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&EXR_MAGIC_BYTES);
    let flags: u32 = 2 | (1 << 12);
    buf.extend_from_slice(&flags.to_le_bytes());

    let z_ch = single_channel_chlist(b"Z", 1);
    let y_ch = single_channel_chlist(b"Y", 1);
    let one_chunk = 1_i32.to_le_bytes();
    let two_chunks = 2_i32.to_le_bytes();

    push_raw_part_header(
        &mut buf,
        Some(b"depth0"),
        &z_ch,
        (1, 1),
        None,
        0,
        Some((b"chunkCount", b"int", &one_chunk)),
    );
    if three_parts {
        push_raw_part_header(
            &mut buf,
            Some(b"depth1"),
            &z_ch,
            (3, 1),
            None,
            0,
            Some((b"chunkCount", b"int", &one_chunk)),
        );
    }
    push_raw_part_header(
        &mut buf,
        Some(b"beauty"),
        &y_ch,
        (128, 2),
        None,
        1,
        Some((b"chunkCount", b"int", &two_chunks)),
    );
    buf.push(0); // multi-part headers end

    let total_chunks = if three_parts { 4_usize } else { 3_usize };
    let ot_pos = buf.len();
    buf.resize(ot_pos + total_chunks * 8, 0);
    let mut offsets: Vec<u64> = Vec::with_capacity(total_chunks);

    // Part 0: 14 B (`4` part + `4` y + `4` size + `2` data).
    offsets.push(u64::try_from(buf.len()).expect("part 0 offset fits u64"));
    buf.extend_from_slice(&0_i32.to_le_bytes());
    buf.extend_from_slice(&0_i32.to_le_bytes());
    buf.extend_from_slice(&2_i32.to_le_bytes());
    buf.extend_from_slice(&[0_u8; 2]);

    let beauty_part_idx = if three_parts {
        // Part 1: 18 B (`4` part + `4` y + `4` size + `6` data).
        offsets.push(u64::try_from(buf.len()).expect("part 1 offset fits u64"));
        buf.extend_from_slice(&1_i32.to_le_bytes());
        buf.extend_from_slice(&0_i32.to_le_bytes());
        buf.extend_from_slice(&6_i32.to_le_bytes());
        buf.extend_from_slice(&[0_u8; 6]);
        2_i32
    } else {
        1_i32
    };

    // Beauty part: 2 valid RLE scanlines (`128x2` Y HALF).
    for row in 0..2_i32 {
        offsets.push(u64::try_from(buf.len()).expect("beauty offset fits u64"));
        buf.extend_from_slice(&beauty_part_idx.to_le_bytes());
        buf.extend_from_slice(&row.to_le_bytes());
        buf.extend_from_slice(&4_i32.to_le_bytes());
        buf.extend_from_slice(&[127_u8, 0, 127, 0]);
    }

    for (idx, off) in offsets.into_iter().enumerate() {
        let start = ot_pos + idx * 8;
        buf[start..start + 8].copy_from_slice(&off.to_le_bytes());
    }
    buf
}

/// Crafts a single-tile `ZIP16` (`comp = 3`) `16x16` `Y` `HALF` EXR whose tile chunk declares an
/// out-of-range `tx = i32::MAX` (which overflows `tx * tile_w` on 32-bit `wasm32` in `exr 1.74.3`).
pub fn craft_non_rle_bad_tile_coord_exr() -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&EXR_MAGIC_BYTES);
    let flags: u32 = 2 | (1 << 9);
    buf.extend_from_slice(&flags.to_le_bytes());
    let y_ch = single_channel_chlist(b"Y", 1);
    push_raw_part_header(&mut buf, None, &y_ch, (16, 16), Some((16, 16)), 3, None);
    let chunk_off = u64::try_from(buf.len() + 8).expect("offset fits u64");
    buf.extend_from_slice(&chunk_off.to_le_bytes());
    buf.extend_from_slice(&i32::MAX.to_le_bytes()); // tx = i32::MAX
    buf.extend_from_slice(&0_i32.to_le_bytes()); // ty = 0
    buf.extend_from_slice(&0_i32.to_le_bytes()); // lx = 0
    buf.extend_from_slice(&0_i32.to_le_bytes()); // ly = 0
    let payload_len = 16 * 16 * 2;
    let payload_len_i32 = i32::try_from(payload_len).expect("payload len fits i32");
    buf.extend_from_slice(&payload_len_i32.to_le_bytes());
    buf.resize(buf.len() + payload_len, 0);
    buf
}

/// Crafts a single-block `PIZ` (`comp = 4`) `64x32` `Y` `HALF` scanline EXR whose Huffman header
/// declares `bit_count = u32::MAX` (overflowing `(bit_count + 7) / 8` on 32-bit `wasm32`).
pub fn craft_piz_overflow_bit_count_exr() -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&EXR_MAGIC_BYTES);
    buf.extend_from_slice(&2_u32.to_le_bytes());
    let y_ch = single_channel_chlist(b"Y", 1);
    push_raw_part_header(&mut buf, None, &y_ch, (64, 32), None, 4, None);
    let chunk_off = u64::try_from(buf.len() + 8).expect("offset fits u64");
    buf.extend_from_slice(&chunk_off.to_le_bytes());
    buf.extend_from_slice(&0_i32.to_le_bytes()); // y = 0

    let mut payload = Vec::with_capacity(32);
    payload.extend_from_slice(&1_u16.to_le_bytes()); // min_non_zero = 1
    payload.extend_from_slice(&0_u16.to_le_bytes()); // max_non_zero = 0 -> empty bitmap (0 B)
    payload.extend_from_slice(&24_i32.to_le_bytes()); // huf_len = 24
    payload.extend_from_slice(&0_u32.to_le_bytes()); // min_code_index
    payload.extend_from_slice(&1_u32.to_le_bytes()); // max_code_index
    payload.extend_from_slice(&0_u32.to_le_bytes()); // table_size
    payload.extend_from_slice(&u32::MAX.to_le_bytes()); // bit_count = u32::MAX
    payload.extend_from_slice(&0_u32.to_le_bytes()); // skipped
    payload.extend_from_slice(&[0_u8; 4]);

    let payload_len_i32 = i32::try_from(payload.len()).expect("piz payload len fits i32");
    buf.extend_from_slice(&payload_len_i32.to_le_bytes());
    buf.extend_from_slice(&payload);
    buf
}

/// Encodes a valid `LineOrder::Decreasing` `1x2` `Y` `HALF` `Uncompressed` EXR whose on-disk
/// chunks are `10` bytes each (`< 16` B) stored in reverse order with zero gaps (`sorted delta == 0`).
pub fn encode_valid_decreasing_1x2_y_half_exr() -> Vec<u8> {
    let channel = AnyChannel::new(
        "Y",
        FlatSamples::F16(vec![f16::from_f32(1.25), f16::from_f32(3.5)]),
    );
    let layer = Layer::new(
        Vec2(1, 2),
        LayerAttributes::default(),
        Encoding {
            compression: Compression::Uncompressed,
            blocks: Blocks::ScanLines,
            line_order: LineOrder::Decreasing,
        },
        AnyChannels::sort(SmallVec::from_vec(vec![channel])),
    );
    let mut raw = Cursor::new(Vec::new());
    Image::from_layer(layer)
        .write()
        .non_parallel()
        .to_buffered(&mut raw)
        .expect("write decreasing 1x2 Y HALF EXR");
    raw.into_inner()
}

/// Verifies prescan rejection of (1) misaligned multi-line scanline `y` coordinates (`y = y_min + 1`
/// on `ZIP16`) and (2) inverted `PIZ` Huffman code ranges (`min_code > max_code`).
pub fn assert_blocks_misaligned_scanline_and_inverted_piz_huffman() {
    // 1. Misaligned ZIP16 scanline chunk (`y = 1` instead of `0` on `16x16` Y HALF).
    let mut misaligned = Vec::new();
    misaligned.extend_from_slice(&EXR_MAGIC_BYTES);
    misaligned.extend_from_slice(&2_u32.to_le_bytes());
    let y_ch = single_channel_chlist(b"Y", 1);
    push_raw_part_header(&mut misaligned, None, &y_ch, (16, 16), None, 3, None);
    let chunk_off = u64::try_from(misaligned.len() + 8).expect("offset fits u64");
    misaligned.extend_from_slice(&chunk_off.to_le_bytes());
    misaligned.extend_from_slice(&1_i32.to_le_bytes()); // y = 1 (not aligned to 16-line block)
    let raw_len = 16 * 16 * 2;
    let raw_len_i32 = i32::try_from(raw_len).expect("raw len fits i32");
    misaligned.extend_from_slice(&raw_len_i32.to_le_bytes());
    misaligned.resize(misaligned.len() + raw_len, 0);
    match img_codecs::decode_exr_to_linear_rgb(&misaligned) {
        Err(img_codecs::PhotoEncodeError::Exr(msg)) => assert!(
            msg.contains("not aligned"),
            "expected scanline alignment prescan error, got: {msg}"
        ),
        other => panic!("expected aligned-scanline prescan error, got {other:?}"),
    }

    // 2. Inverted PIZ Huffman code index range (`min_code = 100 > max_code = 10`, `bit_count = 0`).
    let mut inv_piz = Vec::new();
    inv_piz.extend_from_slice(&EXR_MAGIC_BYTES);
    inv_piz.extend_from_slice(&2_u32.to_le_bytes());
    push_raw_part_header(&mut inv_piz, None, &y_ch, (64, 32), None, 4, None);
    let piz_off = u64::try_from(inv_piz.len() + 8).expect("offset fits u64");
    inv_piz.extend_from_slice(&piz_off.to_le_bytes());
    inv_piz.extend_from_slice(&0_i32.to_le_bytes()); // y = 0
    let mut payload = Vec::with_capacity(32);
    payload.extend_from_slice(&1_u16.to_le_bytes()); // min_non_zero = 1
    payload.extend_from_slice(&0_u16.to_le_bytes()); // max_non_zero = 0 -> empty bitmap (0 B)
    payload.extend_from_slice(&24_i32.to_le_bytes()); // huf_len = 24
    payload.extend_from_slice(&100_u32.to_le_bytes()); // min_code_index = 100
    payload.extend_from_slice(&10_u32.to_le_bytes()); // max_code_index = 10 (inverted!)
    payload.extend_from_slice(&0_u32.to_le_bytes()); // table_size
    payload.extend_from_slice(&0_u32.to_le_bytes()); // bit_count = 0
    payload.extend_from_slice(&0_u32.to_le_bytes()); // skipped
    payload.extend_from_slice(&[0_u8; 4]);
    let piz_len_i32 = i32::try_from(payload.len()).expect("piz payload len fits i32");
    inv_piz.extend_from_slice(&piz_len_i32.to_le_bytes());
    inv_piz.extend_from_slice(&payload);
    match img_codecs::decode_exr_to_linear_rgb(&inv_piz) {
        Err(img_codecs::PhotoEncodeError::Exr(msg)) => assert!(
            msg.contains("Huffman code index range"),
            "expected PIZ Huffman range prescan error, got: {msg}"
        ),
        other => panic!("expected PIZ Huffman range prescan error, got {other:?}"),
    }
}
