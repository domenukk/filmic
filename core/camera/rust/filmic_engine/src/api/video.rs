//! Video and 10-bit Log video frame development API endpoints (`S7`, `S7b`, `S13.3`).

use serde::{Deserialize, Serialize};

use crate::{
    capture::error::{CaptureError as FilmicError, CaptureErrorKind},
    recipe::FilmRecipe,
    video_pipeline::LogTransferKind,
};

/// Error message when attempting to develop a frame with [`HardwareLogSource::None`].
const ERR_NONE_LOG_SOURCE: &str = "cannot develop log video frame with HardwareLogSource::None";

/// Base frame index for single video frame grading (`S13.3`).
const SINGLE_FRAME_INDEX: u64 = 0;

/// Hardware 10-bit / RAW log video source capability (`S7b`, `S13.3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum HardwareLogSource {
    /// No log transfer encoding applied (standard dynamic range).
    #[default]
    None,
    /// Apple Log transfer function in BT.2020 color space.
    AppleLog,
    /// Hybrid Log-Gamma 10-bit transfer function in BT.2020 color space.
    Hlg10,
    /// Filmic Log curve generated from sensor RAW (`ACEScct` AP1 color space).
    FilmicLogFromRaw,
}

impl HardwareLogSource {
    /// Maps [`HardwareLogSource`] to the corresponding [`LogTransferKind`].
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::InvalidInput`] if the log source is [`HardwareLogSource::None`].
    pub fn to_log_transfer_kind(self) -> Result<LogTransferKind, FilmicError> {
        match self {
            Self::FilmicLogFromRaw => Ok(LogTransferKind::AcesCctAp1),
            Self::Hlg10 => Ok(LogTransferKind::Hlg10Bt2020),
            Self::AppleLog => Ok(LogTransferKind::AppleLogBt2020),
            Self::None => Err(FilmicError::new(
                CaptureErrorKind::InvalidInput,
                ERR_NONE_LOG_SOURCE,
            )),
        }
    }
}

impl From<LogTransferKind> for HardwareLogSource {
    fn from(kind: LogTransferKind) -> Self {
        match kind {
            LogTransferKind::AcesCctAp1 => Self::FilmicLogFromRaw,
            LogTransferKind::Hlg10Bt2020 => Self::Hlg10,
            LogTransferKind::AppleLogBt2020 => Self::AppleLog,
        }
    }
}

/// Develops a 10-bit Log RGB video frame into a graded 8-bit sRGB frame (`S7b`, `S13.3`).
///
/// Accepts a 10-bit RGB buffer (`log_frame_10bit` where code values are in `[0, 1023]`),
/// dimensions `width` and `height`, target [`FilmRecipe`], and [`HardwareLogSource`].
///
/// # Errors
///
/// Returns [`FilmicError`] if:
/// - `source` is [`HardwareLogSource::None`].
/// - `width` or `height` is 0.
/// - `log_frame_10bit.len()` is not `width * height * 3`.
/// - Any 10-bit code value exceeds 1023.
#[flutter_rust_bridge::frb(sync)]
pub fn develop_log_video_frame(
    log_frame_10bit: Vec<u16>,
    width: u32,
    height: u32,
    recipe: FilmRecipe,
    source: HardwareLogSource,
) -> Result<Vec<u8>, FilmicError> {
    let transfer = source.to_log_transfer_kind()?;
    let sanitized_recipe = crate::recipe::sanitize_recipe(recipe);
    crate::video_pipeline::develop_log_frame_10bit_to_graded_rgb8(
        &log_frame_10bit,
        width,
        height,
        transfer,
        &sanitized_recipe,
        None,
        SINGLE_FRAME_INDEX,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        constants::RGB_CHANNELS,
        video_pipeline::encode_linear_srgb_to_aces_cct_10bit,
    };

    const TEST_WIDTH: u32 = 4;
    const TEST_HEIGHT: u32 = 4;
    const INVALID_CODE_VALUE: u16 = 1024;
    const VALID_MID_CODE_VALUE: u16 = 512;

    #[test]
    fn test_hardware_log_source_mapping_and_conversion() {
        assert_eq!(
            HardwareLogSource::FilmicLogFromRaw.to_log_transfer_kind().expect("raw to transfer"),
            LogTransferKind::AcesCctAp1
        );
        assert_eq!(
            HardwareLogSource::Hlg10.to_log_transfer_kind().expect("hlg10 to transfer"),
            LogTransferKind::Hlg10Bt2020
        );
        assert_eq!(
            HardwareLogSource::AppleLog.to_log_transfer_kind().expect("apple to transfer"),
            LogTransferKind::AppleLogBt2020
        );
        assert!(HardwareLogSource::None.to_log_transfer_kind().is_err());

        assert_eq!(
            HardwareLogSource::from(LogTransferKind::AcesCctAp1),
            HardwareLogSource::FilmicLogFromRaw
        );
        assert_eq!(
            HardwareLogSource::from(LogTransferKind::Hlg10Bt2020),
            HardwareLogSource::Hlg10
        );
        assert_eq!(
            HardwareLogSource::from(LogTransferKind::AppleLogBt2020),
            HardwareLogSource::AppleLog
        );
    }

    #[test]
    fn test_develop_log_video_frame_success_and_validations() {
        let pixel_count = (TEST_WIDTH * TEST_HEIGHT) as usize;
        let mut linear = Vec::with_capacity(pixel_count * RGB_CHANNELS);
        for idx in 0..pixel_count {
            #[expect(
                clippy::cast_precision_loss,
                reason = "small test pixel index fits losslessly in f32"
            )]
            let t = (idx as f32 + 1.0) / (pixel_count as f32 + 2.0);
            linear.push(0.1 + 0.8 * t);
            linear.push(0.2 + 0.6 * (1.0 - t));
            linear.push(0.3 + 0.5 * t);
        }

        let log_frame = encode_linear_srgb_to_aces_cct_10bit(&linear);
        let recipe = FilmRecipe::default();

        let developed = develop_log_video_frame(
            log_frame.clone(),
            TEST_WIDTH,
            TEST_HEIGHT,
            recipe.clone(),
            HardwareLogSource::FilmicLogFromRaw,
        )
        .expect("log video frame should develop into graded rgb8");

        assert_eq!(developed.len(), pixel_count * RGB_CHANNELS);

        // Validation: None source fails
        let err_none = develop_log_video_frame(
            log_frame.clone(),
            TEST_WIDTH,
            TEST_HEIGHT,
            recipe.clone(),
            HardwareLogSource::None,
        );
        assert!(err_none.is_err());

        // Validation: zero width fails
        let err_zero = develop_log_video_frame(
            log_frame.clone(),
            0,
            TEST_HEIGHT,
            recipe.clone(),
            HardwareLogSource::FilmicLogFromRaw,
        );
        assert!(err_zero.is_err());

        // Validation: wrong buffer length fails
        let err_len = develop_log_video_frame(
            vec![VALID_MID_CODE_VALUE; 10],
            TEST_WIDTH,
            TEST_HEIGHT,
            recipe.clone(),
            HardwareLogSource::FilmicLogFromRaw,
        );
        assert!(err_len.is_err());

        // Validation: code value exceeding 1023 fails
        let mut overflow_frame = log_frame;
        overflow_frame[0] = INVALID_CODE_VALUE;
        let err_overflow = develop_log_video_frame(
            overflow_frame,
            TEST_WIDTH,
            TEST_HEIGHT,
            recipe,
            HardwareLogSource::FilmicLogFromRaw,
        );
        assert!(err_overflow.is_err());
    }
}
