//! S79.1 behavioral integration tests:
//! 1. Framed single, framed batch, and burst CLI `--strip-metadata` privacy closure across all
//!    formats (JPEG, 8/16-bit PNG, 16-bit TIFF, WebP, 8/16-bit JXL, merged DNG) with zero
//!    EXIF/GPS/XMP/JPEG COM leaks.
//! 2. Live viewfinder animated grain (`FilmSimUniforms::for_live_preview_surface` clearing bit 0
//!    even when `recipe.time > 0.0`, and `develop_rgb_image` advancing grain across frames).
//! 3. Video organic micro-texture preservation (zeroing redundant ISP denoise on SDR video,
//!    upgrading `grade_rgb_frame_with_recipe_in_place` to `VideoFast` `film_grade_image`, and
//!    GPU-vs-CPU parity on 2-octave smooth Gaussian `OP_VIDEO_GRADE_RGB`).
//! 4. Clean-room asymmetric temporal-IIR video auto-exposure (`VideoTemporalAutoExposure`) under
//!    single- and multi-threaded execution.

use std::{
    fs,
    io::Cursor,
    path::Path,
    sync::{Mutex, PoisonError},
};

use filmic_engine::{
    api::{develop_rgb_image, inspect_raw_dng_bytes},
    capture::{
        develop::encode_finished_photo,
        exif_xmp::{
            PhotoEmbedMetadata, PhotoExifMetadata, extract_recipe_from_photo_xmp,
            parse_jpeg_exif_metadata,
        },
        gps::GpsCoordinates,
        photo_frame::cli_framing::{
            FrameAspectArg, FrameCliArgs, FrameStyleArg, SharedDevelopOptions,
            execute_framed_batch_summary, run_framed_single_develop_with_outcome,
        },
        transform::{PixelSize, TiffOrientation},
    },
    cli::{EmulsionOverrideArgs, OutputBitDepthArg, execute_burst_develop},
    color_science::{photo_encoder::PhotoDeliveryFormat, working_space::srgb_u8_to_linear_lut},
    constants::{LIVE_PREVIEW_GRADED_ONLY_QUALITY, RGB_CHANNELS},
    gpu_compute_kernels::{FilmSimUniforms, FilmicComputePipeline},
    native_video_bridge::{
        DecodedFrameFormat, DecodedSampleBits, DecodedTransfer, DecodedYuvMatrix,
        NativeVideoGradeParams, RawYuvPlane, RawYuvPlanes, YuvSampleFormat,
        build_structured_test_pattern_rgb, develop_decoded_frame_into_planes,
        grade_rgb_frame_in_place, grade_rgb_frame_in_place_cpu,
        grade_rgb_frame_with_recipe_in_place, reset_native_video_recording_scratch,
        set_active_video_grade_recipe,
    },
    pipeline::{
        RgbBuffer,
        dng::{DngExportOptions, export_dng_with_options},
        grading::shared_compute_device,
    },
    presets::{FilmStockId, preset_for_stock},
    recipe::{FilmRecipe, LensCorrectionMode, RecipeInputDomain, TonemapMode},
    scopes::SyntheticScenePreset,
    synthetic_scenes::generate_synthetic_rgb_frame,
    video_pipeline::grade_video_frame_rgb,
    yuv_preview::{RgbPlaneMut, YuvPlane},
};

const PHOTO_W: u32 = 40;
const PHOTO_H: u32 = 30;
const JPEG_TEST_QUALITY: u8 = 90;
const TEST_ISO_SPEED: u16 = 400;
const TEST_EXPOSURE_NUM: u32 = 1;
const TEST_EXPOSURE_DEN: u32 = 250;
const TEST_SHUTTER_S: f32 = 1.0 / 250.0;
const TEST_FOCAL_MM: f32 = 28.0;
const TEST_FOCAL_35MM: u16 = 28;
const TEST_GPS_LAT: f64 = 47.3769;
const TEST_GPS_LON: f64 = 8.5417;
const TEST_GPS_ALT: f64 = 408.0;
const TEST_GPS_EPOCH_S: u64 = 1_760_000_000;
const SECRET_CAMERA_MAKE: &str = "PrivateTestCamMake";
const SECRET_CAMERA_MODEL: &str = "PrivateTestCamModel";
const SECRET_LENS_MODEL: &str = "PrivateLens 28mm f/1.4";
const SECRET_CAPTURE_DATE: &str = "2026:07:19 14:22:08";
const SECRET_UTC_OFFSET: &str = "+02:00";
const SECRET_CAPTION: &str = "CONFIDENTIAL-ROLL-42";
const BORDER_COM_SIGNATURE: &[u8] = b"FILMIC-BORDER:";
const EXIF_HEADER_BYTES: &[u8] = b"Exif\0\0";
const XMP_HEADER_BYTES: &[u8] = b"http://ns.adobe.com/xap/1.0/";
const BURST_W: u32 = 32;
const BURST_H: u32 = 24;
const BURST_BLACK_LEVEL: u16 = 64;
const BURST_SIGNAL_BASE: u16 = 12_000;
const BURST_SIGNAL_STEP: u16 = 19;
const BURST_SIGNAL_MOD: u16 = 18_000;
const LIVE_PREVIEW_W: u32 = 32;
const LIVE_PREVIEW_H: u32 = 24;
const LIVE_PREVIEW_MID_GRAY: u8 = 124;
const NONZERO_RECIPE_TIME_A: f32 = 1.25;
const NONZERO_RECIPE_TIME_B: f32 = 42.5;
const TEST_DEHAZE_AMOUNT: f32 = 0.42;
const VIDEO_W: u32 = 32;
const VIDEO_H: u32 = 24;
const MAX_GPU_CPU_DIFF_LSB: u8 = 1;
const FRAME_DT_30FPS: f32 = 1.0 / 30.0;
const AE_STEP_DT_S: f32 = 0.25;
const AE_DARK_SRGB: u8 = 42;
const AE_MID_SRGB: u8 = 117;
const AE_BRIGHT_SRGB: u8 = 232;

static VIDEO_BRIDGE_LOCK: Mutex<()> = Mutex::new(());

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn build_tagged_source_jpeg() -> Vec<u8> {
    let rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        PHOTO_W,
        PHOTO_H,
        u32::from(TEST_ISO_SPEED),
        TEST_SHUTTER_S,
        1.5,
        0.0,
    );
    let recipe = preset_for_stock(FilmStockId::Chrome64).recipe;
    let exif = PhotoExifMetadata {
        make: SECRET_CAMERA_MAKE.to_string(),
        model: SECRET_CAMERA_MODEL.to_string(),
        exposure_time_num: TEST_EXPOSURE_NUM,
        exposure_time_den: TEST_EXPOSURE_DEN,
        iso_speed: TEST_ISO_SPEED,
        focal_length_mm: TEST_FOCAL_MM,
        focal_length_35mm_equiv: TEST_FOCAL_35MM,
        lens_model: SECRET_LENS_MODEL.to_string(),
        orientation: 1,
        gps: Some(GpsCoordinates {
            latitude_deg: TEST_GPS_LAT,
            longitude_deg: TEST_GPS_LON,
            altitude_m: Some(TEST_GPS_ALT),
            timestamp_utc_unix_s: Some(TEST_GPS_EPOCH_S),
        }),
        f_number: Some((140, 100)),
        max_aperture_f_number: Some((140, 100)),
        date_time_original: Some(SECRET_CAPTURE_DATE.to_string()),
        offset_time_original: Some(SECRET_UTC_OFFSET.to_string()),
        ..PhotoExifMetadata::default()
    };
    let meta = PhotoEmbedMetadata {
        exif: &exif,
        capture_time: None,
        recipe: &recipe,
        stock_id: Some(FilmStockId::Chrome64),
        user_caption: None,
    };
    let buf = RgbBuffer {
        width: PHOTO_W,
        height: PHOTO_H,
        pixels: rgb,
    };
    encode_finished_photo(&buf, PhotoDeliveryFormat::Jpeg, JPEG_TEST_QUALITY, &meta)
        .expect("encode tagged source JPEG")
}

fn assert_zero_privacy_leaks(bytes: &[u8], label: &str) {
    for (needle, desc) in [
        (SECRET_CAMERA_MAKE.as_bytes(), "EXIF Make"),
        (SECRET_CAMERA_MODEL.as_bytes(), "EXIF Model"),
        (SECRET_LENS_MODEL.as_bytes(), "EXIF LensModel"),
        (SECRET_CAPTURE_DATE.as_bytes(), "DateTimeOriginal"),
        (BORDER_COM_SIGNATURE, "FILMIC-BORDER JPEG COM segment"),
        (XMP_HEADER_BYTES, "raw XMP header bytes"),
        (EXIF_HEADER_BYTES, "raw Exif APP1 bytes"),
    ] {
        assert!(!contains_subslice(bytes, needle), "{label} leaked {desc}");
    }
    assert!(
        extract_recipe_from_photo_xmp(bytes).is_err(),
        "{label} still contained parsable Filmic XMP recipe"
    );
    let parsed_exif = img_meta::inspect_exif(bytes);
    assert!(
        parsed_exif.make.is_none()
            && parsed_exif.model.is_none()
            && parsed_exif.lens_model.is_none()
            && parsed_exif.aperture_f_number.is_none()
            && parsed_exif.shutter_speed_s.is_none(),
        "{label} still exposed EXIF telemetry: {parsed_exif:?}"
    );
    if bytes.starts_with(&[0xFF, 0xD8]) {
        assert!(
            parse_jpeg_exif_metadata(bytes).is_err(),
            "{label} JPEG must not carry APP1 EXIF/GPS segment"
        );
    }
}

fn build_synthetic_dng_with_secret_metadata(seed_offset: u16) -> Vec<u8> {
    let pixel_count = (BURST_W as usize) * (BURST_H as usize);
    let mut raw_le = Vec::with_capacity(pixel_count * 2);
    for idx in 0..pixel_count {
        let idx_u16 = u16::try_from(idx % usize::from(BURST_SIGNAL_MOD)).unwrap_or(0);
        let sample = BURST_SIGNAL_BASE
            .saturating_add(idx_u16.wrapping_mul(BURST_SIGNAL_STEP))
            .saturating_add(seed_offset);
        raw_le.extend_from_slice(&sample.to_le_bytes());
    }
    let recipe = preset_for_stock(FilmStockId::Golden200).recipe;
    let xmp = filmic_engine::capture::exif_xmp::build_recipe_xmp_packet(
        &recipe,
        Some(FilmStockId::Golden200),
    )
    .expect("build burst test XMP");
    let options = DngExportOptions {
        orientation: TiffOrientation::TopLeft,
        black_level: BURST_BLACK_LEVEL,
        xmp_packet: Some(xmp.into_bytes()),
        make: Some(SECRET_CAMERA_MAKE.to_string()),
        model: Some(SECRET_CAMERA_MODEL.to_string()),
        ..DngExportOptions::default()
    };
    let mut cursor = Cursor::new(Vec::new());
    export_dng_with_options(
        &mut cursor,
        &raw_le,
        PixelSize {
            width: BURST_W,
            height: BURST_H,
        },
        &options,
    )
    .expect("export synthetic burst DNG");
    cursor.into_inner()
}

fn framed_shared_options(
    bit_depth: OutputBitDepthArg,
    strip_metadata: bool,
) -> SharedDevelopOptions {
    SharedDevelopOptions {
        preset: Some("chrome-64".to_string()),
        recipe: None,
        lut: None,
        emulsion: EmulsionOverrideArgs {
            frame_caption: Some(SECRET_CAPTION.to_string()),
            bit_depth: Some(bit_depth),
            strip_metadata,
            ..EmulsionOverrideArgs::default()
        },
        framing: FrameCliArgs {
            frame_style: FrameStyleArg::GalleryWhite,
            frame_aspect: FrameAspectArg::Original,
            hide_frame_sim: false,
            hide_frame_exif: false,
        },
        quality: JPEG_TEST_QUALITY,
    }
}

fn read_bytes(path: &Path) -> Vec<u8> {
    fs::read(path).expect("read generated output file")
}

#[test]
fn framed_single_and_batch_strip_metadata_scrubs_all_formats_and_com_markers() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let src_jpeg_path = tmp.path().join("tagged_input.jpg");
    fs::write(&src_jpeg_path, build_tagged_source_jpeg()).expect("write tagged JPEG");

    // Control (strip_metadata = false): framed JPEG must contain EXIF, GPS, XMP, and COM border tag.
    let preserved_jpg_path = tmp.path().join("framed_preserved.jpg");
    let preserved_opts = framed_shared_options(OutputBitDepthArg::Bits8, false);
    let preserved_outcome = run_framed_single_develop_with_outcome(
        &src_jpeg_path,
        &preserved_jpg_path,
        &preserved_opts,
    )
    .expect("framed single preserved JPEG");
    let preserved_bytes = read_bytes(&preserved_jpg_path);
    assert!(
        contains_subslice(&preserved_bytes, BORDER_COM_SIGNATURE),
        "preserved framed JPEG must carry FILMIC-BORDER COM marker"
    );
    assert!(
        extract_recipe_from_photo_xmp(&preserved_bytes).is_ok(),
        "preserved framed JPEG must carry Filmic XMP recipe"
    );
    let parsed_preserved_jpeg =
        parse_jpeg_exif_metadata(&preserved_bytes).expect("preserved JPEG EXIF must parse");
    assert_eq!(parsed_preserved_jpeg.make, SECRET_CAMERA_MAKE);
    assert!(parsed_preserved_jpeg.gps.is_some());

    // Privacy-stripped single framed outputs across EVERY supported container & bit depth:
    let stripped_cases = [
        ("framed_stripped.jpg", OutputBitDepthArg::Bits8, 8_u8),
        ("framed_stripped_8.png", OutputBitDepthArg::Bits8, 8_u8),
        ("framed_stripped_16.png", OutputBitDepthArg::Bits16, 16_u8),
        ("framed_stripped_16.tif", OutputBitDepthArg::Bits16, 16_u8),
        ("framed_stripped.webp", OutputBitDepthArg::Bits8, 8_u8),
        ("framed_stripped_8.jxl", OutputBitDepthArg::Bits8, 8_u8),
        ("framed_stripped_16.jxl", OutputBitDepthArg::Bits16, 16_u8),
    ];
    for (filename, bit_depth, expected_bits) in stripped_cases {
        let out_path = tmp.path().join(filename);
        let opts = framed_shared_options(bit_depth, true);
        let outcome = run_framed_single_develop_with_outcome(&src_jpeg_path, &out_path, &opts)
            .expect("framed single stripped develop must succeed");
        assert_eq!(outcome.width, preserved_outcome.width);
        assert_eq!(outcome.height, preserved_outcome.height);
        assert_eq!(outcome.bit_depth, expected_bits);
        let bytes = read_bytes(&out_path);
        assert_zero_privacy_leaks(&bytes, filename);
        assert!(
            !bytes.is_empty(),
            "{filename} output bytes must be non-empty"
        );
    }

    // Framed parallel batch with --strip-metadata:
    let batch_in_dir = tmp.path().join("batch_in");
    let batch_out_dir = tmp.path().join("batch_out");
    fs::create_dir_all(&batch_in_dir).expect("create batch_in");
    let batch_a = batch_in_dir.join("a.jpg");
    let batch_b = batch_in_dir.join("b.jpg");
    let src_bytes = read_bytes(&src_jpeg_path);
    fs::write(&batch_a, &src_bytes).expect("write batch a");
    fs::write(&batch_b, &src_bytes).expect("write batch b");

    let batch_opts = framed_shared_options(OutputBitDepthArg::Bits8, true);
    let summary = execute_framed_batch_summary::<fn(&_, usize, usize)>(
        &[batch_a, batch_b],
        &batch_out_dir,
        &batch_opts,
        Some(2),
        true,
        None,
    )
    .expect("framed batch with strip_metadata");
    assert_eq!(summary.succeeded, 2);
    assert_eq!(summary.failed, 0);
    for name in ["a.jpg", "b.jpg"] {
        let out_bytes = read_bytes(&batch_out_dir.join(name));
        assert_zero_privacy_leaks(&out_bytes, &format!("framed_batch/{name}"));
    }
}

#[test]
fn burst_cli_strip_metadata_scrubs_output_photo_and_merged_dng() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dng_a = tmp.path().join("burst_0.dng");
    let dng_b = tmp.path().join("burst_1.dng");
    fs::write(&dng_a, build_synthetic_dng_with_secret_metadata(0)).expect("write burst_0.dng");
    fs::write(&dng_b, build_synthetic_dng_with_secret_metadata(17)).expect("write burst_1.dng");

    // Control: burst without --strip-metadata keeps EXIF/XMP/COM and DNG XMP.
    let kept_jpg = tmp.path().join("burst_kept.jpg");
    let kept_dng = tmp.path().join("burst_kept.dng");
    let kept_opts = framed_shared_options(OutputBitDepthArg::Bits8, false);
    execute_burst_develop(
        &[dng_a.clone(), dng_b.clone()],
        &kept_jpg,
        Some(&kept_dng),
        &kept_opts,
        false,
    )
    .expect("burst develop preserved");
    let kept_jpg_bytes = read_bytes(&kept_jpg);
    let kept_dng_bytes = read_bytes(&kept_dng);
    assert!(contains_subslice(&kept_jpg_bytes, BORDER_COM_SIGNATURE));
    assert!(extract_recipe_from_photo_xmp(&kept_jpg_bytes).is_ok());
    assert!(extract_recipe_from_photo_xmp(&kept_dng_bytes).is_ok());

    // Privacy-stripped burst: both output photo AND merged DNG must have zero leaks!
    let stripped_jpg = tmp.path().join("burst_stripped.jpg");
    let stripped_dng = tmp.path().join("burst_stripped.dng");
    let stripped_opts = framed_shared_options(OutputBitDepthArg::Bits8, true);
    execute_burst_develop(
        &[dng_a, dng_b],
        &stripped_jpg,
        Some(&stripped_dng),
        &stripped_opts,
        false,
    )
    .expect("burst develop stripped");
    let stripped_jpg_bytes = read_bytes(&stripped_jpg);
    let stripped_dng_bytes = read_bytes(&stripped_dng);
    assert_zero_privacy_leaks(&stripped_jpg_bytes, "burst_stripped.jpg");
    assert_zero_privacy_leaks(&stripped_dng_bytes, "burst_stripped.dng");

    // Both stripped photo and stripped merged DNG must still decode cleanly!
    let decoded_photo = image::load_from_memory(&stripped_jpg_bytes).expect("decode burst JPEG");
    assert!(decoded_photo.width() > BURST_W && decoded_photo.height() > BURST_H);
    let dng_info = inspect_raw_dng_bytes(stripped_dng_bytes).expect("inspect scrubbed merged DNG");
    assert_eq!(dng_info.width, BURST_W);
    assert_eq!(dng_info.height, BURST_H);
}

#[test]
fn live_viewfinder_grain_animates_even_when_recipe_time_is_nonzero() {
    let mut ccd_recipe = preset_for_stock(FilmStockId::CompactCcd).recipe;
    ccd_recipe.lens_correction = LensCorrectionMode::Auto;
    ccd_recipe.dehaze_amount = TEST_DEHAZE_AMOUNT;

    for time_s in [
        0.0_f32,
        NONZERO_RECIPE_TIME_A,
        NONZERO_RECIPE_TIME_B,
        f32::NAN,
    ] {
        let mut r = ccd_recipe.clone();
        r.time = time_s;
        let ubo = FilmSimUniforms::for_live_preview_surface(
            &r,
            (1280, 720),
            Some(FilmStockId::CompactCcd),
        );
        assert!(
            !ubo.has_grain_seed_override(),
            "for_live_preview_surface must unconditionally clear grain_seed_override bit 0 (time={time_s})"
        );
        assert!(
            ubo.auto_lens_correction_enabled(),
            "clearing bit 0 must preserve auto_lens_correction bit 1"
        );
        assert!(
            ubo.is_compact_ccd_sensor(),
            "clearing bit 0 must preserve compact CCD bit 2"
        );
        assert!(
            (ubo.dehaze_amount() - TEST_DEHAZE_AMOUNT).abs() < 0.01,
            "clearing bit 0 must preserve high-16 dehaze_amount (got {})",
            ubo.dehaze_amount()
        );
    }

    // Bitmap / non-Vulkan live camera preview must animate grain across consecutive frames.
    let flat_gray =
        vec![LIVE_PREVIEW_MID_GRAY; (LIVE_PREVIEW_W * LIVE_PREVIEW_H) as usize * RGB_CHANNELS];
    let render_live = |recipe: &FilmRecipe, stock: Option<FilmStockId>| {
        develop_rgb_image(
            flat_gray.clone(),
            LIVE_PREVIEW_W,
            LIVE_PREVIEW_H,
            recipe.clone(),
            stock,
            LIVE_PREVIEW_GRADED_ONLY_QUALITY,
        )
        .expect("live preview frame")
        .preview_bmp_bytes
    };
    let mut grainy_recipe = preset_for_stock(FilmStockId::Chrome64).recipe;
    grainy_recipe.grain_amount = 0.35;
    grainy_recipe.time = NONZERO_RECIPE_TIME_A;
    assert_ne!(
        render_live(&grainy_recipe, Some(FilmStockId::Chrome64)),
        render_live(&grainy_recipe, Some(FilmStockId::Chrome64)),
        "consecutive live viewfinder bitmap frames with grain_amount > 0 must animate grain"
    );

    // Zero grain must remain 0-LSB deterministic across consecutive live frames.
    let grainless_recipe = FilmRecipe {
        grain_amount: 0.0,
        time: NONZERO_RECIPE_TIME_B,
        ..FilmRecipe::default()
    };
    assert_eq!(
        render_live(&grainless_recipe, None),
        render_live(&grainless_recipe, None),
        "grainless live preview frames must remain 0-LSB identical"
    );
}

fn build_chroma_checkerboard_rgb() -> Vec<u8> {
    let mut checkerboard = Vec::with_capacity((VIDEO_W * VIDEO_H) as usize * RGB_CHANNELS);
    for y in 0..VIDEO_H {
        for x in 0..VIDEO_W {
            if (x + y).is_multiple_of(2) {
                checkerboard.extend_from_slice(&[188_u8, 102, 108]);
            } else {
                checkerboard.extend_from_slice(&[98_u8, 148, 184]);
            }
        }
    }
    checkerboard
}

fn assert_decoded_sdr_zeroes_denoise(
    heavy_denoise_recipe: &FilmRecipe,
    zero_denoise_recipe: &FilmRecipe,
) {
    let y_src: Vec<u8> = (0..(VIDEO_W * VIDEO_H) as usize)
        .map(|i| {
            if (i + (i / VIDEO_W as usize)).is_multiple_of(2) {
                160
            } else {
                96
            }
        })
        .collect();
    let chroma_len = ((VIDEO_W / 2) * (VIDEO_H / 2)) as usize;
    let u_src: Vec<u8> = (0..chroma_len)
        .map(|i| if i.is_multiple_of(2) { 92 } else { 164 })
        .collect();
    let v_src: Vec<u8> = (0..chroma_len)
        .map(|i| if i.is_multiple_of(2) { 172 } else { 88 })
        .collect();
    let (y_stride, uv_stride) = (VIDEO_W as usize, (VIDEO_W / 2) as usize);
    let src_planes = [
        YuvPlane {
            data: &y_src,
            row_stride: y_stride,
            pixel_stride: 1,
        },
        YuvPlane {
            data: &u_src,
            row_stride: uv_stride,
            pixel_stride: 1,
        },
        YuvPlane {
            data: &v_src,
            row_stride: uv_stride,
            pixel_stride: 1,
        },
    ];
    let fmt = DecodedFrameFormat {
        width: VIDEO_W,
        height: VIDEO_H,
        bits: DecodedSampleBits::Eight,
        matrix: DecodedYuvMatrix::Bt709,
        full_range: false,
        transfer: DecodedTransfer::Sdr,
        rotation_degrees: 0,
    };
    let run_decoded = |recipe: &FilmRecipe| -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let json = recipe.to_json().expect("serialize recipe");
        let (mut dy, mut du, mut dv) = (
            vec![0_u8; (VIDEO_W * VIDEO_H) as usize],
            vec![0_u8; chroma_len],
            vec![0_u8; chroma_len],
        );
        let planes = RawYuvPlanes {
            y: RawYuvPlane {
                ptr: dy.as_mut_ptr(),
                len: dy.len(),
                row_stride: y_stride,
                pixel_stride: 1,
            },
            u: RawYuvPlane {
                ptr: du.as_mut_ptr(),
                len: du.len(),
                row_stride: uv_stride,
                pixel_stride: 1,
            },
            v: Some(RawYuvPlane {
                ptr: dv.as_mut_ptr(),
                len: dv.len(),
                row_stride: uv_stride,
                pixel_stride: 1,
            }),
        };
        // SAFETY: Output plane buffers are exclusively owned and valid for their lengths.
        let ok = unsafe {
            develop_decoded_frame_into_planes(
                src_planes,
                &fmt,
                &json,
                Some("Golden200"),
                5,
                (VIDEO_W, VIDEO_H, YuvSampleFormat::Sdr8),
                planes,
            )
        };
        assert!(ok, "develop_decoded_frame_into_planes must succeed");
        (dy, du, dv)
    };
    assert_eq!(
        run_decoded(heavy_denoise_recipe),
        run_decoded(zero_denoise_recipe),
        "decoded_frame SDR develop must ignore denoise_luma/denoise_chroma on ISP-denoised video"
    );
}

fn max_byte_diff(a: &[u8], b: &[u8]) -> u8 {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0)
}

fn assert_video_fast_fallback_routing(pattern: &[u8], heavy_denoise_recipe: &FilmRecipe) {
    let mut grainless_golden = heavy_denoise_recipe.clone();
    grainless_golden.grain_amount = 0.0;
    let mut via_recipe_bridge_clean = pattern.to_vec();
    assert!(grade_rgb_frame_with_recipe_in_place(
        &mut via_recipe_bridge_clean,
        VIDEO_W,
        VIDEO_H,
        false,
        false,
        &grainless_golden,
        3,
    ));
    let expected_video_clean = grade_video_frame_rgb(
        pattern,
        VIDEO_W,
        VIDEO_H,
        &grainless_golden,
        Some(FilmStockId::Golden200),
        3,
    )
    .expect("reference grainless video frame grade");
    let max_vf_diff = max_byte_diff(&via_recipe_bridge_clean, &expected_video_clean);
    assert!(
        max_vf_diff <= 2,
        "grade_rgb_frame_with_recipe_in_place must match full Golden200 LUT/HSL/halation pipeline (max_diff={max_vf_diff})"
    );
    let mut legacy_no_lut = pattern.to_vec();
    let legacy_params = NativeVideoGradeParams::from_recipe(&grainless_golden);
    assert!(grade_rgb_frame_in_place_cpu(
        &mut legacy_no_lut,
        VIDEO_W,
        VIDEO_H,
        false,
        &legacy_params,
        3,
        false,
    ));
    let legacy_diff = max_byte_diff(&via_recipe_bridge_clean, &legacy_no_lut);
    assert!(
        legacy_diff >= 8,
        "VideoFast Golden200 3D LUT + HSL grading must diverge visibly from legacy OP_VIDEO_GRADE_RGB (diff={legacy_diff})"
    );
    let (mut grainy_seed_a, mut grainy_seed_b) = (pattern.to_vec(), pattern.to_vec());
    assert!(grade_rgb_frame_with_recipe_in_place(
        &mut grainy_seed_a,
        VIDEO_W,
        VIDEO_H,
        false,
        false,
        heavy_denoise_recipe,
        3,
    ));
    assert!(grade_rgb_frame_with_recipe_in_place(
        &mut grainy_seed_b,
        VIDEO_W,
        VIDEO_H,
        false,
        false,
        heavy_denoise_recipe,
        4,
    ));
    assert_ne!(grainy_seed_a, via_recipe_bridge_clean);
    assert_ne!(grainy_seed_a, grainy_seed_b);
    assert_log_and_registered_video_fallback(pattern, heavy_denoise_recipe);
}

fn encode_test_log8(rgb: &mut [u8], is_hlg: bool) {
    let kind = if is_hlg {
        yuv_log::LogTransferKind::Hlg10Bt2020
    } else {
        yuv_log::LogTransferKind::AcesCctAp1
    };
    let lut = srgb_u8_to_linear_lut();
    let lin: Vec<[f32; RGB_CHANNELS]> = rgb
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .map(|&[r, g, b]| {
            [
                lut[usize::from(r)],
                lut[usize::from(g)],
                lut[usize::from(b)],
            ]
        })
        .collect();
    for (dst, c10) in rgb
        .iter_mut()
        .zip(yuv_log::encode_linear_rec2020_to_log_10bit(&lin, kind))
    {
        *dst = u8::try_from((c10 >> 2).min(u16::from(u8::MAX))).unwrap_or(u8::MAX);
    }
}

fn assert_log_and_registered_video_fallback(pattern: &[u8], heavy_denoise_recipe: &FilmRecipe) {
    let mut log_encoded = pattern.to_vec();
    encode_test_log8(&mut log_encoded, true);
    let log_before = log_encoded.clone();
    assert!(grade_rgb_frame_with_recipe_in_place(
        &mut log_encoded,
        VIDEO_W,
        VIDEO_H,
        true,
        true,
        heavy_denoise_recipe,
        4,
    ));
    assert_ne!(log_encoded, log_before);

    let golden_json = heavy_denoise_recipe.to_json().expect("golden json");
    assert!(filmic_engine::native_video_bridge::sync_active_video_recipe_from_json(&golden_json));
    let mut via_registered = pattern.to_vec();
    let params = NativeVideoGradeParams::from_recipe(heavy_denoise_recipe);
    assert!(grade_rgb_frame_in_place(
        &mut via_registered,
        VIDEO_W,
        VIDEO_H,
        false,
        &params,
        3,
        false,
    ));
    set_active_video_grade_recipe(None);
    assert_ne!(via_registered, pattern);
}

fn assert_op_video_grade_gpu_cpu_parity(pattern: &[u8], params: &NativeVideoGradeParams) {
    let Some((dev, _)) = shared_compute_device() else {
        return;
    };
    let Ok(pipeline) = FilmicComputePipeline::new(dev) else {
        return;
    };
    let mut gpu_base = pattern.to_vec();
    let mut cpu_base = pattern.to_vec();
    pipeline
        .gpu_grade_rgb_frame_in_place(
            &mut RgbPlaneMut {
                data: &mut gpu_base,
                width: VIDEO_W,
                height: VIDEO_H,
            },
            false,
            params,
            77,
            false,
        )
        .expect("gpu_grade_rgb_frame_in_place");
    assert!(grade_rgb_frame_in_place_cpu(
        &mut cpu_base,
        VIDEO_W,
        VIDEO_H,
        false,
        params,
        77,
        false,
    ));
    let max_base_diff = max_byte_diff(&gpu_base, &cpu_base);
    assert!(
        max_base_diff <= MAX_GPU_CPU_DIFF_LSB,
        "OP_VIDEO_GRADE_RGB 2-octave grain GPU/CPU mismatch: max_diff={max_base_diff}"
    );

    let ext_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Rgb,
        tonemap_mode: TonemapMode::Sigmoid,
        grain_amount: 0.35,
        vignette_amount: 0.25,
        ..FilmRecipe::default()
    };
    let (mut recipe_run_a, mut recipe_run_b) = (pattern.to_vec(), pattern.to_vec());
    assert!(grade_rgb_frame_with_recipe_in_place(
        &mut recipe_run_a,
        VIDEO_W,
        VIDEO_H,
        false,
        false,
        &ext_recipe,
        91,
    ));
    assert!(grade_rgb_frame_with_recipe_in_place(
        &mut recipe_run_b,
        VIDEO_W,
        VIDEO_H,
        false,
        false,
        &ext_recipe,
        91,
    ));
    assert_eq!(recipe_run_a, recipe_run_b);
}

#[test]
fn video_pipeline_zeroes_isp_denoise_preserves_texture_and_routes_fallback_through_video_fast() {
    let _guard = VIDEO_BRIDGE_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    reset_native_video_recording_scratch();

    let checkerboard = build_chroma_checkerboard_rgb();
    let mut heavy_denoise_recipe = preset_for_stock(FilmStockId::Golden200).recipe;
    heavy_denoise_recipe.denoise_luma = 0.80;
    heavy_denoise_recipe.denoise_chroma = 0.85;
    heavy_denoise_recipe.grain_amount = 0.25;

    let mut zero_denoise_recipe = heavy_denoise_recipe.clone();
    zero_denoise_recipe.denoise_luma = 0.0;
    zero_denoise_recipe.denoise_chroma = 0.0;

    let graded_from_heavy = grade_video_frame_rgb(
        &checkerboard,
        VIDEO_W,
        VIDEO_H,
        &heavy_denoise_recipe,
        Some(FilmStockId::Golden200),
        3,
    )
    .expect("grade SDR video frame with heavy recipe denoise");
    let graded_from_zero = grade_video_frame_rgb(
        &checkerboard,
        VIDEO_W,
        VIDEO_H,
        &zero_denoise_recipe,
        Some(FilmStockId::Golden200),
        3,
    )
    .expect("grade SDR video frame with zero recipe denoise");
    assert_eq!(
        graded_from_heavy, graded_from_zero,
        "SDR video pipeline must zero denoise_luma & denoise_chroma so micro-texture is never smeared"
    );

    assert_decoded_sdr_zeroes_denoise(&heavy_denoise_recipe, &zero_denoise_recipe);
    let pattern = build_structured_test_pattern_rgb(VIDEO_W, VIDEO_H);
    assert_video_fast_fallback_routing(&pattern, &heavy_denoise_recipe);
    let params = NativeVideoGradeParams::from_recipe(&heavy_denoise_recipe);
    assert_op_video_grade_gpu_cpu_parity(&pattern, &params);
}

mod s79_1_autoexp_and_hdr;
