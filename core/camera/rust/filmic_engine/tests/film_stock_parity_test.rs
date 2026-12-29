//! Integration tests for 10-stock preview vs rendered parity, grain scaling, and framing.

use filmic_engine::{
    api::{
        LiveViewfinderFrameRequest, develop_bayer_raw_bytes, develop_dng_bytes, develop_rgb_image,
        export_synthetic_raw_dng, get_default_recipe, get_preset_by_id,
        render_live_viewfinder_frame,
    },
    constants::{
        BYTE_TO_U16_SCALE, GRAIN_REFERENCE_LONG_EDGE, LIVE_PREVIEW_NO_JPEG_QUALITY, RGB_CHANNELS,
    },
    cpu_reference::cpu_grade_rgb_reference,
    optics::{FramingAspectRatio, FramingMaskOpacity},
    pipeline::export_dng,
    presets::{FilmStockId, preset_for_stock},
    recipe::FilmRecipe,
    scopes::{
        SyntheticScenePreset, generate_synthetic_bayer_16bit_le, generate_synthetic_rgb_frame,
    },
};

const STOCK_PARITY_W: u32 = 32;
const STOCK_PARITY_H: u32 = 24;
const PARITY_W: u32 = 96;
const PARITY_H: u32 = 72;
const MAX_PACKED_CHANNEL_MEAN_DIFF_LSB: u64 = 8;
const DETERMINISTIC_SEED: f32 = 0.375;
const HI_RES_LONG_EDGE_W: u32 = 1440;
const HI_RES_STRIP_H: u32 = 8;
const EXPECTED_FRAMING_VARIANTS: usize = 13;
const BRIGHT_TEST_BYTE: u8 = 220;
const MID_U8: u8 = 128;
const GRAIN_TEST_AMOUNT: f32 = 0.45;
const GRAIN_TEST_ROUGHNESS: f32 = 0.55;
const TEST_QUALITY: u8 = 90;
const TEST_ISO: u32 = 400;
const TEST_SHUTTER_S: f32 = 0.008;
const TEST_FOCUS_M: f32 = 1.2;
const BMP_MAGIC: [u8; 2] = *b"BM";

/// Serializes parity tests within this binary so `PhotoDevelopmentGuard` held by one test
/// never triggers the busy-GPU `17³` live-preview LUT fallback in the other test.
static PARITY_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Asserts that the JPEG preview `thumbnail` is exactly the compact thumbnail encoding of the
/// lossless live-viewfinder `render` (bit-identical pixels in, deterministic encoder out).
fn assert_thumbnail_matches_render(render: &[u8], thumbnail: &[u8], context: &str) {
    let reference = image::load_from_memory(render)
        .expect("decode viewfinder render")
        .to_rgb8();
    let expected = filmic_engine::color_science::encode_preview_thumbnail_jpeg(
        filmic_engine::color_science::Rgb8Image {
            pixels: reference.as_raw(),
            width: reference.width(),
            height: reference.height(),
        },
    )
    .expect("encode reference thumbnail");
    assert!(
        expected == thumbnail,
        "{context}: preview thumbnail differs from the render"
    );
}

fn bmp_channel_means(bmp: &[u8]) -> [u64; RGB_CHANNELS] {
    let raw = image::load_from_memory(bmp)
        .expect("decode BMP")
        .to_rgb8()
        .into_raw();
    let count = (raw.len() / RGB_CHANNELS) as u64;
    let mut sums = [0_u64; RGB_CHANNELS];
    for px in raw.as_chunks::<RGB_CHANNELS>().0 {
        sums[0] += u64::from(px[0]);
        sums[1] += u64::from(px[1]);
        sums[2] += u64::from(px[2]);
    }
    [sums[0] / count, sums[1] / count, sums[2] / count]
}

#[test]
fn test_preview_vs_rendered_parity_across_rgb_jpeg_bayer_and_dng_raw() {
    let _parity_guard = PARITY_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut recipe = get_preset_by_id(FilmStockId::Golden200).recipe;
    recipe.grain_amount = 0.0;
    recipe.halation_amount = 0.0;
    recipe.vignette_amount = 0.0;
    let stock = Some(FilmStockId::Golden200);
    let scene = SyntheticScenePreset::ColorCheckerStudio;

    let render_vf = |use_bayer_raw_pipeline: bool| {
        render_live_viewfinder_frame(LiveViewfinderFrameRequest {
            scene,
            width: PARITY_W,
            height: PARITY_H,
            recipe: recipe.clone(),
            stock_id: stock,
            iso: TEST_ISO,
            shutter_speed_s: TEST_SHUTTER_S,
            focus_distance_m: TEST_FOCUS_M,
            time_sec: 0.0,
            use_bayer_raw_pipeline,
        })
        .expect("render_live_viewfinder_frame")
    };
    let vf_rgb = render_vf(false);
    let vf_raw = render_vf(true);

    let ungraded_rgb = generate_synthetic_rgb_frame(
        scene,
        PARITY_W,
        PARITY_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        0.0,
    );
    let dev_rgb = develop_rgb_image(
        ungraded_rgb.clone(),
        PARITY_W,
        PARITY_H,
        recipe.clone(),
        stock,
        TEST_QUALITY,
    )
    .expect("develop_rgb_image");
    assert_thumbnail_matches_render(&vf_rgb.graded_bmp_bytes, &dev_rgb.preview_bmp_bytes, "RGB");

    let synth_dng = export_synthetic_raw_dng(
        scene,
        PARITY_W,
        PARITY_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
    )
    .expect("export_synthetic_raw_dng");
    let dev_dng = develop_dng_bytes(synth_dng.clone(), recipe.clone(), stock, TEST_QUALITY)
        .expect("develop_dng_bytes");
    let dev_dng_via_bayer = develop_bayer_raw_bytes(
        synth_dng,
        PARITY_W,
        PARITY_H,
        recipe.clone(),
        stock,
        TEST_QUALITY,
        false,
    )
    .expect("develop_bayer_raw_bytes on DNG");
    let synth_bayer16 = generate_synthetic_bayer_16bit_le(
        scene,
        PARITY_W,
        PARITY_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        0.0,
    );
    let dev_bayer16 = develop_bayer_raw_bytes(
        synth_bayer16,
        PARITY_W,
        PARITY_H,
        recipe.clone(),
        stock,
        TEST_QUALITY,
        false,
    )
    .expect("develop_bayer_raw_bytes on 16-bit LE Bayer");
    assert_thumbnail_matches_render(&vf_raw.graded_bmp_bytes, &dev_dng.preview_bmp_bytes, "DNG");
    assert_eq!(
        dev_dng.preview_bmp_bytes,
        dev_dng_via_bayer.preview_bmp_bytes
    );
    let dng_means = bmp_channel_means(&dev_dng.preview_bmp_bytes);
    let bayer_means = bmp_channel_means(&dev_bayer16.preview_bmp_bytes);
    assert!((0..RGB_CHANNELS).all(|c| dng_means[c].abs_diff(bayer_means[c]) <= 1));
    assert_packed_rgba8_dng_matches_raw_means(
        &ungraded_rgb,
        &dev_dng.preview_bmp_bytes,
        recipe,
        stock,
    );
}

#[cfg(test)]
fn assert_packed_rgba8_dng_matches_raw_means(
    ungraded_rgb: &[u8],
    raw_preview_bmp_bytes: &[u8],
    recipe: FilmRecipe,
    stock: Option<FilmStockId>,
) {
    let mut packed_rggb16 = Vec::with_capacity((PARITY_W * PARITY_H) as usize * 2);
    for y in 0..(PARITY_H as usize) {
        let even_row = (y & 1) == 0;
        for x in 0..(PARITY_W as usize) {
            let px = (y * PARITY_W as usize + x) * RGB_CHANNELS;
            let even_col = (x & 1) == 0;
            let ch = match (even_row, even_col) {
                (true, true) => ungraded_rgb[px],
                (true, false) | (false, true) => ungraded_rgb[px + 1],
                (false, false) => ungraded_rgb[px + 2],
            };
            let sample = u16::from(ch) * BYTE_TO_U16_SCALE;
            packed_rggb16.extend_from_slice(&sample.to_le_bytes());
        }
    }
    let packed_dng = export_dng(packed_rggb16, PARITY_W, PARITY_H).expect("export_dng");
    let dev_packed_dng = develop_dng_bytes(packed_dng, recipe, stock, TEST_QUALITY)
        .expect("develop_dng_bytes on packed DNG");

    let raw_means = bmp_channel_means(raw_preview_bmp_bytes);
    let packed_means = bmp_channel_means(&dev_packed_dng.preview_bmp_bytes);
    for ch in 0..RGB_CHANNELS {
        assert!(
            raw_means[ch].abs_diff(packed_means[ch]) <= MAX_PACKED_CHANNEL_MEAN_DIFF_LSB,
            "ch={ch} raw={} packed={}",
            raw_means[ch],
            packed_means[ch]
        );
    }
}

fn verify_film_stock_rgb_and_dng_parity(
    render_vf: &dyn Fn(
        FilmRecipe,
        Option<FilmStockId>,
        f32,
        bool,
    ) -> filmic_engine::api::LiveViewfinderFrame,
    ungraded_rgb: &[u8],
    synth_dng: &[u8],
) {
    for &stock_id in FilmStockId::all() {
        let mut recipe = preset_for_stock(stock_id).recipe;
        recipe.time = DETERMINISTIC_SEED;

        let vf_rgb = render_vf(recipe.clone(), Some(stock_id), DETERMINISTIC_SEED, false);
        let dev_rgb = develop_rgb_image(
            ungraded_rgb.to_vec(),
            STOCK_PARITY_W,
            STOCK_PARITY_H,
            recipe.clone(),
            Some(stock_id),
            TEST_QUALITY,
        )
        .expect("develop_rgb_image for stock");
        assert_thumbnail_matches_render(
            &vf_rgb.graded_bmp_bytes,
            &dev_rgb.preview_bmp_bytes,
            &format!("RGB mismatch for {stock_id:?}"),
        );

        recipe.time = 0.0;
        let vf_raw = render_vf(recipe.clone(), Some(stock_id), 0.0, true);
        let dev_dng = develop_dng_bytes(synth_dng.to_vec(), recipe, Some(stock_id), TEST_QUALITY)
            .expect("develop_dng_bytes for stock");
        assert_thumbnail_matches_render(
            &vf_raw.graded_bmp_bytes,
            &dev_dng.preview_bmp_bytes,
            &format!("DNG mismatch for {stock_id:?}"),
        );
    }
}

fn verify_aces_and_reinhard_tonemapping() {
    let bright_rgb =
        vec![BRIGHT_TEST_BYTE; (STOCK_PARITY_W * STOCK_PARITY_H) as usize * RGB_CHANNELS];
    let agx_recipe = get_default_recipe();
    let aces_recipe = FilmRecipe {
        tonemap_mode: filmic_engine::recipe::TonemapMode::Aces,
        ..agx_recipe.clone()
    };
    let reinhard_recipe = FilmRecipe {
        tonemap_mode: filmic_engine::recipe::TonemapMode::Reinhard,
        ..agx_recipe.clone()
    };
    let agx_out = cpu_grade_rgb_reference(
        &bright_rgb,
        STOCK_PARITY_W,
        STOCK_PARITY_H,
        &agx_recipe,
        None,
    );
    let aces_out = cpu_grade_rgb_reference(
        &bright_rgb,
        STOCK_PARITY_W,
        STOCK_PARITY_H,
        &aces_recipe,
        None,
    );
    let reinhard_out = cpu_grade_rgb_reference(
        &bright_rgb,
        STOCK_PARITY_W,
        STOCK_PARITY_H,
        &reinhard_recipe,
        None,
    );
    assert_ne!(aces_out, agx_out);
    assert_ne!(reinhard_out, agx_out);
    assert_ne!(aces_out, reinhard_out);
}

fn verify_grain_coordinate_normalization() {
    let hi_res_input = vec![MID_U8; (HI_RES_LONG_EDGE_W * HI_RES_STRIP_H) as usize * RGB_CHANNELS];
    let grain_recipe = FilmRecipe {
        grain_amount: GRAIN_TEST_AMOUNT,
        grain_roughness: GRAIN_TEST_ROUGHNESS,
        time: DETERMINISTIC_SEED,
        ..get_default_recipe()
    };
    let hi_res_graded = cpu_grade_rgb_reference(
        &hi_res_input,
        HI_RES_LONG_EDGE_W,
        HI_RES_STRIP_H,
        &grain_recipe,
        None,
    );
    assert_ne!(hi_res_graded, hi_res_input);
}

fn verify_framing_masks_and_waveform(
    render_vf: &dyn Fn(
        FilmRecipe,
        Option<FilmStockId>,
        f32,
        bool,
    ) -> filmic_engine::api::LiveViewfinderFrame,
    ungraded_rgb: Vec<u8>,
) {
    for aspect in [
        FramingAspectRatio::Ratio65x24,
        FramingAspectRatio::Ratio3x2,
        FramingAspectRatio::Ratio4x3,
    ] {
        let mask_recipe = FilmRecipe {
            framing_mask: aspect,
            framing_mask_mode: FramingMaskOpacity::Solid100,
            ..get_default_recipe()
        };
        assert!(
            render_vf(mask_recipe, None, 0.0, false)
                .graded_bmp_bytes
                .starts_with(&BMP_MAGIC)
        );
    }

    let wf_recipe = FilmRecipe {
        overlays: filmic_engine::MonitoringOverlays {
            waveform_enabled: true,
            ..filmic_engine::MonitoringOverlays::NONE
        },
        ..get_default_recipe()
    };
    let base_vf = render_vf(get_default_recipe(), None, 0.0, false);
    let wf_vf = render_vf(wf_recipe.clone(), None, 0.0, false);
    assert_eq!(
        wf_vf.graded_bmp_bytes, base_vf.graded_bmp_bytes,
        "waveform_enabled must keep viewfinder BMP free of bottom-strip pixel overlay corruption"
    );
    assert!(
        !wf_vf.scopes.waveform_columns.is_empty(),
        "ScopesHudPanel waveform_columns must be populated"
    );

    let wf_live_rgb = develop_rgb_image(
        ungraded_rgb,
        STOCK_PARITY_W,
        STOCK_PARITY_H,
        wf_recipe,
        None,
        LIVE_PREVIEW_NO_JPEG_QUALITY,
    )
    .expect("waveform-only live develop_rgb_image");
    assert_eq!(wf_vf.graded_bmp_bytes, wf_live_rgb.preview_bmp_bytes);
}

#[test]
fn test_all_10_film_stocks_preview_vs_final_render_and_grain_scale_parity() {
    let _parity_guard = PARITY_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    assert_eq!(GRAIN_REFERENCE_LONG_EDGE.to_bits(), 1080.0_f32.to_bits());
    assert_eq!(FramingAspectRatio::all().len(), EXPECTED_FRAMING_VARIANTS);

    let scene = SyntheticScenePreset::ColorCheckerStudio;
    let ungraded_rgb = generate_synthetic_rgb_frame(
        scene,
        STOCK_PARITY_W,
        STOCK_PARITY_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        DETERMINISTIC_SEED,
    );
    let synth_dng = export_synthetic_raw_dng(
        scene,
        STOCK_PARITY_W,
        STOCK_PARITY_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
    )
    .expect("export_synthetic_raw_dng for 10-stock parity");

    let render_vf =
        |recipe: FilmRecipe, stock_id: Option<FilmStockId>, time_sec: f32, is_raw: bool| {
            render_live_viewfinder_frame(LiveViewfinderFrameRequest {
                scene,
                width: STOCK_PARITY_W,
                height: STOCK_PARITY_H,
                recipe,
                stock_id,
                iso: TEST_ISO,
                shutter_speed_s: TEST_SHUTTER_S,
                focus_distance_m: TEST_FOCUS_M,
                time_sec,
                use_bayer_raw_pipeline: is_raw,
            })
            .expect("render_live_viewfinder_frame")
        };

    verify_film_stock_rgb_and_dng_parity(&render_vf, &ungraded_rgb, &synth_dng);
    verify_aces_and_reinhard_tonemapping();
    verify_grain_coordinate_normalization();
    verify_framing_masks_and_waveform(&render_vf, ungraded_rgb);
}
