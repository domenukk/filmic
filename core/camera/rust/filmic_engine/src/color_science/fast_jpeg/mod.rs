//! High-speed multi-core `wide` SIMD + restart-interval (`DRI` / `RST0..RST7`) baseline JPEG
//! encoder (`SOF0`) with per-image optimized canonical Huffman tables (`DHT`).

mod dct_simd;
mod huffman;
mod tables;
#[cfg(test)]
mod tests;

use self::{
    dct_simd::{BandDctContext, encode_band_420, encode_band_444},
    huffman::{BandEncoderState, CanonicalHuffmanTable, build_optimized_tables},
    tables::{BLOCK_DIM, MCU_420_DIM, QuantTablePair},
};
use super::photo_encoder::{PhotoEncodeError, PhotoMetadataPayloads, Rgb8Image};
use crate::constants::{
    CHROMA_444_MIN_QUALITY, ICC_MAX_CHUNK_DATA, ICC_PROFILE_HEADER, ICC_SEGMENT_OVERHEAD,
    JPEG_APP2_MARKER, JPEG_SOI_MARKER, MAX_JPEG_QUALITY, MIN_JPEG_QUALITY,
};

const JPEG_APP0_MARKER: [u8; 2] = [0xFF, 0xE0];
const JPEG_APP1_MARKER: [u8; 2] = [0xFF, 0xE1];
const JPEG_DQT_MARKER: [u8; 2] = [0xFF, 0xDB];
const JPEG_SOF0_MARKER: [u8; 2] = [0xFF, 0xC0];
const JPEG_DRI_MARKER: [u8; 2] = [0xFF, 0xDD];
const JPEG_DHT_MARKER: [u8; 2] = [0xFF, 0xC4];
const JPEG_SOS_MARKER: [u8; 2] = [0xFF, 0xDA];
const JPEG_EOI_MARKER: [u8; 2] = [0xFF, 0xD9];
const JPEG_RST0_CODE: u8 = 0xD0;
const RST_MODULO: usize = 8;

const EXIF_APP1_SIGNATURE: &[u8; 6] = b"Exif\0\0";
const JFIF_APP0_SEGMENT: [u8; 18] = [
    0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01,
    0x00, 0x00,
];

const DQT_SEGMENT_LEN: u16 = 132;
const DQT_LUMA_ID: u8 = 0x00;
const DQT_CHROMA_ID: u8 = 0x01;
const SOF0_SEGMENT_LEN: u16 = 17;
const SAMPLE_PRECISION_8BIT: u8 = 8;
const JPEG_COMPONENT_COUNT: u8 = 3;
const SAMPLING_1X1: u8 = 0x11;
const SAMPLING_2X2: u8 = 0x22;
const DRI_SEGMENT_LEN: u16 = 4;
const SOS_SEGMENT_LEN: u16 = 12;
const SOS_SPECTRAL_END: u8 = 63;

const TARGET_RESTART_MCU_ROWS: usize = 4;
const BLOCKS_PER_MCU_444: usize = 3;
const BLOCKS_PER_MCU_420: usize = 6;
const HEADER_INITIAL_CAPACITY: usize = 1_024;
const MAX_ICC_CHUNKS: usize = u8::MAX as usize;

fn trim_trailing_nuls(mut bytes: &[u8]) -> &[u8] {
    while let Some((&0, prefix)) = bytes.split_last() {
        bytes = prefix;
    }
    bytes
}

fn append_app1_segment(
    out: &mut Vec<u8>,
    signature: &[u8],
    payload: &[u8],
    label: &str,
) -> Result<(), PhotoEncodeError> {
    let seg_len_usize = 2_usize
        .checked_add(signature.len())
        .and_then(|n| n.checked_add(payload.len()))
        .ok_or_else(|| PhotoEncodeError::Jpeg(format!("{label} APP1 length overflow")))?;
    let seg_len = u16::try_from(seg_len_usize).map_err(|_| {
        PhotoEncodeError::Jpeg(format!(
            "{label} APP1 segment ({seg_len_usize} bytes) exceeds 65535-byte JPEG limit"
        ))
    })?;
    out.extend_from_slice(&JPEG_APP1_MARKER);
    out.extend_from_slice(&seg_len.to_be_bytes());
    out.extend_from_slice(signature);
    out.extend_from_slice(payload);
    Ok(())
}

fn append_icc_app2_segments(out: &mut Vec<u8>, icc: &[u8]) -> Result<(), PhotoEncodeError> {
    if icc.is_empty() {
        return Ok(());
    }
    let chunks: Vec<&[u8]> = icc.chunks(ICC_MAX_CHUNK_DATA).collect();
    if chunks.len() > MAX_ICC_CHUNKS {
        return Err(PhotoEncodeError::Jpeg(format!(
            "ICC profile requires {} APP2 chunks (max {MAX_ICC_CHUNKS})",
            chunks.len()
        )));
    }
    let total_chunks = u8::try_from(chunks.len()).unwrap_or(u8::MAX);
    for (idx, chunk) in chunks.into_iter().enumerate() {
        let seg_len = u16::try_from(ICC_SEGMENT_OVERHEAD - 2 + chunk.len())
            .map_err(|_| PhotoEncodeError::Jpeg("ICC APP2 segment length overflow".to_owned()))?;
        let chunk_no = u8::try_from(idx + 1).unwrap_or(1);
        out.extend_from_slice(&JPEG_APP2_MARKER);
        out.extend_from_slice(&seg_len.to_be_bytes());
        out.extend_from_slice(ICC_PROFILE_HEADER);
        out.push(chunk_no);
        out.push(total_chunks);
        out.extend_from_slice(chunk);
    }
    Ok(())
}

struct FrameHeaderSpec<'a> {
    width: u16,
    height: u16,
    is_444: bool,
    restart_interval: Option<u16>,
    luma_q: &'a QuantTablePair,
    chroma_q: &'a QuantTablePair,
    huff_tables: &'a [CanonicalHuffmanTable; 4],
    metadata: &'a PhotoMetadataPayloads<'a>,
}

fn serialize_jpeg_headers(spec: &FrameHeaderSpec<'_>) -> Result<Vec<u8>, PhotoEncodeError> {
    let mut hdr = Vec::with_capacity(HEADER_INITIAL_CAPACITY);
    hdr.extend_from_slice(&JPEG_SOI_MARKER);

    // Emit APP1 Exif, APP1 XMP, and APP2 ICC_PROFILE immediately after SOI (before APP0 JFIF).
    if let Some(raw_exif) = spec.metadata.exif_tiff.filter(|b| !b.is_empty()) {
        let tiff_body = raw_exif
            .strip_prefix(EXIF_APP1_SIGNATURE.as_slice())
            .unwrap_or(raw_exif);
        append_app1_segment(&mut hdr, EXIF_APP1_SIGNATURE, tiff_body, "EXIF")?;
    }
    if let Some(raw_xmp) = spec.metadata.xmp_packet {
        let clean_xmp = trim_trailing_nuls(raw_xmp);
        if !clean_xmp.is_empty() {
            img_codecs::append_jpeg_xmp_app1_segments(&mut hdr, clean_xmp)?;
        }
    }
    if let Some(icc) = spec.metadata.icc_profile {
        append_icc_app2_segments(&mut hdr, icc)?;
    }
    debug_assert_eq!(
        &JFIF_APP0_SEGMENT[..JPEG_APP0_MARKER.len()],
        &JPEG_APP0_MARKER
    );
    hdr.extend_from_slice(&JFIF_APP0_SEGMENT);

    // Combined DQT (Luma = 0, Chroma = 1).
    hdr.extend_from_slice(&JPEG_DQT_MARKER);
    hdr.extend_from_slice(&DQT_SEGMENT_LEN.to_be_bytes());
    hdr.push(DQT_LUMA_ID);
    hdr.extend_from_slice(&spec.luma_q.dqt_zigzag);
    hdr.push(DQT_CHROMA_ID);
    hdr.extend_from_slice(&spec.chroma_q.dqt_zigzag);

    // Interleaved Baseline SOF0 (Y = 1, Cb = 2, Cr = 3).
    let y_sampling = if spec.is_444 {
        SAMPLING_1X1
    } else {
        SAMPLING_2X2
    };
    hdr.extend_from_slice(&JPEG_SOF0_MARKER);
    hdr.extend_from_slice(&SOF0_SEGMENT_LEN.to_be_bytes());
    hdr.push(SAMPLE_PRECISION_8BIT);
    hdr.extend_from_slice(&spec.height.to_be_bytes());
    hdr.extend_from_slice(&spec.width.to_be_bytes());
    hdr.push(JPEG_COMPONENT_COUNT);
    hdr.extend_from_slice(&[1, y_sampling, DQT_LUMA_ID]);
    hdr.extend_from_slice(&[2, SAMPLING_1X1, DQT_CHROMA_ID]);
    hdr.extend_from_slice(&[3, SAMPLING_1X1, DQT_CHROMA_ID]);

    if let Some(ri) = spec.restart_interval {
        hdr.extend_from_slice(&JPEG_DRI_MARKER);
        hdr.extend_from_slice(&DRI_SEGMENT_LEN.to_be_bytes());
        hdr.extend_from_slice(&ri.to_be_bytes());
    }

    // Combined DHT (DC0, AC0, DC1, AC1).
    let dht_body_bytes: usize = spec
        .huff_tables
        .iter()
        .map(CanonicalHuffmanTable::dht_entry_bytes)
        .sum();
    let dht_len = u16::try_from(2 + dht_body_bytes)
        .map_err(|_| PhotoEncodeError::Jpeg("DHT segment length overflow".to_owned()))?;
    hdr.extend_from_slice(&JPEG_DHT_MARKER);
    hdr.extend_from_slice(&dht_len.to_be_bytes());
    for table in spec.huff_tables {
        table.write_dht_entry(&mut hdr);
    }

    // Interleaved SOS (Ns = 3: Y->0x00, Cb->0x11, Cr->0x11).
    hdr.extend_from_slice(&JPEG_SOS_MARKER);
    hdr.extend_from_slice(&SOS_SEGMENT_LEN.to_be_bytes());
    hdr.push(JPEG_COMPONENT_COUNT);
    hdr.extend_from_slice(&[1, 0x00, 2, 0x11, 3, 0x11, 0, SOS_SPECTRAL_END, 0]);
    Ok(hdr)
}

fn choose_restart_mcu_rows(mcu_cols: usize, mcu_rows: usize) -> usize {
    if mcu_rows <= 1 {
        return 1;
    }
    let max_rows_u16 = (usize::from(u16::MAX) / mcu_cols.max(1)).max(1);
    if mcu_rows <= TARGET_RESTART_MCU_ROWS {
        1
    } else {
        TARGET_RESTART_MCU_ROWS.min(max_rows_u16)
    }
}

/// Encodes `image` into an interleaved baseline `SOF0` JPEG (`4:4:4` when `quality >= 95`,
/// `4:2:0` below `95`) with per-image optimized Huffman tables and parallel `DRI` / `RST0..RST7`
/// MCU-row bands.
pub(super) fn encode_fast_jpeg(
    image: Rgb8Image<'_>,
    quality: u8,
    metadata: &PhotoMetadataPayloads<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    encode_fast_jpeg_with_chroma(image, quality, quality >= CHROMA_444_MIN_QUALITY, metadata)
}

/// Encodes `image` into an interleaved baseline `SOF0` JPEG with explicit chroma subsampling
/// (`is_444 = true` keeps full-resolution `4:4:4` `8×8` chroma blocks; `false` uses `4:2:0`).
pub(super) fn encode_fast_jpeg_with_chroma(
    image: Rgb8Image<'_>,
    quality: u8,
    is_444: bool,
    metadata: &PhotoMetadataPayloads<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    if !(MIN_JPEG_QUALITY..=MAX_JPEG_QUALITY).contains(&quality) {
        return Err(PhotoEncodeError::InvalidQuality(quality));
    }
    image.validate()?;
    let (Ok(width_u16), Ok(height_u16)) = (u16::try_from(image.width), u16::try_from(image.height))
    else {
        return Err(PhotoEncodeError::DimensionsTooLarge {
            width: image.width,
            height: image.height,
        });
    };

    let width = usize::from(width_u16);
    let height = usize::from(height_u16);
    let mcu_px = if is_444 { BLOCK_DIM } else { MCU_420_DIM };
    let blocks_per_mcu = if is_444 {
        BLOCKS_PER_MCU_444
    } else {
        BLOCKS_PER_MCU_420
    };
    let mcu_cols = width.div_ceil(mcu_px);
    let mcu_rows = height.div_ceil(mcu_px);
    let restart_rows = choose_restart_mcu_rows(mcu_cols, mcu_rows);
    let num_bands = mcu_rows.div_ceil(restart_rows);
    let restart_interval = if num_bands > 1 {
        Some(
            u16::try_from(mcu_cols * restart_rows)
                .map_err(|_| PhotoEncodeError::Jpeg("DRI restart_interval overflow".to_owned()))?,
        )
    } else {
        None
    };

    let (luma_q, chroma_q) = QuantTablePair::luma_and_chroma(quality);
    let dct_ctx = BandDctContext {
        pixels: image.pixels,
        width,
        height,
        mcu_cols,
        luma_q: &luma_q,
        chroma_q: &chroma_q,
    };
    let encode_one_band = |band_idx: usize| -> BandEncoderState {
        let row_start = band_idx * restart_rows;
        let row_end = (row_start + restart_rows).min(mcu_rows);
        let est_blocks = (row_end - row_start) * mcu_cols * blocks_per_mcu;
        let mut state = BandEncoderState::with_estimated_blocks(est_blocks);
        if is_444 {
            encode_band_444(&dct_ctx, row_start..row_end, &mut state);
        } else {
            encode_band_420(&dct_ctx, row_start..row_end, &mut state);
        }
        state
    };

    let band_states: Vec<BandEncoderState> = build_band_states(num_bands, encode_one_band);
    let huff_tables = build_optimized_tables(&band_states);
    // Consume `band_states` by value so all quantized DCT block buffers drop before allocating
    // the final stitched JPEG buffer (saving ~250–500 MB peak RAM on 50 MP frames).
    let band_streams = encode_band_bitstreams(band_states, &huff_tables);

    let header = serialize_jpeg_headers(&FrameHeaderSpec {
        width: width_u16,
        height: height_u16,
        is_444,
        restart_interval,
        luma_q: &luma_q,
        chroma_q: &chroma_q,
        huff_tables: &huff_tables,
        metadata,
    })?;

    let bands_len: usize = band_streams.iter().map(Vec::len).sum();
    let mut out = Vec::with_capacity(header.len() + bands_len + JPEG_EOI_MARKER.len());
    out.extend_from_slice(&header);
    for stream in band_streams {
        out.extend_from_slice(&stream);
    }
    out.extend_from_slice(&JPEG_EOI_MARKER);
    Ok(out)
}

fn build_band_states<F>(num_bands: usize, encode_one_band: F) -> Vec<BandEncoderState>
where
    F: Fn(usize) -> BandEncoderState + Sync + Send,
{
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        if num_bands > 1 {
            return (0..num_bands)
                .into_par_iter()
                .map(encode_one_band)
                .collect();
        }
    }
    (0..num_bands).map(encode_one_band).collect()
}

fn encode_band_bitstreams(
    band_states: Vec<BandEncoderState>,
    huff_tables: &[CanonicalHuffmanTable; 4],
) -> Vec<Vec<u8>> {
    let num_bands = band_states.len();
    let encode_idx = |(band_idx, state): (usize, BandEncoderState)| -> Vec<u8> {
        let rst = (band_idx + 1 < num_bands).then(|| {
            let rem = u8::try_from(band_idx % RST_MODULO).unwrap_or(0);
            JPEG_RST0_CODE + rem
        });
        state.encode_bitstream(huff_tables, rst)
    };

    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        if num_bands > 1 {
            return band_states
                .into_par_iter()
                .enumerate()
                .map(encode_idx)
                .collect();
        }
    }
    band_states
        .into_iter()
        .enumerate()
        .map(encode_idx)
        .collect()
}
