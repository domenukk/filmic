#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use crate::constants::{
    CFA_CHANNELS, WB_EQUALITY_EPSILON, WB_GAIN_IDENTITY, WB_GAIN_MAX, WB_GAIN_Q16_ONE,
    WB_GAIN_Q16_ONE_F32, WB_GAIN_Q16_SHIFT,
};

/// Per-CFA-channel white balance gains (`[R, G, B, E]`, Q16.16 fixed point) applied while a RAW
/// mosaic is normalized, so the demosaiced negative is camera-neutral before grading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawWhiteBalance {
    gains_q16: [u32; CFA_CHANNELS],
}

impl RawWhiteBalance {
    /// Leaves every channel untouched (synthetic negatives, DNGs without `AsShotNeutral`).
    pub const IDENTITY: Self = Self {
        gains_q16: [WB_GAIN_Q16_ONE; CFA_CHANNELS],
    };

    /// Derives neutral gains from rawloader `wb_coeffs` (`[R, G, B, E]` multipliers, i.e.
    /// `1 / AsShotNeutral`; `NaN` when the file carries no white balance).
    ///
    /// The multipliers are normalized by their minimum so every gain is `>= 1.0` (no channel is
    /// darkened, clipping stays at the sensor white point) and capped at [`WB_GAIN_MAX`]. The
    /// second green / emerald position reuses the green gain. Missing, non-finite, non-positive,
    /// or already-equal multipliers yield [`Self::IDENTITY`].
    #[must_use]
    pub fn from_rawloader_coeffs(coeffs: &[f32]) -> Self {
        let [Some(&r), Some(&g), Some(&b)] = [coeffs.first(), coeffs.get(1), coeffs.get(2)] else {
            return Self::IDENTITY;
        };
        let usable = [r, g, b].iter().all(|c| c.is_finite() && *c > 0.0);
        if !usable {
            return Self::IDENTITY;
        }
        let floor = r.min(g).min(b);
        let gain = |c: f32| (c / floor).clamp(WB_GAIN_IDENTITY, WB_GAIN_MAX);
        let gains = [gain(r), gain(g), gain(b), gain(g)];
        if gains
            .iter()
            .all(|gain| (gain - WB_GAIN_IDENTITY).abs() < WB_EQUALITY_EPSILON)
        {
            return Self::IDENTITY;
        }
        Self {
            gains_q16: gains.map(Self::to_q16),
        }
    }

    /// White balance of a decoded RAW image.
    #[must_use]
    pub fn of_image(image: &dng_io::RawImage) -> Self {
        Self::from_rawloader_coeffs(&image.wb_coeffs)
    }

    /// `true` when no channel is scaled.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// Gain of CFA colour `channel` as a float (`1.0` for out-of-range channels).
    #[must_use]
    pub fn gain(&self, channel: usize) -> f32 {
        self.gains_q16
            .get(channel)
            .map_or(WB_GAIN_IDENTITY, |&q16| Self::from_q16(q16))
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "gain is clamped to [1.0, WB_GAIN_MAX] so the Q16.16 value fits in u32"
    )]
    fn to_q16(gain: f32) -> u32 {
        let clamped = gain.clamp(WB_GAIN_IDENTITY, WB_GAIN_MAX);
        if clamped <= WB_GAIN_IDENTITY {
            return WB_GAIN_Q16_ONE;
        }
        let scaled = (f64::from(clamped) * f64::from(WB_GAIN_Q16_ONE_F32)).round();
        let max_q16 = f64::from(WB_GAIN_MAX) * f64::from(WB_GAIN_Q16_ONE_F32);
        u32::try_from(scaled.min(max_q16) as u64).unwrap_or(WB_GAIN_Q16_ONE)
    }

    fn from_q16(q16: u32) -> f32 {
        let hi = u16::try_from(q16 >> WB_GAIN_Q16_SHIFT).unwrap_or(0);
        let lo = u16::try_from(q16 & 0xFFFF).unwrap_or(0);
        f32::from(hi) + f32::from(lo) / WB_GAIN_Q16_ONE_F32
    }

    /// Applies the gain of CFA colour `channel` to a normalized 16-bit sample, saturating at
    /// `u16::MAX`.
    #[inline]
    fn apply(&self, channel: usize, normalized: u16) -> u16 {
        let Some(&q16) = self.gains_q16.get(channel) else {
            return normalized;
        };
        if q16 == WB_GAIN_Q16_ONE {
            return normalized;
        }
        let scaled = (u64::from(normalized) * u64::from(q16)) >> WB_GAIN_Q16_SHIFT;
        u16::try_from(scaled).unwrap_or(u16::MAX)
    }
}

/// Sensor calibration used to scale a Bayer mosaic to the full 16-bit range.
#[derive(Debug, Clone, Copy)]
pub struct RawCalibration<'a> {
    /// Colour filter array layout of the mosaic.
    pub cfa: &'a dng_io::RawCfa,
    /// Per-channel black levels (`[R, G, B, E]`).
    pub blacklevels: &'a [u16; CFA_CHANNELS],
    /// Per-channel white levels (`[R, G, B, E]`).
    pub whitelevels: &'a [u16; CFA_CHANNELS],
    /// Camera-neutral white balance applied after black/white scaling.
    pub white_balance: RawWhiteBalance,
}

impl<'a> RawCalibration<'a> {
    /// Calibration of a decoded RAW image, including its `AsShotNeutral` white balance.
    #[must_use]
    pub fn of_image(image: &'a dng_io::RawImage) -> Self {
        Self {
            cfa: &image.cfa,
            blacklevels: &image.blacklevels,
            whitelevels: &image.whitelevels,
            white_balance: RawWhiteBalance::of_image(image),
        }
    }
}

/// Normalizes raw uncompressed integer Bayer data from sensor black/white levels to the full
/// 16-bit range `[0, 65535]` without white balancing ([`RawWhiteBalance::IDENTITY`]).
pub fn normalize_raw_image(
    width: usize,
    height: usize,
    cfa: &dng_io::RawCfa,
    blacklevels: &[u16; CFA_CHANNELS],
    whitelevels: &[u16; CFA_CHANNELS],
    data: &mut [u16],
) {
    let calibration = RawCalibration {
        cfa,
        blacklevels,
        whitelevels,
        white_balance: RawWhiteBalance::IDENTITY,
    };
    normalize_raw_mosaic(width, height, &calibration, data);
}

/// Normalizes raw uncompressed integer Bayer data from sensor black/white levels to the full
/// 16-bit range `[0, 65535]` and applies the calibration's per-channel white balance gains
/// (saturating at `u16::MAX`).
pub fn normalize_raw_mosaic(
    width: usize,
    height: usize,
    calibration: &RawCalibration<'_>,
    data: &mut [u16],
) {
    let Some(expected_len) = width.checked_mul(height) else {
        log::warn!("normalize_raw_mosaic dimension overflow: {width}x{height}");
        return;
    };
    if data.len() != expected_len || data.is_empty() || width == 0 {
        if data.len() != expected_len {
            log::warn!(
                "normalize_raw_mosaic data length {} does not match {width}x{height}={expected_len}",
                data.len()
            );
        }
        return;
    }

    let RawCalibration {
        cfa,
        blacklevels,
        whitelevels,
        white_balance,
    } = *calibration;

    if blacklevels.iter().all(|&b| b == 0)
        && whitelevels.iter().all(|&w| w == u16::MAX)
        && white_balance.is_identity()
    {
        return;
    }

    let needs_max_sample = whitelevels
        .iter()
        .zip(blacklevels.iter())
        .any(|(&w, &b)| w <= b);
    let max_sample = if needs_max_sample {
        data.iter().copied().max().unwrap_or(0)
    } else {
        0
    };
    let mut channel_bounds = [(0_u32, u32::from(u16::MAX)); CFA_CHANNELS];
    for c in 0..CFA_CHANNELS {
        let black = u32::from(blacklevels[c]);
        let white = if whitelevels[c] > blacklevels[c] {
            u32::from(whitelevels[c])
        } else {
            u32::from(max_sample).max(black.saturating_add(1))
        };
        channel_bounds[c] = (black, white);
    }

    let normalize_row = |(y, row): (usize, &mut [u16])| {
        for (x, pixel) in row.iter_mut().enumerate() {
            let color = cfa.color_at(y, x);
            let Some(&(black, white)) = channel_bounds.get(color) else {
                continue;
            };
            let val = u32::from(*pixel);

            let normalized = if val <= black {
                0
            } else if val >= white {
                u16::MAX
            } else {
                let range = white - black;
                let scaled = (val - black).saturating_mul(u32::from(u16::MAX));
                scaled
                    .checked_div(range)
                    .map_or(0, |div| u16::try_from(div).unwrap_or(u16::MAX))
            };
            *pixel = white_balance.apply(color, normalized);
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    data.par_chunks_exact_mut(width)
        .enumerate()
        .for_each(normalize_row);

    #[cfg(target_arch = "wasm32")]
    data.chunks_exact_mut(width)
        .enumerate()
        .for_each(normalize_row);
}
