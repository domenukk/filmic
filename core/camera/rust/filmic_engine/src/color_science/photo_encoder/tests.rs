use super::*;
use crate::constants::{
    CHROMA_444_MIN_QUALITY, JPEG_APP2_MARKER, JPEG_SOI_MARKER, PHOTO_QUALITY_ARCHIVAL,
    PHOTO_QUALITY_BALANCED, RGB_CHANNELS,
};

/// Synthetic photo width (`4:3`, 1.3 MP keeps the suite fast while exercising real entropy).
const PHOTO_WIDTH: u32 = 1_344;
/// Synthetic photo height.
const PHOTO_HEIGHT: u32 = 1_008;
/// UI preview long edge.
const PREVIEW_WIDTH: u32 = 1_080;
/// UI preview short edge.
const PREVIEW_HEIGHT: u32 = 810;
/// Deterministic LCG multiplier (Numerical Recipes).
const LCG_MULTIPLIER: u32 = 1_664_525;
/// Deterministic LCG increment (Numerical Recipes).
const LCG_INCREMENT: u32 = 1_013_904_223;
/// Fixed RNG seed.
const RNG_SEED: u32 = 0x5EED_F11C;
/// Bits shifted off the LCG state to obtain the noise byte.
const NOISE_SHIFT: u32 = 24;
/// Sensor-like noise amplitude mask (`0..=15` code values).
const NOISE_MASK: u32 = 0x0F;
/// Period of the synthetic texture stripes in pixels.
const TEXTURE_PERIOD: u32 = 37;
/// JPEG Start-Of-Frame (baseline) marker code.
const JPEG_SOF0: u8 = 0xC0;
/// JPEG Start-Of-Frame (progressive) marker code.
const JPEG_SOF2: u8 = 0xC2;
/// Packed luma sampling factor byte for 4:4:4 (`H = 1, V = 1`).
const LUMA_SAMPLING_444: u8 = 0x11;
/// Packed luma sampling factor byte for 4:2:0 (`H = 2, V = 2`).
const LUMA_SAMPLING_420: u8 = 0x22;
/// Offset from the SOF marker to the first component's sampling byte.
const SOF_FIRST_COMPONENT_SAMPLING_OFFSET: usize = 11;
/// Upper bound (bytes) for a 1080 px `4:4:4` preview JPEG (BMP would be 2.62 MB).
const MAX_PREVIEW_THUMBNAIL_BYTES: usize = 256 * 1024;
/// Maximum fraction (percent) of the legacy `image` q88 JPEG size the optimized q88 JPEG may use.
const MAX_BALANCED_SIZE_PERCENT_OF_LEGACY: usize = 95;
/// Maximum fraction (percent) of the archival q95 4:4:4 size the balanced q88 4:2:0 JPEG may use.
const MAX_BALANCED_SIZE_PERCENT_OF_ARCHIVAL: usize = 50;
/// Maximum fraction (percent) of the 24-bit BMP size the preview thumbnail may use.
const MAX_THUMBNAIL_PERCENT_OF_BMP: usize = 10;
/// Percentage denominator.
const PERCENT: usize = 100;
/// Deliberately invalid quality.
const INVALID_QUALITY: u8 = 101;
/// Sample XMP payload.
const SAMPLE_XMP: &[u8] = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>";

fn synthetic_photo(width: u32, height: u32) -> Vec<u8> {
    let mut state = RNG_SEED;
    let mut pixels = Vec::with_capacity((width * height) as usize * RGB_CHANNELS);
    for y in 0..height {
        for x in 0..width {
            state = state
                .wrapping_mul(LCG_MULTIPLIER)
                .wrapping_add(LCG_INCREMENT);
            let noise = (state >> NOISE_SHIFT) & NOISE_MASK;
            let stripe = if (x / TEXTURE_PERIOD + y / TEXTURE_PERIOD).is_multiple_of(2) {
                NOISE_MASK
            } else {
                0
            };
            // Smooth colour gradients plus luma-only texture and grain, like a demosaiced and
            // denoised photo (chroma noise is far weaker than luma noise in real captures).
            let luma_detail = noise + stripe;
            let r = x * u32::from(u8::MAX) / width;
            let g = y * u32::from(u8::MAX) / height;
            let b = (x + y) * u32::from(u8::MAX) / (width + height);
            pixels.extend(
                [r, g, b].map(|c| u8::try_from((c + luma_detail).min(u32::from(u8::MAX))).unwrap()),
            );
        }
    }
    pixels
}

/// `(SOF marker code, packed luma sampling byte)` of a JPEG stream.
fn frame_type_and_luma_sampling(jpeg: &[u8]) -> (u8, u8) {
    let pos = jpeg
        .windows(2)
        .position(|w| w[0] == 0xFF && matches!(w[1], JPEG_SOF0 | JPEG_SOF2))
        .expect("SOF0/SOF2 marker");
    (
        jpeg[pos + 1],
        jpeg[pos + SOF_FIRST_COMPONENT_SAMPLING_OFFSET],
    )
}

fn legacy_image_crate_jpeg(pixels: &[u8], width: u32, height: u32, quality: u8) -> Vec<u8> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
        .encode(pixels, width, height, image::ExtendedColorType::Rgb8)
        .unwrap();
    out
}

#[test]
fn delivery_format_extensions_mime_types_and_presets() {
    assert_eq!(PhotoDeliveryFormat::default(), PhotoDeliveryFormat::Jpeg);
    assert_eq!(PhotoDeliveryFormat::Jpeg.file_extension(), "jpg");
    assert_eq!(PhotoDeliveryFormat::Webp.file_extension(), "webp");
    assert_eq!(PhotoDeliveryFormat::Jpeg.mime_type(), "image/jpeg");
    assert_eq!(PhotoDeliveryFormat::Webp.mime_type(), "image/webp");
    assert_eq!(
        PhotoDeliveryFormat::from_file_extension("JPEG"),
        Some(PhotoDeliveryFormat::Jpeg)
    );
    assert_eq!(
        PhotoDeliveryFormat::from_file_extension("WebP"),
        Some(PhotoDeliveryFormat::Webp)
    );
    assert_eq!(PhotoDeliveryFormat::from_file_extension("png"), None);
    assert_eq!(
        PhotoQualityPreset::Archival.quality(),
        PHOTO_QUALITY_ARCHIVAL
    );
    assert_eq!(
        PhotoQualityPreset::Balanced.quality(),
        PHOTO_QUALITY_BALANCED
    );
}

#[test]
fn jpeg_uses_444_at_archival_quality_and_420_below() {
    let pixels = synthetic_photo(PREVIEW_WIDTH, PREVIEW_HEIGHT);
    let image = Rgb8Image {
        pixels: &pixels,
        width: PREVIEW_WIDTH,
        height: PREVIEW_HEIGHT,
    };
    let none = PhotoMetadataPayloads::default();
    let archival = encode_rgb8_jpeg(image, CHROMA_444_MIN_QUALITY, &none).unwrap();
    let balanced = encode_rgb8_jpeg(image, PHOTO_QUALITY_BALANCED, &none).unwrap();
    assert_eq!(
        frame_type_and_luma_sampling(&archival),
        (JPEG_SOF0, LUMA_SAMPLING_444)
    );
    assert_eq!(
        frame_type_and_luma_sampling(&balanced),
        (JPEG_SOF0, LUMA_SAMPLING_420)
    );
    for jpeg in [&archival, &balanced] {
        let decoded = image::load_from_memory(jpeg).unwrap();
        assert_eq!(
            (decoded.width(), decoded.height()),
            (PREVIEW_WIDTH, PREVIEW_HEIGHT)
        );
    }
}

#[test]
fn balanced_jpeg_is_far_smaller_than_legacy_444_encoder() {
    let pixels = synthetic_photo(PHOTO_WIDTH, PHOTO_HEIGHT);
    let image = Rgb8Image {
        pixels: &pixels,
        width: PHOTO_WIDTH,
        height: PHOTO_HEIGHT,
    };
    let none = PhotoMetadataPayloads::default();
    let optimized = encode_rgb8_jpeg(image, PHOTO_QUALITY_BALANCED, &none).unwrap();
    let archival = encode_rgb8_jpeg(image, PHOTO_QUALITY_ARCHIVAL, &none).unwrap();
    let legacy =
        legacy_image_crate_jpeg(&pixels, PHOTO_WIDTH, PHOTO_HEIGHT, PHOTO_QUALITY_BALANCED);
    assert!(
        optimized.len() * PERCENT < legacy.len() * MAX_BALANCED_SIZE_PERCENT_OF_LEGACY,
        "optimized q88 {} bytes vs legacy q88 {} bytes",
        optimized.len(),
        legacy.len()
    );
    assert!(
        optimized.len() * PERCENT < archival.len() * MAX_BALANCED_SIZE_PERCENT_OF_ARCHIVAL,
        "balanced q88 4:2:0 {} bytes vs archival q95 4:4:4 {} bytes",
        optimized.len(),
        archival.len()
    );
}

#[test]
fn jpeg_and_webp_embed_exif_xmp_and_icc() {
    let pixels = synthetic_photo(PREVIEW_WIDTH, PREVIEW_HEIGHT);
    let image = Rgb8Image {
        pixels: &pixels,
        width: PREVIEW_WIDTH,
        height: PREVIEW_HEIGHT,
    };
    let exif_tiff = crate::capture::exif_xmp::build_exif_tiff_body(
        &crate::capture::exif_xmp::PhotoExifMetadata::default(),
        None,
    )
    .unwrap();
    let metadata = PhotoMetadataPayloads {
        exif_tiff: Some(&exif_tiff),
        xmp_packet: Some(SAMPLE_XMP),
        icc_profile: Some(SRGB_ICC_PROFILE),
    };
    for format in [PhotoDeliveryFormat::Jpeg, PhotoDeliveryFormat::Webp] {
        let request = PhotoEncodeRequest {
            format,
            quality: PHOTO_QUALITY_BALANCED,
            metadata,
        };
        let encoded = encode_rgb8_photo(image, &request).unwrap();
        let parsed = exif::Reader::new()
            .read_from_container(&mut std::io::Cursor::new(&encoded))
            .unwrap();
        assert!(
            parsed
                .get_field(exif::Tag::Make, exif::In::PRIMARY)
                .is_some()
        );
        assert!(
            encoded.windows(SAMPLE_XMP.len()).any(|w| w == SAMPLE_XMP),
            "{format:?} XMP missing"
        );
        let decoded = image::load_from_memory(&encoded).unwrap();
        assert_eq!(
            (decoded.width(), decoded.height()),
            (PREVIEW_WIDTH, PREVIEW_HEIGHT)
        );
    }
}

#[test]
fn preview_thumbnail_is_compact_compared_to_bmp() {
    let pixels = synthetic_photo(PREVIEW_WIDTH, PREVIEW_HEIGHT);
    let thumbnail = encode_preview_thumbnail_jpeg(Rgb8Image {
        pixels: &pixels,
        width: PREVIEW_WIDTH,
        height: PREVIEW_HEIGHT,
    })
    .unwrap();
    let bmp = crate::scopes::encode_rgb_to_bmp(&pixels, PREVIEW_WIDTH, PREVIEW_HEIGHT);
    assert_eq!(
        frame_type_and_luma_sampling(&thumbnail),
        (JPEG_SOF0, LUMA_SAMPLING_444),
        "UI preview JPEG must keep 4:4:4 chroma so zoomed dark grays never band into 16x16 blocks"
    );
    assert!(
        thumbnail.len() < MAX_PREVIEW_THUMBNAIL_BYTES,
        "{}",
        thumbnail.len()
    );
    assert!(thumbnail.len() * PERCENT < bmp.len() * MAX_THUMBNAIL_PERCENT_OF_BMP);
}

#[test]
fn invalid_inputs_are_rejected() {
    let pixels = synthetic_photo(PREVIEW_WIDTH, PREVIEW_HEIGHT);
    let image = Rgb8Image {
        pixels: &pixels,
        width: PREVIEW_WIDTH,
        height: PREVIEW_HEIGHT,
    };
    let none = PhotoMetadataPayloads::default();
    assert!(matches!(
        encode_rgb8_jpeg(image, INVALID_QUALITY, &none),
        Err(PhotoEncodeError::InvalidQuality(INVALID_QUALITY))
    ));
    let truncated = Rgb8Image {
        pixels: &pixels[1..],
        ..image
    };
    assert!(matches!(
        encode_rgb8_webp(truncated, PHOTO_QUALITY_BALANCED, &none),
        Err(PhotoEncodeError::BufferMismatch { .. })
    ));
}

/// Tiny preview width matching the darkroom parity fixtures.
const TINY_WIDTH: u32 = 32;
/// Tiny preview height matching the darkroom parity fixtures.
const TINY_HEIGHT: u32 = 24;
/// Mean absolute per-sample error (LSB) tolerated for a smooth gradient.
const MAX_ARCHIVAL_MEAN_ABS_ERROR: u64 = 3;

fn smooth_gradient(width: u32, height: u32) -> Vec<u8> {
    (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            [
                x * u32::from(u8::MAX) / width,
                y * u32::from(u8::MAX) / height,
                (x + y) * u32::from(u8::MAX) / (width + height),
            ]
            .map(|c| u8::try_from(c).unwrap())
        })
        .collect()
}

#[test]
fn jpeg_and_webp_decode_back_to_the_source_pixels() {
    for (width, height) in [(PREVIEW_WIDTH, PREVIEW_HEIGHT), (TINY_WIDTH, TINY_HEIGHT)] {
        let pixels = smooth_gradient(width, height);
        let image = Rgb8Image {
            pixels: &pixels,
            width,
            height,
        };
        let none = PhotoMetadataPayloads::default();
        for (label, encoded) in [
            (
                "jpeg q95",
                encode_rgb8_jpeg(image, PHOTO_QUALITY_ARCHIVAL, &none).unwrap(),
            ),
            (
                "jpeg q88",
                encode_rgb8_jpeg(image, PHOTO_QUALITY_BALANCED, &none).unwrap(),
            ),
            ("thumbnail", encode_preview_thumbnail_jpeg(image).unwrap()),
            (
                "webp q95",
                encode_rgb8_webp(image, PHOTO_QUALITY_ARCHIVAL, &none).unwrap(),
            ),
        ] {
            let decoded = image::load_from_memory(&encoded)
                .unwrap()
                .to_rgb8()
                .into_raw();
            let total: u64 = decoded
                .iter()
                .zip(&pixels)
                .map(|(&a, &b)| u64::from(a.abs_diff(b)))
                .sum();
            let samples = u64::try_from(pixels.len()).unwrap();
            assert!(
                total <= samples * MAX_ARCHIVAL_MEAN_ABS_ERROR,
                "{label} {width}x{height}: mean abs error {total}/{samples}"
            );
        }
    }
}

#[test]
fn archival_q100_interleaved_sof0_preserves_saturated_bands_and_places_icc_after_soi() {
    const BAND_SCENE_DIM: u32 = 32;
    const BAND_ROWS: u32 = 8;
    const MAX_Q100_CHANNEL_ERR: u8 = 2;
    const BAND_COLORS: [[u8; RGB_CHANNELS]; 4] = [
        [255, 255, 255],
        [219, 254, 90],
        [172, 115, 91],
        [52, 214, 101],
    ];

    let pixels: Vec<u8> = (0..BAND_SCENE_DIM)
        .flat_map(|y| {
            let color = BAND_COLORS[(y / BAND_ROWS) as usize];
            (0..BAND_SCENE_DIM).flat_map(move |_| color)
        })
        .collect();
    let image = Rgb8Image {
        pixels: &pixels,
        width: BAND_SCENE_DIM,
        height: BAND_SCENE_DIM,
    };
    let encoded = encode_rgb8_jpeg(
        image,
        MAX_JPEG_QUALITY,
        &PhotoMetadataPayloads {
            icc_profile: Some(SRGB_ICC_PROFILE),
            ..PhotoMetadataPayloads::default()
        },
    )
    .expect("encode Q100");
    assert_eq!(&encoded[..JPEG_SOI_MARKER.len()], &JPEG_SOI_MARKER);
    assert_eq!(&encoded[JPEG_SOI_MARKER.len()..4], &JPEG_APP2_MARKER);
    let decoded = image::load_from_memory(&encoded)
        .expect("decode Q100 via zune-jpeg")
        .to_rgb8()
        .into_raw();
    for (idx, (&got, &exp)) in decoded.iter().zip(&pixels).enumerate() {
        assert!(
            got.abs_diff(exp) <= MAX_Q100_CHANNEL_ERR,
            "byte {idx}: decoded {got} vs expected {exp}"
        );
    }
}
