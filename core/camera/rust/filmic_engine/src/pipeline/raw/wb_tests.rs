//! Tests for [`RawWhiteBalance`] and [`normalize_raw_mosaic`]: the `AsShotNeutral` gains that
//! make a developed RAW negative camera-neutral.

use std::io::Cursor;

use super::*;
use crate::{
    constants::{CFA_CHANNELS, WB_GAIN_IDENTITY, WB_GAIN_MAX},
    pipeline::{
        cfa::CfaColor,
        dng::{DngExportOptions, export_dng_with_options},
        negative::{decode_raw_image, normalized_mosaic},
    },
};

/// Multipliers of a typical daylight frame (`1 / AsShotNeutral`; rawloader leaves the fourth
/// entry `NaN`).
const DAYLIGHT_COEFFS: [f32; CFA_CHANNELS] = [2.0, 1.0, 1.5, f32::NAN];
/// Gains derived from [`DAYLIGHT_COEFFS`]: normalized by the minimum, emerald reuses green.
const DAYLIGHT_GAINS: [f32; CFA_CHANNELS] = [2.0, 1.0, 1.5, 1.0];
/// Coefficients whose red multiplier exceeds [`WB_GAIN_MAX`].
const EXTREME_COEFFS: [f32; CFA_CHANNELS] = [10.0, 1.0, 1.0, f32::NAN];
/// Uniform multipliers below `1.0`, neutral once normalized.
const UNIFORM_HALF_COEFFS: [f32; CFA_CHANNELS] = [0.5, 0.5, 0.5, 0.5];
/// Multipliers with a zero channel (unusable).
const ZERO_RED_COEFFS: [f32; CFA_CHANNELS] = [0.0, 1.0, 1.0, 1.0];
/// Multipliers with a negative channel (unusable).
const NEGATIVE_RED_COEFFS: [f32; CFA_CHANNELS] = [-1.0, 1.0, 1.0, 1.0];
/// Fewer than three multipliers (unusable).
const SHORT_COEFFS: [f32; 2] = [2.0, 1.0];
/// Tolerance of float gain comparisons after a Q16.16 round trip.
const GAIN_TOLERANCE: f32 = 1e-4;
/// Width of the 2×2 RGGB tile.
const TILE_WIDTH: usize = 2;
/// Height of the 2×2 RGGB tile.
const TILE_HEIGHT: usize = 2;
/// Red sample of the tile.
const RED_SAMPLE: u16 = 20_000;
/// Green samples of the tile.
const GREEN_SAMPLE: u16 = 30_000;
/// Blue sample of the tile; `1.5×` overflows 16 bits and must saturate.
const BLUE_SAMPLE: u16 = 50_000;
/// Black level of the calibrated chart.
const BLACK_LEVEL: u16 = 100;
/// White level of the calibrated chart.
const WHITE_LEVEL: u16 = 4_000;
/// Sample step so neighbouring chart samples differ.
const SAMPLE_STEP: u16 = 997;
/// Even chart size used by the mosaic comparisons.
const CHART: PixelSize = PixelSize {
    width: 8,
    height: 6,
};

fn rggb() -> dng_io::RawCfa {
    dng_io::RawCfa::new("RGGB")
}

fn chart_samples(limit: u16) -> Vec<u16> {
    (0u16..)
        .take(usize::try_from(CHART.pixel_count()).expect("fits"))
        .map(|index| index.wrapping_mul(SAMPLE_STEP) % limit)
        .collect()
}

fn chart_width() -> usize {
    usize::try_from(CHART.width).expect("fits")
}

fn chart_height() -> usize {
    usize::try_from(CHART.height).expect("fits")
}

fn rggb_channel(index: usize) -> usize {
    let row = u32::try_from(index / chart_width()).expect("fits");
    let col = u32::try_from(index % chart_width()).expect("fits");
    match BayerCfa::Rggb.color_at(row, col) {
        CfaColor::Red => 0,
        CfaColor::Green => 1,
        CfaColor::Blue => 2,
    }
}

/// Floor of `sample × gain` saturated at `u16::MAX`, matching the Q16.16 multiply.
fn expected_balanced(sample: u16, gain: f32) -> u16 {
    let scaled = (f64::from(sample) * f64::from(gain)).floor();
    let saturated = scaled.min(f64::from(u16::MAX));
    // SAFETY-OF-CAST: saturated is a non-negative integer-valued f64 at most u16::MAX.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "saturated is an integer-valued f64 within [0, u16::MAX]"
    )]
    let value = saturated as u16;
    value
}

fn assert_gains(wb: &RawWhiteBalance, expected: [f32; CFA_CHANNELS]) {
    for (channel, want) in expected.iter().enumerate() {
        let got = wb.gain(channel);
        assert!(
            (got - want).abs() <= GAIN_TOLERANCE,
            "channel {channel}: got {got}, want {want}"
        );
    }
}

#[test]
fn coefficients_normalize_to_their_minimum_and_emerald_reuses_green() {
    let wb = RawWhiteBalance::from_rawloader_coeffs(&DAYLIGHT_COEFFS);
    assert!(!wb.is_identity());
    assert_gains(&wb, DAYLIGHT_GAINS);
    assert!(
        (wb.gain(CFA_CHANNELS) - WB_GAIN_IDENTITY).abs() <= GAIN_TOLERANCE,
        "out-of-range channels are left untouched"
    );
}

#[test]
fn missing_or_neutral_coefficients_are_identity() {
    let cases: [&[f32]; 7] = [
        &[f32::NAN; CFA_CHANNELS],
        &[WB_GAIN_IDENTITY; CFA_CHANNELS],
        &UNIFORM_HALF_COEFFS,
        &ZERO_RED_COEFFS,
        &NEGATIVE_RED_COEFFS,
        &SHORT_COEFFS,
        &[],
    ];
    for coeffs in cases {
        let wb = RawWhiteBalance::from_rawloader_coeffs(coeffs);
        assert!(wb.is_identity(), "{coeffs:?}");
        assert_eq!(wb, RawWhiteBalance::IDENTITY, "{coeffs:?}");
        assert_gains(&wb, [WB_GAIN_IDENTITY; CFA_CHANNELS]);
    }
}

#[test]
fn gains_are_capped_at_the_maximum() {
    let wb = RawWhiteBalance::from_rawloader_coeffs(&EXTREME_COEFFS);
    assert!(!wb.is_identity());
    assert_gains(
        &wb,
        [
            WB_GAIN_MAX,
            WB_GAIN_IDENTITY,
            WB_GAIN_IDENTITY,
            WB_GAIN_IDENTITY,
        ],
    );
}

#[test]
fn normalization_scales_red_and_blue_sites_and_saturates() {
    let cfa = rggb();
    let blacklevels = [0; CFA_CHANNELS];
    let whitelevels = [u16::MAX; CFA_CHANNELS];
    let calibration = RawCalibration {
        cfa: &cfa,
        blacklevels: &blacklevels,
        whitelevels: &whitelevels,
        white_balance: RawWhiteBalance::from_rawloader_coeffs(&DAYLIGHT_COEFFS),
    };
    let mut data = [RED_SAMPLE, GREEN_SAMPLE, GREEN_SAMPLE, BLUE_SAMPLE];
    normalize_raw_mosaic(TILE_WIDTH, TILE_HEIGHT, &calibration, &mut data);
    assert_eq!(
        data,
        [
            expected_balanced(RED_SAMPLE, DAYLIGHT_GAINS[0]),
            GREEN_SAMPLE,
            GREEN_SAMPLE,
            u16::MAX
        ]
    );
}

#[test]
fn identity_wrapper_matches_identity_calibration_and_balanced_sites_are_scaled() {
    let cfa = rggb();
    let blacklevels = [BLACK_LEVEL; CFA_CHANNELS];
    let whitelevels = [WHITE_LEVEL; CFA_CHANNELS];
    let source = chart_samples(WHITE_LEVEL);

    let mut legacy = source.clone();
    normalize_raw_image(
        chart_width(),
        chart_height(),
        &cfa,
        &blacklevels,
        &whitelevels,
        &mut legacy,
    );

    let mut identity = source.clone();
    let calibration = RawCalibration {
        cfa: &cfa,
        blacklevels: &blacklevels,
        whitelevels: &whitelevels,
        white_balance: RawWhiteBalance::IDENTITY,
    };
    normalize_raw_mosaic(chart_width(), chart_height(), &calibration, &mut identity);
    assert_eq!(legacy, identity, "identity white balance is bit-identical");

    let mut balanced = source;
    let calibration = RawCalibration {
        white_balance: RawWhiteBalance::from_rawloader_coeffs(&DAYLIGHT_COEFFS),
        ..calibration
    };
    normalize_raw_mosaic(chart_width(), chart_height(), &calibration, &mut balanced);
    for (index, (&neutral, &scaled)) in identity.iter().zip(&balanced).enumerate() {
        let gain = DAYLIGHT_GAINS[rggb_channel(index)];
        assert_eq!(scaled, expected_balanced(neutral, gain), "sample {index}");
    }
}

#[test]
fn decoded_negative_applies_the_as_shot_white_balance() {
    let data = chart_samples(u16::MAX / 2);
    let le: Vec<u8> = data.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut cursor = Cursor::new(Vec::new());
    export_dng_with_options(&mut cursor, &le, CHART, &DngExportOptions::default())
        .expect("export DNG");
    let mut image = decode_raw_image(&cursor.into_inner()).expect("decode");
    assert!(
        RawCalibration::of_image(&image).white_balance.is_identity(),
        "Filmic DNGs carry no AsShotNeutral, so they decode without white balance"
    );

    image.wb_coeffs = DAYLIGHT_COEFFS;
    assert_eq!(
        RawCalibration::of_image(&image).white_balance,
        RawWhiteBalance::from_rawloader_coeffs(&DAYLIGHT_COEFFS)
    );
    let negative = normalized_mosaic(image).expect("normalize");
    assert_eq!(negative.cfa, BayerCfa::Rggb);
    // Black level 0 and white level 65535 make the level scaling the identity, so only the
    // white balance changes the samples.
    for (index, (&source, &developed)) in data.iter().zip(&negative.samples).enumerate() {
        let gain = DAYLIGHT_GAINS[rggb_channel(index)];
        assert_eq!(developed, expected_balanced(source, gain), "sample {index}");
    }
}
