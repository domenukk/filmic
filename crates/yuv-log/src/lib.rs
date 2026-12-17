//! Pure-Rust SIMD planar/semi-planar YUV (`I420`, `NV12`, `NV21`, 10-bit `P010`) and `BGRA8888`
//! conversion, bilinear crop-scaling, and 10-bit cinema log transfer curves (`ACEScct AP1`,
//! `HLG10 BT.2020`, `Apple Log BT.2020`, `S-Log3`, `F-Log2`, `V-Log`, `ARRI LogC3`).
//!
//! # Example
//!
//! ```rust
//! use yuv_log::{
//!     CinemaLogCurve, LogTransferKind, YuvLogError, decode_log_frame_10bit_into_linear_rec2020,
//!     encode_linear_rec2020_to_log_10bit,
//! };
//!
//! let scene = [[0.18_f32, 0.18, 0.18], [2.5, 2.0, 1.5]];
//! let codes = encode_linear_rec2020_to_log_10bit(&scene, LogTransferKind::Hlg10Bt2020);
//! let mut out = Vec::new();
//! decode_log_frame_10bit_into_linear_rec2020(&codes, 2, 1, LogTransferKind::Hlg10Bt2020, &mut out)?;
//! assert!((out[0][0] - 0.18).abs() < 0.005 && out[1][0] > 2.4);
//!
//! let slog3 = CinemaLogCurve::SonySLog3.encode(0.18);
//! assert!((CinemaLogCurve::SonySLog3.decode(slog3) - 0.18).abs() < 1.0e-5);
//! # Ok::<(), YuvLogError>(())
//! ```

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod cinema_idt;
mod crop_scale;
mod error;
mod log_curves;
mod media_utils;
mod p010_codec;
mod upright_encode;
mod yuv420_decode;

pub use cinema_idt::{
    ARRI_WIDE_GAMUT_3_TO_REC2020_MATRIX, ARRI_WIDE_GAMUT_4_TO_REC2020_MATRIX, CinemaColorGamut,
    DAVINCI_WIDE_GAMUT_TO_REC2020_MATRIX, DISPLAY_P3_TO_REC2020_MATRIX,
    FILMLIGHT_E_GAMUT_TO_REC2020_MATRIX, PANASONIC_VGAMUT_TO_REC2020_MATRIX, PQ_C1, PQ_C2, PQ_C3,
    PQ_DIFFUSE_WHITE_NITS, PQ_M1, PQ_M2, PQ_REFERENCE_PEAK_NITS, PQ10_LIMITED_BLACK,
    PQ10_LIMITED_PEAK, Pq10Range, REC2020_TO_ARRI_WIDE_GAMUT_3_MATRIX,
    REC2020_TO_ARRI_WIDE_GAMUT_4_MATRIX, REC2020_TO_DAVINCI_WIDE_GAMUT_MATRIX,
    REC2020_TO_DISPLAY_P3_MATRIX, REC2020_TO_FILMLIGHT_E_GAMUT_MATRIX,
    REC2020_TO_PANASONIC_VGAMUT_MATRIX, REC2020_TO_RED_WIDE_GAMUT_RGB_MATRIX,
    REC2020_TO_SONY_SGAMUT3_CINE_MATRIX, REC2020_TO_SRGB_MATRIX,
    RED_WIDE_GAMUT_RGB_TO_REC2020_MATRIX, SONY_SGAMUT3_CINE_TO_REC2020_MATRIX,
    SRGB_TO_REC2020_MATRIX, decode_arri_logc4, decode_arri_logc4_simd,
    decode_cinema_log_plane_to_linear_rec2020_simd, decode_davinci_intermediate,
    decode_davinci_intermediate_simd, decode_filmlight_tlog, decode_filmlight_tlog_simd,
    decode_red_log3g10, decode_red_log3g10_simd, encode_arri_logc4, encode_arri_logc4_simd,
    encode_davinci_intermediate, encode_davinci_intermediate_simd, encode_filmlight_tlog,
    encode_filmlight_tlog_simd, encode_linear_rec2020_plane_to_cinema_log_simd, encode_red_log3g10,
    encode_red_log3g10_simd, pq_st2084_decode_10bit, pq_st2084_encode_10bit, pq_st2084_eotf,
    pq_st2084_eotf_nits, pq_st2084_eotf_simd, pq_st2084_oetf, pq_st2084_oetf_nits,
    pq_st2084_oetf_simd,
};
pub use crop_scale::{
    BgraPlane, BgraPlaneMut, BilinearAxisLuts, BilinearTap, RgbPlane, RgbPlaneMut,
    cached_bilinear_axis_luts, crop_scale_bgra_cpu_into, crop_scale_rgb_cpu_into,
};
pub use error::YuvLogError;
pub use log_curves::{
    AP1_TO_REC2020_MATRIX, CinemaLogCurve, HLG_BT2408_DIFFUSE_WHITE_SCALE, HLG_REFERENCE_PEAK_NITS,
    LOG_10BIT_LUT_LEN, LOG_DISPLAY_CUBE_CHANNELS, LogDecodeLut, LogTransferKind,
    MAX_10BIT_CODE_VALUE, MAX_LOG_DISPLAY_CUBE_EDGE, MIN_LOG_DISPLAY_CUBE_EDGE,
    MIN_LOG_VIDEO_BIT_DEPTH, MP4_COLR_NCLX_BOX_LEN, Mp4ColrBox, REC2020_TO_AP1_MATRIX,
    build_log_decode_lut, build_mp4_colr_box_10bit, decode_apple_log_channel,
    decode_hlg_bt2100_ootf_rgb, decode_hlg_bt2408, decode_log_frame_10bit_into_linear_rec2020,
    decode_log_frame_10bit_into_srgb8, decode_log_frame_10bit_to_srgb8,
    decode_log_linear_lanes_to_linear_rec2020, decode_log_linear_lanes_to_srgb8,
    decode_log_rgb10_block_to_linear_rec2020, decode_log_rgb10_block_to_srgb8,
    decode_log_rgb10_pixel_to_linear_rec2020, decode_log_rgb10_pixel_to_srgb8,
    encode_apple_log_channel, encode_hlg_bt2408, encode_linear_rec2020_pixel_to_log_rgb10,
    encode_linear_rec2020_to_log_10bit, encode_linear_srgb_to_aces_cct_10bit,
    fill_log_display_cube_rgba, hlg_system_gamma_bt2100, linear_srgb_channel_to_u8, log_decode_lut,
};
pub use media_utils::{
    CameraLensFacing, ClipTimingInput, DEFAULT_PREVIEW_ASPECT_TOLERANCE, EncodeDimensions,
    MAX_CPU_PREVIEW_DIMENSION, MIN_CPU_PREVIEW_DIMENSION, MIN_HD_PREVIEW_LONG_SIDE,
    POSTER_BLACK_CHANNEL_THRESHOLD, POSTER_BLACK_SAMPLE_GRID_SIZE, Pcm16Amplitude,
    ResolvedClipTiming, compute_pcm16_amplitude_le, compute_relative_preview_rotation_degrees,
    compute_relative_preview_rotation_degrees_for_facing, compute_upright_texture_dimensions,
    compute_video_stage_transform, compute_video_stage_transform_for_facing,
    fit_even_encode_dimensions, is_quarter_turn_rotated, is_rgb8_frame_effectively_black,
    normalize_degrees_360, rebase_display_sample_times_us, resolve_clip_timing,
    select_preview_yuv_size, snap_to_quarter_turn,
};
pub use p010_codec::{
    I420Planes, LogYuvFrameSpec, YuvBitLayout, YuvColorMatrix, YuvRange, YuvSampleFormat,
    decode_log_yuv420_to_linear_rec2020_into, decode_log_yuv420_to_linear_rec2020_with_scratch,
    decode_log_yuv420_to_srgb8_into, decode_log_yuv420_to_srgb8_with_scratch,
    encode_hlg_rec2020_to_i420_limited, encode_hlg_rec2020_to_p010_limited, encode_rgb8_to_i420,
    encode_rgb8_to_nv12, encode_rgb8_to_nv21, encode_rgb8_to_p010,
};
pub use upright_encode::{
    CHROMA_SUBSAMPLING, ChromaPlacement, ChromaRowMut, ChromaTargetMut, EncodedSample,
    P010_BIT_SHIFT, P010_BYTES_PER_SAMPLE, RgbYuvEncodeRequest, RgbYuvRowEncoder,
    SAMPLE_BLOCK_BYTES, SIMD_LANES, SemiPlanarChromaOrder, SimdLanes, U_LOG_WEIGHTS, U_SDR_WEIGHTS,
    UprightYuvEncoder, V_LOG_WEIGHTS, V_SDR_WEIGHTS, Y_LOG_WEIGHTS, Y_SDR_WEIGHTS, YuvPlaneMut,
    YuvResampleMode, YuvRowEncoder, YuvWeights, compute_aspect_crop_window,
    encode_rgb8_oriented_to_semi_planar_buffer, encode_rgb8_oriented_to_yuv_planes,
    encode_rgb8_to_semi_planar_buffer, encode_rgb8_to_yuv_planes, encode_upright_yuv_to_planes,
    encode_upright_yuv_to_semi_planar_buffer, encode_yuv420_to_semi_planar_buffer,
    encode_yuv420_to_yuv_planes, saturate_u8, saturate_u16,
};
pub use yuv420_decode::{
    OrientedAxisLuts, U_TO_B_FP, U_TO_G_FP, UprightYuv420, V_TO_G_FP, V_TO_R_FP, Yuv420Sampler,
    YuvPlane, YuvToRgbParams, bgra_to_rgb_cpu_into, cached_oriented_axis_luts,
    can_convert_bgra_to_rgb, center_crop_window_coords, decode_upright_yuv_to_rgb,
    fit_dimensions_within, oriented_source_xy, sample_yuv420, yuv_to_rgb_scalar, yuv_to_rgb_simd,
    yuv420_to_rgb_cpu_into,
};
