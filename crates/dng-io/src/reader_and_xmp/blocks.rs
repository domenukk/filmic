//! Strip and tile IFD layout parser and multi-codec block decoder (Uncompressed, Deflate +
//! `Predictor = 2/3`, ITU-T T.81 `SOF3` lossless JPEG, DNG 1.7 JPEG XL, and lossy JPEG).

use flate2::Decompress;

use super::{
    RawIfdEntry, parse_default_crop, parse_exif_cfa_pattern_a302, read_first_uint, read_uint_vec,
};
#[cfg(feature = "lossy-jpeg")]
use crate::codecs::TIFF_COMPRESSION_LOSSY_JPEG;
#[cfg(feature = "jxl")]
use crate::codecs::{TIFF_COMPRESSION_JPEG_XL, TIFF_COMPRESSION_JPEG_XL_LEGACY};
use crate::{
    codecs::{
        TIFF_COMPRESSION_ADOBE_DEFLATE, TIFF_COMPRESSION_DEFLATE_LEGACY,
        TIFF_COMPRESSION_LOSSLESS_JPEG, TIFF_COMPRESSION_NONE, TIFF_PREDICTOR_FLOATING_POINT,
        TIFF_PREDICTOR_HORIZONTAL, TIFF_PREDICTOR_NONE, TIFF_SAMPLE_FORMAT_IEEEFP,
        TIFF_SAMPLE_FORMAT_UINT, decode_lossless_jpeg, undo_predictor3_rows,
        unpack_ieee_float_samples, unpack_uint_rows,
    },
    strip_and_sensor::{
        SampleByteOrder, collect_strips, inflate_strip, inflate_strip_exact, undo_predictor2_rows,
        undo_predictor2_u16_rows,
    },
    types::{DngError, DngErrorKind, DngOrientation, DngRect},
};

#[cfg(target_os = "android")]
const MAX_DECODE_SAMPLES: usize = 204 * 1024 * 1024;
#[cfg(not(target_os = "android"))]
const MAX_DECODE_SAMPLES: usize = 256 * 1024 * 1024;

fn try_alloc_filled<T: Clone>(len: usize, value: T, label: &str) -> Result<Vec<T>, DngError> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(len).map_err(|err| {
        DngError::new(
            DngErrorKind::Decode,
            format!("DNG {label} allocation failed ({len} elements): {err}"),
        )
    })?;
    buf.resize(len, value);
    Ok(buf)
}

fn try_with_capacity<T>(cap: usize, label: &str) -> Result<Vec<T>, DngError> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(cap).map_err(|err| {
        DngError::new(
            DngErrorKind::Decode,
            format!("DNG {label} reservation failed ({cap} elements): {err}"),
        )
    })?;
    Ok(buf)
}

pub(super) enum DecodedSamples {
    U16 { samples: Vec<u16>, native_bps: u16 },
    F32(Vec<f32>),
}

pub(super) struct IfdImageLayout {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) spp: usize,
    pub(super) bps: u16,
    pub(super) sample_format: u32,
    pub(super) comp: u32,
    pub(super) pred: u32,
    pub(super) orientation: Option<DngOrientation>,
    pub(super) default_crop: Option<DngRect>,
    pub(super) cfa_repeat_dim: Option<[u32; 2]>,
    pub(super) cfa_pattern: Vec<u8>,
    pub(super) tiling: BlockLayout,
}

pub(super) enum BlockLayout {
    Strips {
        rows_per_strip: usize,
        offsets: Vec<u32>,
        counts: Vec<u32>,
    },
    Tiles {
        tile_w: usize,
        tile_h: usize,
        offsets: Vec<u32>,
        counts: Vec<u32>,
    },
}

fn validate_sample_format_and_predictor(
    bps_vec: &[u32],
    sample_format: u32,
    pred: u32,
) -> Result<u16, DngError> {
    let bps = u16::try_from(*bps_vec.first().unwrap_or(&16)).unwrap_or(0);
    if bps_vec.iter().any(|&b| b != u32::from(bps)) {
        return Err(DngError::new(
            DngErrorKind::UnsupportedFormat,
            "inhomogeneous per-channel BitsPerSample",
        ));
    }
    match sample_format {
        TIFF_SAMPLE_FORMAT_UINT if (8..=16).contains(&bps) => {}
        TIFF_SAMPLE_FORMAT_IEEEFP if matches!(bps, 16 | 24 | 32) => {}
        _ => {
            return Err(DngError::new(
                DngErrorKind::UnsupportedFormat,
                format!("unsupported SampleFormat={sample_format} BitsPerSample={bps}"),
            ));
        }
    }
    let valid_pred = match sample_format {
        TIFF_SAMPLE_FORMAT_UINT => matches!(pred, TIFF_PREDICTOR_NONE | TIFF_PREDICTOR_HORIZONTAL),
        TIFF_SAMPLE_FORMAT_IEEEFP => {
            matches!(pred, TIFF_PREDICTOR_NONE | TIFF_PREDICTOR_FLOATING_POINT)
        }
        _ => false,
    };
    if !valid_pred {
        return Err(DngError::new(
            DngErrorKind::Decode,
            format!("unsupported Predictor {pred} for SampleFormat {sample_format}"),
        ));
    }
    Ok(bps)
}

pub(super) fn parse_image_layout(
    bytes: &[u8],
    order: SampleByteOrder,
    entries: &[RawIfdEntry],
    expected_photometric: u32,
    expected_spp: usize,
) -> Result<IfdImageLayout, DngError> {
    let find = |tag: u16| entries.iter().find(|e| e.tag == tag);
    let scalar_u32 = |tag: u16| {
        let e = find(tag)?;
        read_first_uint(bytes, order, e.pos, e.ft, usize::try_from(e.count).ok()?)
    };
    let vec_u32 = |tag: u16| {
        let e = find(tag)?;
        read_uint_vec(bytes, order, e.pos, e.ft, usize::try_from(e.count).ok()?)
    };
    let spp = scalar_u32(0x0115).unwrap_or(1) as usize;
    if scalar_u32(0x0106) != Some(expected_photometric) || spp != expected_spp {
        return Err(DngError::new(
            DngErrorKind::UnsupportedFormat,
            "primary DNG IFD does not match expected PhotometricInterpretation/SamplesPerPixel",
        ));
    }
    if scalar_u32(0x011C).unwrap_or(1) != 1 {
        return Err(DngError::new(
            DngErrorKind::UnsupportedFormat,
            "planar PlanarConfiguration=2 DNG is unsupported",
        ));
    }
    let width = scalar_u32(0x0100)
        .filter(|&v| v > 0)
        .ok_or_else(|| DngError::new(DngErrorKind::Decode, "missing ImageWidth"))?
        as usize;
    let height = scalar_u32(0x0101)
        .filter(|&v| v > 0)
        .ok_or_else(|| DngError::new(DngErrorKind::Decode, "missing ImageLength"))?
        as usize;
    width
        .checked_mul(height)
        .and_then(|px| px.checked_mul(spp))
        .filter(|&n| n <= MAX_DECODE_SAMPLES)
        .ok_or_else(|| DngError::new(DngErrorKind::Decode, "DNG dimensions exceed budget"))?;
    let sample_format = scalar_u32(0x0153).unwrap_or(TIFF_SAMPLE_FORMAT_UINT);
    let comp = scalar_u32(0x0103).unwrap_or(TIFF_COMPRESSION_NONE);
    let pred = scalar_u32(0x013D).unwrap_or(TIFF_PREDICTOR_NONE);
    let bps = validate_sample_format_and_predictor(
        &vec_u32(0x0102).unwrap_or_else(|| vec![16]),
        sample_format,
        pred,
    )?;
    let tiling = if let (Some(tw), Some(th)) = (scalar_u32(0x0142), scalar_u32(0x0143)) {
        let (tile_w, tile_h) = (tw as usize, th as usize);
        if tile_w == 0 || tile_h == 0 {
            return Err(DngError::new(
                DngErrorKind::Decode,
                "zero DNG tile dimension",
            ));
        }
        BlockLayout::Tiles {
            tile_w,
            tile_h,
            offsets: vec_u32(0x0144)
                .ok_or_else(|| DngError::new(DngErrorKind::Decode, "missing TileOffsets"))?,
            counts: vec_u32(0x0145)
                .ok_or_else(|| DngError::new(DngErrorKind::Decode, "missing TileByteCounts"))?,
        }
    } else {
        let rps = scalar_u32(0x0116)
            .map_or(height, |r| (r as usize).min(height))
            .max(1);
        BlockLayout::Strips {
            rows_per_strip: rps,
            offsets: vec_u32(0x0111)
                .ok_or_else(|| DngError::new(DngErrorKind::Decode, "missing StripOffsets"))?,
            counts: vec_u32(0x0117)
                .ok_or_else(|| DngError::new(DngErrorKind::Decode, "missing StripByteCounts"))?,
        }
    };
    let orientation = scalar_u32(0x0112)
        .and_then(|v| u16::try_from(v).ok())
        .and_then(|c| DngOrientation::from_tag_value(c).ok());
    let default_crop = parse_default_crop(bytes, order, entries);
    let (cfa_repeat_dim, cfa_pattern) = parse_ifd_cfa_tags(bytes, order, entries);
    Ok(IfdImageLayout {
        width,
        height,
        spp,
        bps,
        sample_format,
        comp,
        pred,
        orientation,
        default_crop,
        cfa_repeat_dim,
        cfa_pattern,
        tiling,
    })
}

fn parse_ifd_cfa_tags(
    bytes: &[u8],
    order: SampleByteOrder,
    entries: &[RawIfdEntry],
) -> (Option<[u32; 2]>, Vec<u8>) {
    let find = |tag: u16| entries.iter().find(|e| e.tag == tag);
    let vec_u32 = |tag: u16| {
        let e = find(tag)?;
        read_uint_vec(bytes, order, e.pos, e.ft, usize::try_from(e.count).ok()?)
    };
    let cfa_repeat_dim = vec_u32(0x828D)
        .filter(|v| v.len() >= 2)
        .map(|v| [v[0], v[1]]);
    let mut cfa_pattern: Vec<u8> = vec_u32(0x828E)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| u8::try_from(v).ok())
        .collect();
    if cfa_pattern.is_empty()
        && let Some(e) = find(0xA302)
        && let Some(pat) = parse_exif_cfa_pattern_a302(bytes, order, e)
    {
        cfa_pattern = pat;
    }
    (cfa_repeat_dim, cfa_pattern)
}

fn raw_block_byte_len(
    (bw, bh, spp): (usize, usize, usize),
    bps: u16,
    sample_format: u32,
) -> Result<usize, DngError> {
    let row_samples = bw
        .checked_mul(spp)
        .ok_or_else(|| DngError::new(DngErrorKind::Decode, "block row overflow"))?;
    let row_bytes = if sample_format == TIFF_SAMPLE_FORMAT_IEEEFP || matches!(bps, 8 | 16) {
        row_samples.checked_mul(usize::from(bps / 8))
    } else {
        row_samples
            .checked_mul(usize::from(bps))
            .map(|bits| bits.div_ceil(8))
    }
    .ok_or_else(|| DngError::new(DngErrorKind::Decode, "block row byte overflow"))?;
    row_bytes
        .checked_mul(bh)
        .ok_or_else(|| DngError::new(DngErrorKind::Decode, "block byte overflow"))
}

fn apply_byte_block_predictor(
    buf: &mut [u8],
    order: SampleByteOrder,
    (bw, spp): (usize, usize),
    bps: u16,
    pred: u32,
) -> Result<(), DngError> {
    let row_samples = bw * spp;
    match pred {
        TIFF_PREDICTOR_HORIZONTAL if matches!(bps, 8 | 16) => {
            undo_predictor2_rows(buf, order, row_samples, spp, bps)?;
        }
        TIFF_PREDICTOR_FLOATING_POINT => {
            undo_predictor3_rows(buf, order, row_samples, spp, usize::from(bps / 8));
        }
        _ => {}
    }
    Ok(())
}

fn finalize_stream_block(
    raw: &mut [u8],
    (bw, bh, spp): (usize, usize, usize),
    layout: &IfdImageLayout,
    order: SampleByteOrder,
) -> Result<DecodedSamples, DngError> {
    apply_byte_block_predictor(raw, order, (bw, spp), layout.bps, layout.pred)?;
    if layout.sample_format == TIFF_SAMPLE_FORMAT_IEEEFP {
        Ok(DecodedSamples::F32(unpack_ieee_float_samples(
            raw,
            layout.bps,
            order,
            bw * bh * spp,
        )?))
    } else {
        let mut samples = unpack_uint_rows(raw, (bw * spp, bh), layout.bps, order)?;
        if layout.pred == TIFF_PREDICTOR_HORIZONTAL && (9..=15).contains(&layout.bps) {
            undo_predictor2_u16_rows(&mut samples, bw * spp, spp, layout.bps);
        }
        Ok(DecodedSamples::U16 {
            samples,
            native_bps: layout.bps,
        })
    }
}

fn decode_single_block(
    block: &[u8],
    (bw, bh, spp): (usize, usize, usize),
    layout: &IfdImageLayout,
    order: SampleByteOrder,
) -> Result<DecodedSamples, DngError> {
    let total_samples = bw * bh * spp;
    match layout.comp {
        TIFF_COMPRESSION_NONE
        | TIFF_COMPRESSION_ADOBE_DEFLATE
        | TIFF_COMPRESSION_DEFLATE_LEGACY => {
            if layout.comp == TIFF_COMPRESSION_NONE
                && layout.sample_format == TIFF_SAMPLE_FORMAT_UINT
                && (9..=15).contains(&layout.bps)
                && layout.pred == TIFF_PREDICTOR_NONE
                && block.len() == total_samples * 2
            {
                return Ok(DecodedSamples::U16 {
                    samples: unpack_uint_rows(block, (bw * spp, bh), 16, order)?,
                    native_bps: layout.bps,
                });
            }
            let need = raw_block_byte_len((bw, bh, spp), layout.bps, layout.sample_format)?;
            let mut raw = if layout.comp == TIFF_COMPRESSION_NONE {
                if block.len() < need {
                    return Err(DngError::new(
                        DngErrorKind::Decode,
                        "uncompressed DNG strip/tile size mismatch",
                    ));
                }
                let mut dst = try_with_capacity(need, "uncompressed block")?;
                dst.extend_from_slice(&block[..need]);
                dst
            } else {
                let mut dst = try_alloc_filled(need, 0_u8, "deflate block")?;
                let mut dec = Decompress::new(true);
                inflate_strip_exact(&mut dec, block, &mut dst)?;
                dst
            };
            finalize_stream_block(&mut raw, (bw, bh, spp), layout, order)
        }
        TIFF_COMPRESSION_LOSSLESS_JPEG => {
            let lj = decode_lossless_jpeg(block)?;
            // DNG Compression=7 tiles commonly pack a W×H Bayer mosaic as (W/2)×H×2 or (W/4)×H×4
            // so left-prediction correlates same-color CFA phases; interleaved layout is identical.
            let got = lj
                .width
                .saturating_mul(lj.height)
                .saturating_mul(lj.components);
            let row_match = lj.width.saturating_mul(lj.components) == bw * spp && lj.height == bh;
            if got < total_samples || (!row_match && got != total_samples) {
                return Err(DngError::new(
                    DngErrorKind::Decode,
                    format!(
                        "SOF3 block geometry {}x{}x{} does not match tile {}x{}x{}",
                        lj.width, lj.height, lj.components, bw, bh, spp
                    ),
                ));
            }
            Ok(DecodedSamples::U16 {
                samples: lj.samples[..total_samples].to_vec(),
                native_bps: u16::from(lj.precision),
            })
        }
        #[cfg(feature = "jxl")]
        TIFF_COMPRESSION_JPEG_XL | TIFF_COMPRESSION_JPEG_XL_LEGACY => {
            decode_jxl_block(block, (bw, bh, spp), layout)
        }
        #[cfg(feature = "lossy-jpeg")]
        TIFF_COMPRESSION_LOSSY_JPEG => {
            let (jw, jh, jc, prec, s) = crate::codecs::decode_dng_lossy_jpeg_u16(block)?;
            if jw != bw || jh != bh || jc != spp {
                return Err(DngError::new(
                    DngErrorKind::Decode,
                    format!("Lossy JPEG block {jw}x{jh}x{jc} != expected {bw}x{bh}x{spp}"),
                ));
            }
            Ok(DecodedSamples::U16 {
                samples: s,
                native_bps: u16::from(prec),
            })
        }
        other => Err(DngError::new(
            DngErrorKind::UnsupportedFormat,
            format!("unsupported DNG Compression {other}"),
        )),
    }
}

#[cfg(feature = "jxl")]
fn decode_jxl_block(
    block: &[u8],
    (bw, bh, spp): (usize, usize, usize),
    layout: &IfdImageLayout,
) -> Result<DecodedSamples, DngError> {
    let jf = crate::codecs::decode_dng_jxl_frame(block)?;
    // DNG 1.7 permits encoding a 2×2 Bayer CFA tile either as 1-channel W×H or 4-channel (W/2)×(H/2).
    if spp == 1 && jf.channels == 4 && jf.width * 2 == bw && jf.height * 2 == bh {
        if let Some(u16s) = jf
            .samples_u16
            .filter(|_| layout.sample_format == TIFF_SAMPLE_FORMAT_UINT)
        {
            let mut out = try_alloc_filled(bw * bh, 0_u16, "JXL CFA u16 tile")?;
            for qy in 0..jf.height {
                for qx in 0..jf.width {
                    let b = (qy * jf.width + qx) * 4;
                    out[(2 * qy) * bw + 2 * qx] = u16s[b];
                    out[(2 * qy) * bw + 2 * qx + 1] = u16s[b + 1];
                    out[(2 * qy + 1) * bw + 2 * qx] = u16s[b + 2];
                    out[(2 * qy + 1) * bw + 2 * qx + 1] = u16s[b + 3];
                }
            }
            return Ok(DecodedSamples::U16 {
                samples: out,
                native_bps: u16::try_from(jf.bit_depth).unwrap_or(layout.bps),
            });
        }
        let mut out = try_alloc_filled(bw * bh, 0.0_f32, "JXL CFA f32 tile")?;
        for qy in 0..jf.height {
            for qx in 0..jf.width {
                let b = (qy * jf.width + qx) * 4;
                out[(2 * qy) * bw + 2 * qx] = jf.samples_f32[b];
                out[(2 * qy) * bw + 2 * qx + 1] = jf.samples_f32[b + 1];
                out[(2 * qy + 1) * bw + 2 * qx] = jf.samples_f32[b + 2];
                out[(2 * qy + 1) * bw + 2 * qx + 1] = jf.samples_f32[b + 3];
            }
        }
        return Ok(DecodedSamples::F32(out));
    }
    if jf.width != bw || jf.height != bh || jf.channels < spp {
        return Err(DngError::new(
            DngErrorKind::Decode,
            format!(
                "DNG JXL block {}x{}x{} does not match expected {bw}x{bh}x{spp}",
                jf.width, jf.height, jf.channels
            ),
        ));
    }
    let trim_ch = |ch: usize| ch == spp;
    if layout.sample_format == TIFF_SAMPLE_FORMAT_UINT
        && !jf.is_float
        && let Some(u16s) = jf.samples_u16
    {
        let samples = if trim_ch(jf.channels) {
            u16s
        } else {
            (0..bw * bh)
                .flat_map(|i| u16s[i * jf.channels..i * jf.channels + spp].iter().copied())
                .collect()
        };
        return Ok(DecodedSamples::U16 {
            samples,
            native_bps: u16::try_from(jf.bit_depth).unwrap_or(layout.bps),
        });
    }
    let samples_f32 = if trim_ch(jf.channels) {
        jf.samples_f32
    } else {
        (0..bw * bh)
            .flat_map(|i| {
                jf.samples_f32[i * jf.channels..i * jf.channels + spp]
                    .iter()
                    .copied()
            })
            .collect()
    };
    Ok(DecodedSamples::F32(samples_f32))
}

pub(super) fn decode_full_plane(
    bytes: &[u8],
    order: SampleByteOrder,
    layout: &IfdImageLayout,
) -> Result<DecodedSamples, DngError> {
    let (w, h, spp) = (layout.width, layout.height, layout.spp);
    let total = w * h * spp;
    match layout.tiling {
        BlockLayout::Strips {
            rows_per_strip,
            ref offsets,
            ref counts,
        } => {
            let strips = collect_strips(bytes, offsets, counts)?;
            // Contiguous multi-strip uncompressed/Deflate fallback when strips weren't split strictly on rps.
            let is_stream_comp = matches!(
                layout.comp,
                TIFF_COMPRESSION_NONE
                    | TIFF_COMPRESSION_ADOBE_DEFLATE
                    | TIFF_COMPRESSION_DEFLATE_LEGACY
            );
            let expected_strips = h.div_ceil(rows_per_strip);
            if is_stream_comp && (strips.len() == 1 || strips.len() != expected_strips) {
                return decode_contiguous_strips(&strips, layout, order);
            }
            if is_stream_comp
                && matches!(
                    layout.comp,
                    TIFF_COMPRESSION_ADOBE_DEFLATE | TIFF_COMPRESSION_DEFLATE_LEGACY
                )
                && matches!(layout.bps, 8 | 16 | 24 | 32)
            {
                return decode_parallel_deflate_strips(&strips, rows_per_strip, layout, order);
            }
            let mut int_plane: Option<(Vec<u16>, u16)> = None;
            let mut float_plane: Option<Vec<f32>> = None;
            for (si, &s) in strips.iter().enumerate() {
                let y0 = si * rows_per_strip;
                if y0 >= h {
                    break;
                }
                let bh = rows_per_strip.min(h - y0);
                match decode_single_block(s, (w, bh, spp), layout, order)? {
                    DecodedSamples::U16 {
                        samples,
                        native_bps,
                    } => {
                        if int_plane.is_none() {
                            int_plane =
                                Some((try_with_capacity(total, "u16 strip plane")?, native_bps));
                        }
                        if let Some((buf, b)) = int_plane.as_mut() {
                            *b = native_bps;
                            buf.extend_from_slice(&samples);
                        }
                    }
                    DecodedSamples::F32(samples) => {
                        if float_plane.is_none() {
                            float_plane = Some(try_with_capacity(total, "f32 strip plane")?);
                        }
                        if let Some(buf) = float_plane.as_mut() {
                            buf.extend_from_slice(&samples);
                        }
                    }
                }
            }
            finalize_plane_samples(int_plane, float_plane, total)
        }
        BlockLayout::Tiles {
            tile_w,
            tile_h,
            ref offsets,
            ref counts,
        } => decode_tiled_plane(bytes, order, layout, (tile_w, tile_h), offsets, counts),
    }
}

fn decode_tiled_plane(
    bytes: &[u8],
    order: SampleByteOrder,
    layout: &IfdImageLayout,
    (tile_w, tile_h): (usize, usize),
    offsets: &[u32],
    counts: &[u32],
) -> Result<DecodedSamples, DngError> {
    let (w, h, spp) = (layout.width, layout.height, layout.spp);
    let total = w * h * spp;
    let tiles = collect_strips(bytes, offsets, counts)?;
    let (tiles_x, tiles_y) = (w.div_ceil(tile_w), h.div_ceil(tile_h));
    let needed = tiles_x
        .checked_mul(tiles_y)
        .ok_or_else(|| DngError::new(DngErrorKind::Decode, "tile grid overflow"))?;
    if tiles.len() < needed {
        return Err(DngError::new(
            DngErrorKind::Decode,
            format!("DNG has {} tiles, expected {needed}", tiles.len()),
        ));
    }
    let mut int_plane: Option<(Vec<u16>, u16)> = None;
    let mut float_plane: Option<Vec<f32>> = None;
    for ty in 0..tiles_y {
        let y0 = ty * tile_h;
        let copy_h = tile_h.min(h - y0);
        for tx in 0..tiles_x {
            let x0 = tx * tile_w;
            let copy_w = tile_w.min(w - x0);
            let blk = tiles[ty * tiles_x + tx];
            match decode_single_block(blk, (tile_w, tile_h, spp), layout, order)? {
                DecodedSamples::U16 {
                    samples,
                    native_bps,
                } => {
                    if int_plane.is_none() {
                        int_plane = Some((
                            try_alloc_filled(total, 0_u16, "u16 tiled plane")?,
                            native_bps,
                        ));
                    }
                    if let Some((dst, b)) = int_plane.as_mut() {
                        *b = native_bps;
                        blit_tile_clipped(
                            &samples,
                            dst,
                            (tile_w, w, spp),
                            (x0, y0),
                            (copy_w, copy_h),
                        );
                    }
                }
                DecodedSamples::F32(samples) => {
                    if float_plane.is_none() {
                        float_plane = Some(try_alloc_filled(total, 0.0_f32, "f32 tiled plane")?);
                    }
                    if let Some(dst) = float_plane.as_mut() {
                        blit_tile_clipped(
                            &samples,
                            dst,
                            (tile_w, w, spp),
                            (x0, y0),
                            (copy_w, copy_h),
                        );
                    }
                }
            }
        }
    }
    finalize_plane_samples(int_plane, float_plane, total)
}

fn blit_tile_clipped<T: Copy>(
    tile: &[T],
    dst: &mut [T],
    (tile_w, img_w, spp): (usize, usize, usize),
    (x0, y0): (usize, usize),
    (copy_w, copy_h): (usize, usize),
) {
    let src_stride = tile_w * spp;
    let dst_stride = img_w * spp;
    let span = copy_w * spp;
    for r in 0..copy_h {
        let s0 = r * src_stride;
        let d0 = (y0 + r) * dst_stride + x0 * spp;
        dst[d0..d0 + span].copy_from_slice(&tile[s0..s0 + span]);
    }
}

fn finalize_plane_samples(
    int_plane: Option<(Vec<u16>, u16)>,
    float_plane: Option<Vec<f32>>,
    total: usize,
) -> Result<DecodedSamples, DngError> {
    if let Some(f) = float_plane {
        if f.len() != total {
            return Err(DngError::new(
                DngErrorKind::Decode,
                "decoded float DNG sample count mismatch",
            ));
        }
        return Ok(DecodedSamples::F32(f));
    }
    if let Some((u, native_bps)) = int_plane {
        if u.len() != total {
            return Err(DngError::new(
                DngErrorKind::Decode,
                "decoded integer DNG sample count mismatch",
            ));
        }
        return Ok(DecodedSamples::U16 {
            samples: u,
            native_bps,
        });
    }
    Err(DngError::new(
        DngErrorKind::Decode,
        "DNG contained no strips/tiles",
    ))
}

fn decode_parallel_deflate_strips(
    strips: &[&[u8]],
    rows_per_strip: usize,
    layout: &IfdImageLayout,
    order: SampleByteOrder,
) -> Result<DecodedSamples, DngError> {
    let (w, h, spp) = (layout.width, layout.height, layout.spp);
    let raw_len = raw_block_byte_len((w, h, spp), layout.bps, layout.sample_format)?;
    let row_bytes = raw_len / h;
    let chunk = rows_per_strip * row_bytes;
    let mut raw = try_alloc_filled(raw_len, 0_u8, "parallel deflate plane")?;
    let decode_one = |dec: &mut Decompress, (dst, s): (&mut [u8], &[u8])| -> Result<(), DngError> {
        inflate_strip_exact(dec, s, dst)?;
        apply_byte_block_predictor(dst, order, (w, spp), layout.bps, layout.pred)?;
        Ok(())
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    {
        use rayon::prelude::*;
        raw.par_chunks_mut(chunk)
            .zip(strips.par_iter().copied())
            .try_for_each_init(|| Decompress::new(true), decode_one)?;
    }
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    {
        let mut dec = Decompress::new(true);
        for (dst, &s) in raw.chunks_mut(chunk).zip(strips) {
            decode_one(&mut dec, (dst, s))?;
        }
    }
    if layout.sample_format == TIFF_SAMPLE_FORMAT_IEEEFP {
        Ok(DecodedSamples::F32(unpack_ieee_float_samples(
            &raw,
            layout.bps,
            order,
            w * h * spp,
        )?))
    } else {
        Ok(DecodedSamples::U16 {
            samples: unpack_uint_rows(&raw, (w * spp, h), layout.bps, order)?,
            native_bps: layout.bps,
        })
    }
}

fn decode_contiguous_strips(
    strips: &[&[u8]],
    layout: &IfdImageLayout,
    order: SampleByteOrder,
) -> Result<DecodedSamples, DngError> {
    let (w, h, spp) = (layout.width, layout.height, layout.spp);
    let raw_len = raw_block_byte_len((w, h, spp), layout.bps, layout.sample_format)?;
    let mut raw = if layout.comp == TIFF_COMPRESSION_NONE {
        let strip_sum: usize = strips.iter().map(|s| s.len()).sum();
        let word_padded_len = w * h * spp * 2;
        if strip_sum != raw_len {
            if layout.sample_format == TIFF_SAMPLE_FORMAT_UINT
                && (9..=15).contains(&layout.bps)
                && layout.pred == TIFF_PREDICTOR_NONE
                && strip_sum == word_padded_len
            {
                let mut buf = try_with_capacity(word_padded_len, "contiguous padded strip")?;
                for &s in strips {
                    buf.extend_from_slice(s);
                }
                return Ok(DecodedSamples::U16 {
                    samples: unpack_uint_rows(&buf, (w * spp, h), 16, order)?,
                    native_bps: layout.bps,
                });
            }
            return Err(DngError::new(
                DngErrorKind::Decode,
                "uncompressed strip size mismatch",
            ));
        }
        let mut buf = try_with_capacity(raw_len, "contiguous strip")?;
        for &s in strips {
            buf.extend_from_slice(s);
        }
        buf
    } else {
        let mut buf = try_with_capacity(raw_len.saturating_add(1), "contiguous deflate strip")?;
        let mut dec = Decompress::new(true);
        for &s in strips {
            let rem = raw_len.saturating_sub(buf.len());
            inflate_strip(&mut dec, s, &mut buf, rem)?;
        }
        if buf.len() != raw_len {
            return Err(DngError::new(
                DngErrorKind::Decode,
                "Deflate strip length mismatch",
            ));
        }
        buf
    };
    finalize_stream_block(&mut raw, (w, h, spp), layout, order)
}
