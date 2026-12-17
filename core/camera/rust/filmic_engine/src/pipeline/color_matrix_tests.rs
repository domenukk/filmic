//! GPU parity of the film colour-matrix orientation.
//!
//! [`FilmRecipe::color_matrix`] is row-major (`out.r = m[0]*r + m[1]*g + m[2]*b + m[3]`), which is
//! what `cpu_grade_rgb_reference` evaluates and what the preset matrices were authored for (every
//! row sums to one so neutrals stay neutral). The shader uploads the same 16 floats into a
//! column-major `mat4x4`, so it must apply the row-vector product; applying `matrix * vector`
//! silently evaluates the transpose and tints every grey with the column sums.

use crate::{
    constants::{BYTES_PER_U16, RGB_CHANNELS},
    pipeline::grading::get_or_init_compute_pipeline,
    presets::{FilmStockId, preset_for_stock},
    recipe::{COLOR_MATRIX_LEN, FilmRecipe},
};

/// Side of the flat square probe mosaic (even for the RGGB cell, wide enough that no spatial
/// kernel reaches the centre pixel from an edge).
const PROBE_SIDE: usize = 32;
/// Scene-linear level of the neutral probe (one stop above mid-grey).
const PROBE_GREY_LINEAR: f32 = 0.36;
/// Scene-linear green level of the chromatic probe.
const PROBE_GREEN_LINEAR: f32 = 0.36;
/// Largest 8-bit spread tolerated between the channels of a graded neutral patch.
const MAX_NEUTRAL_SPREAD: u8 = 3;
/// Largest 8-bit difference tolerated between the identity-matrix grade and a row-stochastic
/// preset-matrix grade of the same neutral patch.
const MAX_IDENTITY_DIFF: u8 = 3;
/// Share of the green channel that the chromatic probe matrix routes into red.
const GREEN_INTO_RED: f32 = 0.5;
/// Lowest 8-bit red accepted once half of the green energy has been mixed into red.
const MIXED_RED_MIN: u8 = 64;
/// Row-major matrix whose red row is `[0, 0.5, 0]`: red receives half of green and keeps none
/// of its own input. Its transpose leaves a pure green input untouched, so the probe tells the
/// two orientations apart.
const GREEN_INTO_RED_MATRIX: [f32; COLOR_MATRIX_LEN] = [
    0.0,
    GREEN_INTO_RED,
    0.0,
    0.0, //
    0.0,
    1.0,
    0.0,
    0.0, //
    0.0,
    0.0,
    1.0,
    0.0, //
    0.0,
    0.0,
    0.0,
    1.0, //
];

/// Flat RGGB mosaic of one scene-linear colour as 16-bit little-endian samples.
fn flat_mosaic_le(linear_rgb: [f32; RGB_CHANNELS]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(PROBE_SIDE * PROBE_SIDE * BYTES_PER_U16);
    for y in 0..PROBE_SIDE {
        for x in 0..PROBE_SIDE {
            let linear = match (y % 2, x % 2) {
                (0, 0) => linear_rgb[0],
                (1, 1) => linear_rgb[2],
                _ => linear_rgb[1],
            };
            // SAFETY-OF-CAST: linear is in [0, 1], so the rounded product is in [0, 65535].
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "linear is in [0, 1] so the rounded sample fits in u16"
            )]
            let sample = (linear * f32::from(u16::MAX)).round() as u16;
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
    }
    bytes
}

/// Centre pixel of a graded RGB8 probe.
fn centre_pixel(rgb: &[u8]) -> [u8; RGB_CHANNELS] {
    let index = (PROBE_SIDE / 2 * PROBE_SIDE + PROBE_SIDE / 2) * RGB_CHANNELS;
    [rgb[index], rgb[index + 1], rgb[index + 2]]
}

/// Neutral RAW recipe (no tone or colour styling) carrying only `color_matrix`.
fn matrix_only_recipe(color_matrix: &[f32]) -> FilmRecipe {
    FilmRecipe {
        color_matrix: color_matrix.to_vec(),
        ..FilmRecipe::default()
    }
    .for_raw_input()
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn gpu_applies_every_preset_matrix_row_major_so_neutrals_stay_neutral() {
    let Ok((pipeline, backend)) = get_or_init_compute_pipeline() else {
        return;
    };
    let side = u32::try_from(PROBE_SIDE).expect("fits");
    let mosaic = flat_mosaic_le([PROBE_GREY_LINEAR; RGB_CHANNELS]);
    let identity = centre_pixel(
        &pipeline
            .process(
                &mosaic,
                side,
                side,
                &matrix_only_recipe(&FilmRecipe::default().color_matrix),
                None,
            )
            .expect("identity-matrix development must succeed"),
    );
    for &stock in FilmStockId::all() {
        let recipe = matrix_only_recipe(&preset_for_stock(stock).recipe.color_matrix);
        let pixel = centre_pixel(
            &pipeline
                .process(&mosaic, side, side, &recipe, None)
                .expect("preset-matrix development must succeed"),
        );
        let spread = pixel.iter().max().expect("rgb") - pixel.iter().min().expect("rgb");
        assert!(
            spread <= MAX_NEUTRAL_SPREAD,
            "{backend} {stock:?}: row-stochastic matrix tinted grey to {pixel:?} (identity {identity:?})"
        );
        for (channel, (&value, &reference)) in pixel.iter().zip(identity.iter()).enumerate() {
            assert!(
                value.abs_diff(reference) <= MAX_IDENTITY_DIFF,
                "{backend} {stock:?}: channel {channel} moved from {reference} to {value}"
            );
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn gpu_matrix_rows_map_input_channels_to_output_channels() {
    let Ok((pipeline, backend)) = get_or_init_compute_pipeline() else {
        return;
    };
    let side = u32::try_from(PROBE_SIDE).expect("fits");
    let mosaic = flat_mosaic_le([0.0, PROBE_GREEN_LINEAR, 0.0]);
    let pixel = centre_pixel(
        &pipeline
            .process(
                &mosaic,
                side,
                side,
                &matrix_only_recipe(&GREEN_INTO_RED_MATRIX),
                None,
            )
            .expect("chromatic development must succeed"),
    );
    assert!(
        pixel[0] >= MIXED_RED_MIN,
        "{backend}: red row [0, {GREEN_INTO_RED}, 0] must pull green into red, got {pixel:?}"
    );
    assert!(
        pixel[1] > pixel[0],
        "{backend}: green keeps its full row weight, got {pixel:?}"
    );
}
