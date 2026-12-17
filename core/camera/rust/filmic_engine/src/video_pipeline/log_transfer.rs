//! 10-bit ISO BMFF `colr` (`nclx`) container tags and 10-bit Log (`ACEScct`, `HLG10`, `AppleLog`)
//! frame encoding/decoding delegated to [`yuv_log`], plus post-development grading (`S7b`).

#[cfg(test)]
pub use yuv_log::decode_apple_log_channel;
pub use yuv_log::{
    LOG_10BIT_LUT_LEN, LOG_DISPLAY_CUBE_CHANNELS, LogDecodeLut, LogTransferKind,
    MAX_10BIT_CODE_VALUE, MAX_LOG_DISPLAY_CUBE_EDGE, MIN_LOG_DISPLAY_CUBE_EDGE,
    MIN_LOG_VIDEO_BIT_DEPTH, MP4_COLR_NCLX_BOX_LEN, build_log_decode_lut,
    decode_log_linear_lanes_to_linear_rec2020, decode_log_rgb10_block_to_linear_rec2020,
    decode_log_rgb10_block_to_srgb8, decode_log_rgb10_pixel_to_linear_rec2020,
    decode_log_rgb10_pixel_to_srgb8, encode_linear_rec2020_pixel_to_log_rgb10,
    encode_linear_rec2020_to_log_10bit, encode_linear_srgb_to_aces_cct_10bit,
    linear_srgb_channel_to_u8, log_decode_lut,
};

/// ISO BMFF `colr` (`nclx`) 19-byte atom payload (`S7b`).
pub type Mp4ColrBox = [u8; MP4_COLR_NCLX_BOX_LEN];

use super::prepare_log_video_frame_recipe;
use crate::{
    capture::error::{CaptureError, CaptureErrorKind},
    constants::RGB_CHANNELS,
    pipeline::grading::{
        grade_scene_rec2020_plane_into_or_fallback,
        grade_scene_rec2020_plane_owned_with_noise_or_fallback,
    },
    presets::FilmStockId,
    recipe::FilmRecipe,
};

/// Maximum number of 10-bit Log frames developed in a single in-memory batch.
pub const MAX_LOG_CLIP_BATCH_FRAMES: usize = 300;

#[inline]
fn invalid_log_input(err: &yuv_log::YuvLogError) -> CaptureError {
    CaptureError::new(CaptureErrorKind::InvalidInput, err.to_string())
}

/// Builds the 19-byte ISO BMFF `colr` (`nclx`) container atom for a 10-bit Log MP4/MOV track (`S7b`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] when `bit_depth < 10`.
pub fn build_mp4_colr_box_10bit(
    transfer: LogTransferKind,
    bit_depth: u8,
) -> Result<Mp4ColrBox, CaptureError> {
    yuv_log::build_mp4_colr_box_10bit(transfer, bit_depth).map_err(|err| invalid_log_input(&err))
}

/// Fills `out_rgba` with an `edge³` lattice mapping Log-encoded `R'G'B'` (`0..=1`) to
/// display-referred `RGBA` `f32` (`[0..=1]`, alpha `1.0`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `edge` is outside `2..=65` or `out_rgba.len() != edge³ × 4`.
pub fn fill_log_display_cube_rgba(
    transfer: LogTransferKind,
    edge: usize,
    out_rgba: &mut [f32],
) -> Result<(), CaptureError> {
    yuv_log::fill_log_display_cube_rgba(transfer, edge, out_rgba)
        .map_err(|err| invalid_log_input(&err))
}

/// Decodes a 10-bit Log RGB frame (`[0..1023]` per channel) into caller-provided unbounded
/// `Linear Rec.2020 (D65)` pixels (`S60.2`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if dimensions are zero, sample count mismatches, or
/// any sample exceeds [`MAX_10BIT_CODE_VALUE`].
pub fn decode_log_frame_10bit_into_linear_rec2020(
    log_rgb10: &[u16],
    width: u32,
    height: u32,
    transfer: LogTransferKind,
    out_linear_rec2020: &mut Vec<[f32; RGB_CHANNELS]>,
) -> Result<(), CaptureError> {
    yuv_log::decode_log_frame_10bit_into_linear_rec2020(
        log_rgb10,
        width,
        height,
        transfer,
        out_linear_rec2020,
    )
    .map_err(|err| invalid_log_input(&err))
}

/// Decodes a 10-bit Log RGB frame (`[0..1023]` per channel) into a caller-provided 8-bit sRGB
/// buffer (`S7b`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if dimensions are zero, sample count mismatches, or
/// any sample exceeds [`MAX_10BIT_CODE_VALUE`].
pub fn decode_log_frame_10bit_into_srgb8(
    log_rgb10: &[u16],
    width: u32,
    height: u32,
    transfer: LogTransferKind,
    out_srgb8: &mut Vec<u8>,
) -> Result<(), CaptureError> {
    yuv_log::decode_log_frame_10bit_into_srgb8(log_rgb10, width, height, transfer, out_srgb8)
        .map_err(|err| invalid_log_input(&err))
}

/// Develops a 10-bit Log RGB frame (`[0..1023]` per channel) into a graded 8-bit RGB frame
/// through the unified unbounded `SceneLinearRec2020` (`is_raw = 1`) pipeline (`S7b`, `S60.2`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if dimensions are zero, sample count mismatches, or
/// any sample exceeds [`MAX_10BIT_CODE_VALUE`].
pub fn develop_log_frame_10bit_to_graded_rgb8(
    log_rgb10: &[u16],
    width: u32,
    height: u32,
    transfer: LogTransferKind,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    frame_index: u64,
) -> Result<Vec<u8>, CaptureError> {
    let mut linear_rec2020 = Vec::new();
    decode_log_frame_10bit_into_linear_rec2020(
        log_rgb10,
        width,
        height,
        transfer,
        &mut linear_rec2020,
    )?;
    let frame_recipe = prepare_log_video_frame_recipe(recipe, frame_index);
    let (graded, execution_backend) = grade_scene_rec2020_plane_owned_with_noise_or_fallback(
        linear_rec2020,
        width,
        height,
        &frame_recipe,
        None,
        stock_id,
        None,
    );
    log::trace!("developed 10-bit log frame via {execution_backend}");
    Ok(graded)
}

/// Develops a sequence of 10-bit Log frames into graded 8-bit RGB frames through the unified
/// `SceneLinearRec2020` pipeline, reusing a single working buffer across frames (`S7b`, `S60.2`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `frames_rgb10` is empty, exceeds
/// [`MAX_LOG_CLIP_BATCH_FRAMES`], or contains an invalid frame.
pub fn develop_log_clip_frames(
    frames_rgb10: &[Vec<u16>],
    width: u32,
    height: u32,
    transfer: LogTransferKind,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<Vec<Vec<u8>>, CaptureError> {
    if frames_rgb10.is_empty() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "cannot develop an empty log video clip",
        ));
    }
    if frames_rgb10.len() > MAX_LOG_CLIP_BATCH_FRAMES {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "batch frame count {} exceeds maximum in-memory limit ({MAX_LOG_CLIP_BATCH_FRAMES} frames)",
                frames_rgb10.len()
            ),
        ));
    }
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let out_byte_len = pixel_count.saturating_mul(RGB_CHANNELS);
    let mut linear_rec2020 = Vec::with_capacity(pixel_count);
    let mut graded_frames = Vec::with_capacity(frames_rgb10.len());
    for (idx, frame) in frames_rgb10.iter().enumerate() {
        crate::workload_priority::yield_video_development_if_needed();
        decode_log_frame_10bit_into_linear_rec2020(
            frame,
            width,
            height,
            transfer,
            &mut linear_rec2020,
        )?;
        let frame_index = u64::try_from(idx).unwrap_or(0);
        let frame_recipe = prepare_log_video_frame_recipe(recipe, frame_index);
        let mut graded = vec![0u8; out_byte_len];
        let execution_backend = grade_scene_rec2020_plane_into_or_fallback(
            &linear_rec2020,
            &mut graded,
            (width, height),
            &frame_recipe,
            None,
            stock_id,
            None,
        );
        log::trace!("developed 10-bit log clip frame {frame_index} via {execution_backend}");
        graded_frames.push(graded);
    }
    Ok(graded_frames)
}
