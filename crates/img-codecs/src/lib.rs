//! Hardware-SIMD image encoding, decoding, Display-P3 / Rec.2020 ICC color management, ISO 21496-1
//! HDR gain-map muxing, and lossless zero-reencode EXIF/XMP re-stamping across JPEG, WebP, and
//! JPEG XL.
//!
//! # Example
//!
//! ```rust
//! # #[cfg(feature = "jxl")]
//! # fn main() -> Result<(), img_codecs::PhotoEncodeError> {
//! use img_codecs::{
//!     PhotoDeliveryFormat, PhotoEncodeRequest, PhotoMetadataPayloads, Rgb8Image,
//!     SRGB_ICC_PROFILE, encode_rgb8_photo, extract_jxl_xmp_packet,
//! };
//!
//! let pixels = [140_u8, 160, 190].repeat(12 * 8);
//! let img = Rgb8Image { pixels: &pixels, width: 12, height: 8 };
//! let xmp = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>";
//! let jxl = encode_rgb8_photo(
//!     img,
//!     &PhotoEncodeRequest {
//!         format: PhotoDeliveryFormat::Jxl,
//!         quality: 100,
//!         metadata: PhotoMetadataPayloads {
//!             exif_tiff: None,
//!             xmp_packet: Some(xmp),
//!             icc_profile: Some(SRGB_ICC_PROFILE),
//!         },
//!     },
//! )?;
//! assert_eq!(extract_jxl_xmp_packet(&jxl).as_deref(), Some(xmp.as_slice()));
//! # Ok(())
//! # }
//! # #[cfg(not(feature = "jxl"))]
//! # fn main() {}
//! ```

#![deny(missing_docs)]

mod bmp;
#[cfg(feature = "exr")]
mod exr_codec;
mod float_formats;
#[cfg(feature = "icc")]
mod gamut_map_yrg;
#[cfg(feature = "icc")]
mod icc;
#[cfg(feature = "icc")]
mod icc_builder;
#[cfg(feature = "icc")]
mod icc_cmm;
#[cfg(feature = "jpeg")]
mod jpeg_mux;
#[cfg(feature = "jpeg")]
mod jpeg_xmp_ext;
#[cfg(feature = "jxl")]
mod jxl_codec;
#[cfg(feature = "jxl")]
mod jxl_color_simd;
#[cfg(feature = "jxl")]
mod jxl_container;
#[cfg(any(feature = "png", feature = "tiff"))]
mod png_meta;
#[cfg(any(feature = "png", feature = "tiff"))]
mod png_tiff_16;
#[cfg(feature = "tiff")]
mod tiff_exif;
mod types;
#[cfg(feature = "webp")]
mod webp_codec;

pub use bmp::{decode_bmp_to_rgb8, encode_rgb8_to_bmp, encode_rgb8_to_bmp_with_options};
#[cfg(feature = "exr")]
pub use exr_codec::{
    DecodedExrImage, EXR_FILE_EXTENSION, EXR_HALF16_MAX_FINITE, EXR_MAGIC_BYTES, EXR_MIME_TYPE,
    ExrChromaticities, ExrCompressionMode, ExrSampleFormat, MAX_EXR_CHANNELS,
    MAX_EXR_DECODED_BYTES, MAX_EXR_DIMENSION, MAX_EXR_LAYERS, MAX_EXR_PIXELS,
    decode_exr_to_linear_rgb, decode_exr_to_linear_rgb_with_limits, encode_linear_rgb_exr, is_exr,
};
pub use float_formats::{
    DecodedPfmImage, DecodedRadianceHdr, MAX_FLOAT_HEADER_BYTES, MAX_FLOAT_IMAGE_DIMENSION,
    MAX_FLOAT_IMAGE_PIXELS, PfmColorType, PfmEndianness, RGBE_MAX_RLE_WIDTH, RGBE_MIN_RLE_WIDTH,
    decode_pfm, decode_radiance_hdr, encode_pfm_grayscale, encode_pfm_rgb,
    encode_pfm_rgb_with_endianness, encode_radiance_hdr, rgbe_decode_pixel_scalar,
    rgbe_decode_row_simd, rgbe_encode_pixel_scalar, rgbe_encode_row_simd,
};
#[cfg(feature = "icc")]
pub use gamut_map_yrg::{
    LMS_2006_D65_TO_REC2020, REC2020_TO_LMS_2006_D65, REC2020_TO_SRGB, YRG_CUSP_KNEE_START,
    YRG_D65_WHITE_G, YRG_D65_WHITE_R, YRG_G_FROM_LM, YRG_L_FROM_RG, YRG_LUMA_WEIGHT_L,
    YRG_LUMA_WEIGHT_M, YRG_M_FROM_RG, YRG_R_FROM_LM, YRG_SDR_WHITE_LUMINANCE,
    gamut_map_and_encode_rec2020_plane_in_place_simd, gamut_map_and_encode_rec2020_yrg,
    gamut_map_linear_rec2020_yrg, gamut_map_rec2020_plane_to_rgb8_simd, lms_2006_to_rec2020,
    lms_2006_to_yrg, rec2020_to_lms_2006, rec2020_to_yrg, ych_to_yrg, yrg_soft_knee_ray_scale,
    yrg_to_lms_2006, yrg_to_rec2020, yrg_to_ych,
};
#[cfg(feature = "icc")]
pub use icc::{
    DISPLAY_P3_TO_REC2020, DISPLAY_P3_TO_SRGB, DisplayP3TransferCurve, REC2020_TO_DISPLAY_P3,
    SRGB_TO_REC2020, classify_icc_profile_bytes, convert_display_p3_rgb8_to_srgb_in_place,
    convert_srgb_rgb8_to_display_p3_in_place, decode_display_p3_rgb8_to_display_rec2020,
    decode_display_p3_rgb8_to_linear_rec2020, detect_embedded_display_p3_profile,
    extract_jpeg_icc_profile, extract_png_icc_profile, extract_webp_icc_profile,
    iec_61966_2_1_eotf, iec_61966_2_1_oetf, srgb_linear_to_f32_lut_4096,
    srgb_linear_to_u8_lut_4096, srgb_u8_to_linear_lut,
};
#[cfg(feature = "icc")]
pub use icc_builder::{
    ICC_BRADFORD_D65_TO_D50, ICC_D50_ILLUMINANT_XYZ, ICC_DISPLAY_P3_D50_COLORANTS,
    ICC_REC2020_D50_COLORANTS, ICC_SRGB_D50_COLORANTS, IccChromaticities, IccMatrixShaperSpec,
    IccTransferCurve, build_display_p3_icc_v4, build_linear_rec2020_icc_v4,
    build_rgb_matrix_shaper_icc_v4, build_srgb_icc_v4,
};
#[cfg(feature = "icc")]
pub use icc_cmm::{
    DetectedIccColorSpace, classify_icc_color_space, composite_rgba8_straight_in_linear,
    convert_srgb_linear_to_display_p3_linear, convert_srgb_u8_to_display_p3_u8,
    extract_container_icc_profile, extract_tiff_icc_profile,
    transform_icc_rgb_f32_to_linear_rec2020, transform_icc_rgb8_to_display_p3_in_place,
    transform_icc_rgb8_to_linear_rec2020, transform_icc_rgb8_to_srgb_in_place,
    transform_icc_rgb16_to_linear_rec2020,
};
#[cfg(all(feature = "jpeg", feature = "gainmap"))]
pub use jpeg_mux::{DecodedUltraHdrJpeg, decode_ultrahdr_jpeg_to_linear_rec2020};
#[cfg(feature = "jpeg")]
pub use jpeg_mux::{
    encode_preview_thumbnail_jpeg, encode_rgb8_jpeg, extract_jpeg_exif_tiff,
    extract_jpeg_xmp_packet, jpeg_sampling_for_quality, replace_jpeg_exif_and_xmp,
    splice_jpeg_metadata,
};
#[cfg(feature = "jpeg")]
pub use jpeg_xmp_ext::{
    MAX_EXTENDED_XMP_CHUNK_BYTES, MAX_EXTENDED_XMP_TOTAL_BYTES, MAX_STANDARD_JPEG_XMP_BYTES,
    XMP_APP1_HEADER, XMP_EXT_APP1_HEADER, append_jpeg_xmp_app1_segments,
    build_jpeg_xmp_app1_segments, extract_jpeg_xmp_packets_with_extended,
};
#[cfg(feature = "jxl")]
pub use jxl_codec::{
    DecodedJxlLinearRec2020, JXL_MAX_DIMENSION, JxlHdrEncoding, JxlMetadata, MAX_JXL_HDR_LINEAR,
    decode_jxl_raw_rgb8, decode_jxl_to_linear_rec2020, encode_linear_rec2020_jxl_hdr,
    encode_rgb8_jxl, encode_rgb8_jxl_slice, encode_rgb16_jxl_slice,
    extract_jxl_tiff_orientation_code,
};
#[cfg(feature = "jxl")]
pub use jxl_color_simd::{
    HLG_REFERENCE_PEAK_NITS, JxlSourcePrimaries, JxlTransferCurve,
    convert_float_frame_to_rec2020_simd, convert_float_frame_to_rgb8_simd,
    encode_linear_rec2020_to_pq_flat_simd, hlg_system_gamma_bt2100,
};
#[cfg(feature = "jxl")]
pub use jxl_container::{
    JXL_CODESTREAM_MAGIC, JXL_CONTAINER_SIGNATURE, extract_jxl_exif_tiff, extract_jxl_gain_map_box,
    extract_jxl_xmp_packet, extract_jxl_xmp_packets, has_jxl_gain_map_box, is_jxl,
    is_jxl_container, replace_jxl_exif_and_xmp,
};
#[cfg(any(feature = "png", feature = "tiff"))]
pub use png_meta::{
    PNG_MAGIC, XMP_ITXT_KEYWORD, extract_png_xmp_packet, is_png, replace_png_exif_and_xmp,
};
#[cfg(any(feature = "png", feature = "tiff"))]
pub use png_tiff_16::{
    DecodedLinearImage, MAX_SCENE_HDR_IMPORT_LINEAR, Rgb16Image, quantize_linear_rec2020_to_rgb16,
    widen_rgb8_to_rgb16,
};
#[cfg(feature = "png")]
pub use png_tiff_16::{decode_png_to_linear_rec2020, encode_rgb8_png, encode_rgb16_png};
#[cfg(feature = "tiff")]
pub use png_tiff_16::{
    decode_tiff_to_linear_rec2020, encode_linear_rec2020_tiff_f32, encode_rgb16_tiff,
};
pub use types::{
    CHROMA_444_MIN_QUALITY, COLOR_SPACE_LABEL_DISPLAY_P3, COLOR_SPACE_LABEL_SRGB, CodecError,
    DISPLAY_P3_ICC_PROFILE, DecodedRgb8, JPEG_FILE_EXTENSION, JPEG_MIME_TYPE, JXL_FILE_EXTENSION,
    JXL_MIME_TYPE, MAX_ENCODE_QUALITY, MIN_ENCODE_QUALITY, OutputColorSpace,
    PHOTO_QUALITY_ARCHIVAL, PHOTO_QUALITY_BALANCED, PREVIEW_THUMBNAIL_JPEG_QUALITY,
    PhotoDeliveryFormat, PhotoEncodeError, PhotoEncodeRequest, PhotoMetadataPayloads,
    PhotoQualityPreset, Rgb8Image, SRGB_ICC_PROFILE, WEBP_FILE_EXTENSION, WEBP_MIME_TYPE,
};
#[cfg(feature = "webp")]
pub use webp_codec::{
    WEBP_LOSSLESS_QUALITY_THRESHOLD, WEBP_MAX_DIMENSION, WebpMetadata, encode_rgb8_webp,
    encode_rgb8_webp_lossless, encode_rgb8_webp_slice, extract_webp_exif_tiff,
    extract_webp_xmp_packet, is_webp, replace_webp_exif_and_xmp, wrap_webp_extended_container,
};

/// Encodes `image` into the container requested by `request` (`Jpeg`, `Webp`, or `Jxl`).
///
/// # Errors
///
/// Returns [`PhotoEncodeError`] on invalid quality, buffer mismatch, disabled feature, or codec error.
pub fn encode_rgb8_photo(
    image: Rgb8Image<'_>,
    request: &PhotoEncodeRequest<'_>,
) -> Result<Vec<u8>, PhotoEncodeError> {
    image.validate()?;
    match request.format {
        PhotoDeliveryFormat::Jpeg => {
            #[cfg(feature = "jpeg")]
            {
                encode_rgb8_jpeg(image, request.quality, &request.metadata)
            }
            #[cfg(not(feature = "jpeg"))]
            {
                Err(PhotoEncodeError::FeatureDisabled("jpeg"))
            }
        }
        PhotoDeliveryFormat::Webp => {
            #[cfg(feature = "webp")]
            {
                encode_rgb8_webp(image, request.quality, &request.metadata)
            }
            #[cfg(not(feature = "webp"))]
            {
                Err(PhotoEncodeError::FeatureDisabled("webp"))
            }
        }
        PhotoDeliveryFormat::Jxl => {
            #[cfg(feature = "jxl")]
            {
                encode_rgb8_jxl(image, request.quality, &request.metadata)
            }
            #[cfg(not(feature = "jxl"))]
            {
                Err(PhotoEncodeError::FeatureDisabled("jxl"))
            }
        }
    }
}

/// Encodes `image` with an optional shoulder-only ISO/TS 21496-1 highlight-headroom gain map
/// (`hdr_headroom_stops in [0.0, 2.0]`; `0.0` emits untouched pure SDR).
///
/// # Errors
///
/// See [`encode_rgb8_photo`].
#[cfg(feature = "gainmap")]
pub fn encode_rgb8_photo_with_headroom(
    image: Rgb8Image<'_>,
    request: &PhotoEncodeRequest<'_>,
    color_space: OutputColorSpace,
    hdr_headroom_stops: f32,
) -> Result<Vec<u8>, PhotoEncodeError> {
    let gamut = match color_space {
        OutputColorSpace::Srgb => gainmap_iso::GainMapGamut::Srgb,
        OutputColorSpace::DisplayP3 => gainmap_iso::GainMapGamut::DisplayP3,
    };
    let cfg = gainmap_iso::ShoulderHeadroomConfig::with_headroom_stops(hdr_headroom_stops);
    if matches!(
        request.format,
        PhotoDeliveryFormat::Jpeg | PhotoDeliveryFormat::Jxl
    ) && let Some(gm) = gainmap_iso::synthesize_display_gain_map_simd(
        image.pixels,
        image.width,
        image.height,
        gamut,
        cfg,
    ) {
        return match request.format {
            PhotoDeliveryFormat::Jpeg => {
                let base = encode_rgb8_jpeg(image, request.quality, &request.metadata)?;
                gainmap_iso::embed_iso21496_in_jpeg(&base, &gm)
                    .map_err(|err| PhotoEncodeError::Jpeg(err.to_string()))
            }
            PhotoDeliveryFormat::Jxl => {
                let q = types::validate_quality(request.quality)?;
                image.validate()?;
                encode_rgb8_jxl_slice(
                    image.pixels,
                    image.width,
                    image.height,
                    q,
                    JxlMetadata {
                        icc_profile: request.metadata.icc_profile,
                        exif_tiff: request.metadata.exif_tiff,
                        xmp: request.metadata.xmp_packet,
                        gain_map: Some(&gm),
                    },
                )
            }
            PhotoDeliveryFormat::Webp => encode_rgb8_photo(image, request),
        };
    }
    encode_rgb8_photo(image, request)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_mismatch_and_bmp_decode_errors_are_typed() {
        let short = Rgb8Image {
            pixels: &[0_u8; 3],
            width: 2,
            height: 2,
        };
        let req = PhotoEncodeRequest {
            format: PhotoDeliveryFormat::Jpeg,
            quality: 90,
            metadata: PhotoMetadataPayloads::default(),
        };
        assert!(matches!(
            encode_rgb8_photo(short, &req),
            Err(PhotoEncodeError::BufferMismatch {
                width: 2,
                height: 2,
                expected: 12,
                actual: 3
            })
        ));
        assert!(matches!(
            decode_bmp_to_rgb8(b"NOT_BMP"),
            Err(PhotoEncodeError::Bmp(_))
        ));
    }

    #[cfg(not(feature = "jpeg"))]
    #[test]
    fn disabled_jpeg_feature_returns_feature_disabled_error() {
        let pixels = [64_u8; 2 * 2 * 3];
        let img = Rgb8Image {
            pixels: &pixels,
            width: 2,
            height: 2,
        };
        let req = PhotoEncodeRequest {
            format: PhotoDeliveryFormat::Jpeg,
            quality: 90,
            metadata: PhotoMetadataPayloads::default(),
        };
        assert!(matches!(
            encode_rgb8_photo(img, &req),
            Err(PhotoEncodeError::FeatureDisabled("jpeg"))
        ));
    }

    #[cfg(not(feature = "webp"))]
    #[test]
    fn disabled_webp_feature_returns_feature_disabled_error() {
        let pixels = [64_u8; 2 * 2 * 3];
        let img = Rgb8Image {
            pixels: &pixels,
            width: 2,
            height: 2,
        };
        let req = PhotoEncodeRequest {
            format: PhotoDeliveryFormat::Webp,
            quality: 90,
            metadata: PhotoMetadataPayloads::default(),
        };
        assert!(matches!(
            encode_rgb8_photo(img, &req),
            Err(PhotoEncodeError::FeatureDisabled("webp"))
        ));
    }

    #[cfg(not(feature = "jxl"))]
    #[test]
    fn disabled_jxl_feature_returns_feature_disabled_error() {
        let pixels = [64_u8; 2 * 2 * 3];
        let img = Rgb8Image {
            pixels: &pixels,
            width: 2,
            height: 2,
        };
        let req = PhotoEncodeRequest {
            format: PhotoDeliveryFormat::Jxl,
            quality: 90,
            metadata: PhotoMetadataPayloads::default(),
        };
        assert!(matches!(
            encode_rgb8_photo(img, &req),
            Err(PhotoEncodeError::FeatureDisabled("jxl"))
        ));
    }
}
