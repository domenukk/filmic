//! Unit, accuracy, Huffman Kraft-inequality, `DRI`/`RST0..RST7`, and universal decode tests for
//! [`super::encode_fast_jpeg`].

use wide::f32x8;

use super::{
    dct_simd::fdct_and_quantize_zigzag,
    encode_fast_jpeg,
    huffman::CanonicalHuffmanTable,
    tables::{BLOCK_DIM, NATURAL_INDEX_AT_ZIGZAG, QuantTablePair},
};
use crate::{
    color_science::photo_encoder::{PhotoMetadataPayloads, Rgb8Image, SRGB_ICC_PROFILE},
    constants::{MAX_JPEG_QUALITY, PHOTO_QUALITY_ARCHIVAL, PHOTO_QUALITY_BALANCED, RGB_CHANNELS},
};

const LCG_MULT: u32 = 1_664_525;
const LCG_INC: u32 = 1_013_904_223;
const SEED: u32 = 0xC0DE_CAFE;
const MIN_Q95_PSNR_DB: f64 = 38.0;
const MIN_Q88_PSNR_DB: f64 = 33.0;
const MAX_PIXEL_VALUE_F64: f64 = 255.0;
const PSNR_SCALE: f64 = 10.0;
const DRI_MARKER: [u8; 2] = [0xFF, 0xDD];
const SOF0_MARKER: [u8; 2] = [0xFF, 0xC0];

fn synthetic_textured_rgb(width: u32, height: u32) -> Vec<u8> {
    let safe_w = width.max(1);
    let safe_h = height.max(1);
    let mut state = SEED;
    let mut out = Vec::with_capacity((width as usize) * (height as usize) * RGB_CHANNELS);
    for y in 0..height {
        for x in 0..width {
            state = state.wrapping_mul(LCG_MULT).wrapping_add(LCG_INC);
            let grain = (state >> 26) & 0x07;
            let red = ((x * 240 / safe_w) + grain).min(255);
            let green = ((y * 240 / safe_h) + grain).min(255);
            let blue = (((x + y) * 240 / (safe_w + safe_h)) + grain).min(255);
            out.push(u8::try_from(red).unwrap());
            out.push(u8::try_from(green).unwrap());
            out.push(u8::try_from(blue).unwrap());
        }
    }
    out
}

#[expect(
    clippy::cast_precision_loss,
    reason = "u64 squared pixel error converted to f64 MSE in test oracle"
)]
fn psnr_db(reference: &[u8], decoded: &[u8]) -> f64 {
    assert_eq!(reference.len(), decoded.len());
    let sq_err: u64 = reference
        .iter()
        .zip(decoded.iter())
        .map(|(&a, &b)| {
            let d = u64::from(a.abs_diff(b));
            d * d
        })
        .sum();
    if sq_err == 0 {
        return 99.0;
    }
    let len_u32 = u32::try_from(reference.len()).unwrap_or(u32::MAX);
    let mse = (sq_err as f64) / f64::from(len_u32);
    PSNR_SCALE * ((MAX_PIXEL_VALUE_F64 * MAX_PIXEL_VALUE_F64) / mse).log10()
}

#[test]
#[expect(
    clippy::cast_precision_loss,
    reason = "8x8 DCT test indices 0..8 fit exactly in f32/f64"
)]
fn aan_simd_fdct_matches_exact_cosine_definition_across_all_64_frequencies() {
    let (luma_q_100, _) = QuantTablePair::luma_and_chroma(MAX_JPEG_QUALITY);
    // At quality = 100, every entry of `luma_q_100` is 1, so quantized output equals rounded FDCT!
    assert!(luma_q_100.dqt_zigzag.iter().all(|&q| q == 1));

    let mut block = [[0.0_f32; BLOCK_DIM]; BLOCK_DIM];
    for (r, row) in block.iter_mut().enumerate() {
        for (c, slot) in row.iter_mut().enumerate() {
            let angle = ((r * 5 + c * 3 + 1) as f32) * 0.37;
            *slot = angle.sin() * 110.0 + ((r as f32) - 3.5) * 4.0;
        }
    }
    let rows_simd: [f32x8; BLOCK_DIM] = std::array::from_fn(|r| f32x8::from_array(block[r]));
    let got_zigzag = fdct_and_quantize_zigzag(rows_simd, &luma_q_100);

    let inv_sqrt2 = 0.5_f64.sqrt();
    for (z_idx, &nat_idx) in NATURAL_INDEX_AT_ZIGZAG.iter().enumerate() {
        let v = nat_idx / BLOCK_DIM;
        let u = nat_idx % BLOCK_DIM;
        let cu = if u == 0 { inv_sqrt2 } else { 1.0 };
        let cv = if v == 0 { inv_sqrt2 } else { 1.0 };
        let mut sum = 0.0_f64;
        for (y, row) in block.iter().enumerate() {
            for (x, &sample) in row.iter().enumerate() {
                let cos_u = (((2 * x + 1) * u) as f64 * std::f64::consts::PI / 16.0).cos();
                let cos_v = (((2 * y + 1) * v) as f64 * std::f64::consts::PI / 16.0).cos();
                sum += f64::from(sample) * cos_u * cos_v;
            }
        }
        let exact = 0.25 * cu * cv * sum;
        let diff = (f64::from(got_zigzag[z_idx]) - exact).abs();
        assert!(
            diff <= 0.55,
            "FDCT mismatch at zigzag {z_idx} (v={v}, u={u}): simd={} exact={exact:.3}",
            got_zigzag[z_idx]
        );
    }
}

#[test]
fn canonical_huffman_builder_enforces_16bit_ceiling_and_reserves_all_ones_codeword() {
    const CHECKED_SYMBOL_COUNT: usize = 30;
    // Fibonacci-like exponentially skewed histogram that would exceed depth 24 without Adjust_BITS.
    let mut freqs = [0_u64; 256];
    let mut f0 = 1_u64;
    let mut f1 = 1_u64;
    for slot in freqs.iter_mut().take(CHECKED_SYMBOL_COUNT) {
        *slot = f1;
        let next = f0.saturating_add(f1);
        f0 = f1;
        f1 = next;
    }
    let table = CanonicalHuffmanTable::from_frequencies(0x10, &freqs);
    let total_symbols: usize = table.bits.iter().map(|&c| usize::from(c)).sum();
    assert_eq!(total_symbols, CHECKED_SYMBOL_COUNT);
    assert_eq!(table.huffval.len(), CHECKED_SYMBOL_COUNT);

    // Kraft sum < 2^16 because dummy symbol 256 reserved the strict all-1s prefix.
    let mut kraft_units = 0_u32;
    for (idx, &count) in table.bits.iter().enumerate() {
        let len = u32::try_from(idx + 1).unwrap();
        kraft_units += u32::from(count) * (1_u32 << (16 - len));
    }
    assert!(
        kraft_units < (1_u32 << 16),
        "Kraft units {kraft_units} must be strictly < 65536 so no real symbol is all-ones"
    );
    for &entry in table.codes.iter().take(CHECKED_SYMBOL_COUNT) {
        assert!((1..=16).contains(&entry.len));
        let all_ones = (1_u32 << entry.len) - 1;
        assert_ne!(u32::from(entry.code), all_ones);
    }
}

#[test]
fn odd_and_high_res_dimensions_round_trip_with_dri_rst_exif_xmp_and_high_psnr() {
    let exif_tiff = crate::capture::exif_xmp::build_exif_tiff_body(
        &crate::capture::exif_xmp::PhotoExifMetadata::default(),
        None,
    )
    .expect("build exif");
    let xmp_str = crate::capture::exif_xmp::build_recipe_xmp_packet(
        &crate::recipe::FilmRecipe::default(),
        None,
    )
    .expect("build xmp");
    let meta = PhotoMetadataPayloads {
        exif_tiff: Some(&exif_tiff),
        xmp_packet: Some(xmp_str.as_bytes()),
        icc_profile: Some(SRGB_ICC_PROFILE),
    };

    for (width, height) in [
        (1_u32, 1_u32),
        (13, 17),
        (641, 479),
        (2_732, 3_628),
        (3_072, 4_080),
        (4_000, 3_000),
    ] {
        let pixels = synthetic_textured_rgb(width, height);
        let img = Rgb8Image {
            pixels: &pixels,
            width,
            height,
        };
        for (quality, min_psnr) in [
            (PHOTO_QUALITY_BALANCED, MIN_Q88_PSNR_DB),
            (PHOTO_QUALITY_ARCHIVAL, MIN_Q95_PSNR_DB),
        ] {
            let jpeg = encode_fast_jpeg(img, quality, &meta).expect("encode fast jpeg");
            assert!(
                jpeg.windows(SOF0_MARKER.len()).any(|w| w == SOF0_MARKER),
                "missing interleaved baseline SOF0 on {width}x{height} q={quality}"
            );
            if height > 16 {
                assert!(
                    jpeg.windows(DRI_MARKER.len()).any(|w| w == DRI_MARKER),
                    "expected DRI restart interval marker on {width}x{height} q={quality}"
                );
            }
            let parsed_exif = exif::Reader::new()
                .read_from_container(&mut std::io::Cursor::new(&jpeg))
                .expect("kamadak-exif must parse fast_jpeg APP1 Exif");
            assert!(
                parsed_exif
                    .get_field(exif::Tag::Make, exif::In::PRIMARY)
                    .is_some()
            );

            let decoded = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg)
                .unwrap_or_else(|err| {
                    panic!("zune-jpeg decode failed on {width}x{height} q={quality}: {err}")
                })
                .to_rgb8();
            assert_eq!(decoded.dimensions(), (width, height));
            let psnr = psnr_db(&pixels, decoded.as_raw());
            assert!(
                psnr >= min_psnr,
                "{width}x{height} q={quality}: PSNR {psnr:.2} dB < {min_psnr:.2} dB"
            );
        }
    }
}
