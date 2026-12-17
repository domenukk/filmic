use std::{collections::BTreeSet, fs, path::Path};

use super::*;
use crate::{
    capture::{
        photo_frame::{PhotoFrameSpec, PhotoFrameStyle, compose_photo_frame_rgb16},
        transform::PixelSize,
    },
    cli::args::{BatchOutputFormatArg, EmulsionOverrideArgs, OutputBitDepthArg},
    color_science::OutputColorSpace,
    pipeline::dng::{SensorDngMetadata, Srational, Urational, write_mosaic_dng},
};

const TEST_DNG_W: u32 = 512;
const TEST_DNG_H: u32 = 8;
const TEST_QUALITY: u8 = 95;
const WIDEN_MULTIPLIER_U16: u16 = 257;
const MIN_UNIQUE_CHANNEL_VALUES: usize = 257;
const MIN_NON_WIDENED_SAMPLES: usize = 512;
const HDR_SPECULAR_INPUT_LINEAR: f32 = 6.0;
const HDR_TEST_HEADROOM_EV: f32 = 1.5;

fn build_synthetic_gradient_dng() -> Vec<u8> {
    let mut raw_bytes = Vec::with_capacity((TEST_DNG_W * TEST_DNG_H * 2) as usize);
    for _y in 0..TEST_DNG_H {
        for x in 0..TEST_DNG_W {
            let sample = u16::try_from(2_048 + (x * 58_000) / (TEST_DNG_W - 1)).unwrap_or(u16::MAX);
            raw_bytes.extend_from_slice(&sample.to_le_bytes());
        }
    }
    let identity_cm = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].map(Srational::from_f32);
    let meta = SensorDngMetadata {
        color_matrix_1: Some(identity_cm),
        as_shot_neutral: Some([Urational::from_f32(1.0); RGB_CHANNELS]),
        ..SensorDngMetadata::default()
    };
    let mut dng_bytes = Vec::new();
    write_mosaic_dng(
        &mut dng_bytes,
        &raw_bytes,
        PixelSize {
            width: TEST_DNG_W,
            height: TEST_DNG_H,
        },
        &meta,
    )
    .expect("write synthetic Bayer gradient DNG");
    dng_bytes
}

fn assert_genuine_16bit_encoded_file(path: &Path) {
    let encoded = fs::read(path).expect("read encoded 16-bit output");
    let decoded = image::load_from_memory(&encoded)
        .expect("decode 16-bit image")
        .to_rgb16();
    assert_eq!(decoded.width(), TEST_DNG_W);
    assert_eq!(decoded.height(), TEST_DNG_H);
    let samples = decoded.into_raw();
    let unique_greens: BTreeSet<u16> = samples
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .map(|px| px[1])
        .collect();
    let non_widened = samples
        .iter()
        .filter(|&&s| s % WIDEN_MULTIPLIER_U16 != 0)
        .count();
    assert!(
        unique_greens.len() >= MIN_UNIQUE_CHANNEL_VALUES,
        "{}: expected >= {MIN_UNIQUE_CHANNEL_VALUES} unique 16-bit green values, got {}",
        path.display(),
        unique_greens.len()
    );
    assert!(
        non_widened >= MIN_NON_WIDENED_SAMPLES,
        "{}: expected >= {MIN_NON_WIDENED_SAMPLES} non-u8*257 samples, got {non_widened}",
        path.display()
    );
}

#[test]
fn cli_develop_16bit_png_tiff_and_8bit_png_embed_exif_icc_xmp() {
    let temp_dir =
        std::env::temp_dir().join(format!("filmic_cli_16bit_test_{}", std::process::id()));
    fs::create_dir_all(&temp_dir).expect("create temp test dir");
    let dng_path = temp_dir.join("gradient.dng");
    let png16_path = temp_dir.join("out16.png");
    let tif16_path = temp_dir.join("out16.tif");
    let png8_path = temp_dir.join("out8.png");
    fs::write(&dng_path, build_synthetic_gradient_dng()).expect("write synthetic DNG");

    let args16 = EmulsionOverrideArgs {
        bit_depth: Some(OutputBitDepthArg::Bits16),
        grain: Some(0.0),
        ..EmulsionOverrideArgs::default()
    };
    let args8 = EmulsionOverrideArgs {
        grain: Some(0.0),
        ..EmulsionOverrideArgs::default()
    };

    for (out, args) in [
        (&png16_path, &args16),
        (&tif16_path, &args16),
        (&png8_path, &args8),
    ] {
        execute_develop_with_options(&SingleDevelopRequest {
            input_path: &dng_path,
            output_path: out,
            preset_opt: None,
            recipe_path_opt: None,
            lut_path_opt: None,
            emulsion_args: args,
            quality: TEST_QUALITY,
            as_json: false,
        })
        .expect("develop succeeds");
    }

    assert_genuine_16bit_encoded_file(&png16_path);
    assert_genuine_16bit_encoded_file(&tif16_path);

    // Verify 16-bit TIFF embeds EXIF metadata readable by img_meta::inspect_exif.
    let tif16_bytes = fs::read(&tif16_path).expect("read 16-bit TIFF");
    let tif_exif = img_meta::inspect_exif(&tif16_bytes);
    assert!(tif_exif.make.is_some() || tif_exif.iso.is_some());

    // Verify 8-bit CLI PNG embeds iCCP + eXIf + iTXt XMP.
    let png8_bytes = fs::read(&png8_path).expect("read 8-bit PNG");
    assert!(img_codecs::extract_png_icc_profile(&png8_bytes).is_some());
    let png_exif = img_meta::inspect_exif(&png8_bytes);
    assert!(png_exif.make.is_some() || png_exif.iso.is_some());
    assert!(
        png8_bytes.windows(4).any(|w| w == b"iTXt"),
        "8-bit PNG must embed iTXt XMP packet"
    );

    if let Err(err) = fs::remove_dir_all(&temp_dir) {
        log::debug!("temp test dir cleanup warning: {err}");
    }
}

#[test]
fn hdr_float_export_preserves_specular_headroom_above_one_and_auto_tone_runs_on_raw() {
    let w = 16_u32;
    let h = 16_u32;
    let mut scene = vec![[0.18_f32, 0.18, 0.18]; (w * h) as usize];
    for px in scene.iter_mut().take(32) {
        *px = [
            HDR_SPECULAR_INPUT_LINEAR,
            HDR_SPECULAR_INPUT_LINEAR,
            HDR_SPECULAR_INPUT_LINEAR,
        ];
    }
    let mut recipe = FilmRecipe {
        hdr_headroom: HDR_TEST_HEADROOM_EV,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    recipe.color_balance_three_way.midtone_luma = 0.02;

    let (exr_bytes, _bits, ew, eh) = crate::cli::hdr_io::render_hdr_float_bytes(
        InputImage::SceneLinearRec2020 {
            linear_rec2020: scene.clone(),
            width: w,
            height: h,
        },
        &[],
        &recipe,
        CliRawDevelopOverrides::default(),
        BatchOutputFormatArg::ExrF32,
        TEST_QUALITY,
        false,
    )
    .expect("EXR float render succeeds");
    assert_eq!((ew, eh), (w, h));
    let decoded = img_codecs::decode_exr_to_linear_rgb(&exr_bytes).expect("decode EXR");
    let peak = decoded
        .pixels_linear_rgb
        .iter()
        .flat_map(|p| p.iter().copied())
        .fold(0.0_f32, f32::max);
    let max_allowed = HDR_TEST_HEADROOM_EV.exp2() + 0.05;
    assert!(
        peak > 1.25 && peak <= max_allowed,
        "EXR HDR headroom must exceed 1.0 up to 2^1.5 (~2.83), got peak={peak}"
    );

    // Verify 16-bit framed composition preserves unwidened 16-bit pixels inside the photo window.
    let mut inner_samples = Vec::with_capacity((w * h) as usize * RGB_CHANNELS);
    for idx in 0..(w * h) {
        let v = u16::try_from(1000 + idx * 200).unwrap_or(u16::MAX);
        inner_samples.extend_from_slice(&[v, v.saturating_add(37), v.saturating_add(91)]);
    }
    let inner = Rgb16Buffer {
        width: w,
        height: h,
        samples: inner_samples.clone(),
    };
    let spec = PhotoFrameSpec {
        style: PhotoFrameStyle::GalleryWhite,
        film_simulation: "CHROME 64".to_string(),
        ..PhotoFrameSpec::default()
    };
    let (framed, rect) = compose_photo_frame_rgb16(&inner, &spec, OutputColorSpace::Srgb)
        .expect("compose 16-bit frame");
    assert!(framed.width > w && framed.height > h);
    let first_inner_off =
        ((rect.y as usize) * (framed.width as usize) + (rect.x as usize)) * RGB_CHANNELS;
    assert_eq!(
        &framed.samples[first_inner_off..first_inner_off + RGB_CHANNELS],
        &inner_samples[0..RGB_CHANNELS]
    );

    // Verify CLI --auto-tone executes on SceneLinearRec2020 (not silently skipped).
    let dark_scene = vec![[0.02_f32, 0.02, 0.02]; (w * h) as usize];
    let mut auto_recipe = FilmRecipe::default();
    let auto_args = EmulsionOverrideArgs {
        auto_tone_sensor: crate::cli::filter_stack_ops::AutoDevelopToneCliArgs {
            auto_tone: true,
            ..crate::cli::filter_stack_ops::AutoDevelopToneCliArgs::default()
        },
        ..EmulsionOverrideArgs::default()
    };
    auto_solvers::apply_cli_auto_solvers(
        &InputImage::SceneLinearRec2020 {
            linear_rec2020: dark_scene,
            width: w,
            height: h,
        },
        &auto_args,
        &mut auto_recipe,
    )
    .expect("auto-tone on SceneLinearRec2020 succeeds");
    assert!(
        auto_recipe.exposure_compensation.abs() > 1.0e-3 || auto_recipe.shadow_lift.abs() > 1.0e-3,
        "auto-tone must adjust dark HDR scene instead of silently skipping non-RGB input"
    );
}
