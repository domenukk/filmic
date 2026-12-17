//! Wave S58 Step 4 (`Track S58.1a`, `D-1`..`D-4`) remediation regression suite:
//! - `D-1`: Native `17^3` & `65^3` `.cube` lattice preservation + `# FILMIC_LUT_SPACE:`
//!   (`SCENE_LINEAR_REC2020` vs `POST_DISPLAY`) across `parse_custom_cube_lut`,
//!   `develop_encoded_image_bytes_with_format`, CPU reference, and GPU `FilmicComputePipeline`.
//! - `D-2`: CLI (`cli::io::execute_develop`) & parallel batch (`pipeline::batch::execute_batch`)
//!   routing Bayer DNG + `cpp == 3` `LinearRaw` DNG through `develop_raw_or_fallback` (`is_raw = 1`)
//!   with `DISPLAY_P3_ICC_PROFILE`, plus `cli_framing` preserving wide-gamut `Display P3` inputs.
//! - `D-3`: `sanitize_recipe` `chromatic_aberration_amount = 0.20` (`100%` UI dial) normalized via
//!   `CHROMATIC_ABERRATION_MAX` to full `1.0x` pre-demosaic Auto Raw Lateral CA (`>= 85%` fringe removal).
//! - `D-4`: Darkroom DNG live preview (`develop_dng_bytes_with_format` at `quality = 1` + `&[]`
//!   cache scrubs) parity across `capture_sharpening`, `auto_ca` (zeroing post-CA), `LinearRaw`
//!   `capture_sharpening`, and `OpcodeList3` `WarpRectilinear` (`ID=1`) + `FixVignetteRadial` (`ID=3`).

use std::{
    fmt::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};

use filmic_engine::{
    FilmRecipe,
    api::{
        develop_dng_bytes_with_format, develop_encoded_image_bytes_with_format,
        parse_custom_cube_lut,
    },
    capture::{
        develop::{OutputGeometry, develop_imported_photo_bytes, develop_raw_or_fallback},
        image_ops::{decode_upright_rgb_from_encoded_bytes, detect_embedded_display_p3_profile},
        photo_frame::cli_framing::{
            FrameAspectArg, FrameCliArgs, FrameStyleArg, SharedDevelopOptions,
            run_framed_single_develop,
        },
    },
    cli::{args::EmulsionOverrideArgs, io::execute_develop},
    color_science::{
        DISPLAY_P3_ICC_PROFILE, LutColorSpace, LutInterpolationMode, PhotoDeliveryFormat,
        PhotoMetadataPayloads, Rgb8Image, encode_rgb8_jpeg, iec_61966_2_1_oetf,
    },
    constants::{
        CHROMATIC_ABERRATION_MAX, DNG_PHOTOMETRIC_CFA, DNG_PHOTOMETRIC_LINEAR_RAW, RGB_CHANNELS,
    },
    gpu_compute_kernels::{FilmSimUniforms, FilmicComputePipeline},
    pipeline::{
        batch::{BatchConfig, BatchItemReport, execute_batch},
        cfa::{BayerCfa, CfaColor},
        dng_opcode::{
            DngFixVignetteRadialOpcode, DngWarpRectilinearOpcode, encode_dng_opcode_list_stream,
        },
        grading::shared_compute_device,
        raw::normalize_auto_ca_strength,
    },
    presets::{get_active_custom_lut, resolve_active_lut},
    recipe::sanitize_recipe,
    scopes::encode_rgb_to_bmp,
};

const U16_FULL_SCALE: f32 = 65_535.0;
const LIVE_PREVIEW_GRADED_ONLY_QUALITY: u8 = 1;
const EXPORT_QUALITY: u8 = 98;
const LOSSLESS_ENCODE_QUALITY: u8 = 100;
const ILLUM_STD_A_CODE: u16 = 17;
const ILLUM_D65_CODE: u16 = 21;
const RATIONAL_SCALE_DENOM: u32 = 10_000;

const IDENTITY_CM_BP: [[i32; 3]; 3] = [[10_000, 0, 0], [0, 10_000, 0], [0, 0, 10_000]];

/// Serializes tests touching process-wide `ACTIVE_CUSTOM_LUT` or Darkroom `&[]` preview caches.
static GLOBAL_ENGINE_STATE_LOCK: Mutex<()> = Mutex::new(());

struct CustomLutClearGuard;

impl Drop for CustomLutClearGuard {
    fn drop(&mut self) {
        if let Err(err) = parse_custom_cube_lut(String::new()) {
            eprintln!("custom LUT clear warning: {err}");
        }
    }
}

struct TempTestDir {
    path: PathBuf,
}

impl TempTestDir {
    fn new(prefix: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("unix epoch")
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("filmic_{prefix}_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }
}

impl Drop for TempTestDir {
    fn drop(&mut self) {
        if let Err(err) = std::fs::remove_dir_all(&self.path) {
            eprintln!("temp test dir cleanup warning: {err}");
        }
    }
}

fn shared_test_pipeline() -> Arc<FilmicComputePipeline> {
    static PIPELINE: OnceLock<Arc<FilmicComputePipeline>> = OnceLock::new();
    Arc::clone(PIPELINE.get_or_init(|| {
        let (dev, _name) =
            shared_compute_device().expect("Mesa Lavapipe / Vulkan or WebGPU device required");
        Arc::new(FilmicComputePipeline::new(dev).expect("FilmicComputePipeline must initialize"))
    }))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded f32 fits in u16"
)]
fn quantize_unit_u16(val: f32) -> u16 {
    (val.clamp(0.0, 1.0) * U16_FULL_SCALE).round() as u16
}

fn encode_srational_mat3_bp(mat_bp: &[[i32; 3]; 3]) -> Vec<u8> {
    mat_bp
        .iter()
        .flatten()
        .flat_map(|&num| [num.to_le_bytes(), 10_000_i32.to_le_bytes()].concat())
        .collect()
}

fn has_exact_display_p3_icc(encoded_bytes: &[u8]) -> bool {
    detect_embedded_display_p3_profile(encoded_bytes).is_some()
        && encoded_bytes
            .windows(DISPLAY_P3_ICC_PROFILE.len())
            .any(|w| w == DISPLAY_P3_ICC_PROFILE)
}

struct SyntheticDngSpec<'a> {
    width: u32,
    height: u32,
    samples_per_pixel: u16,
    photometric: u32,
    white_level: u32,
    baseline_exposure_ev_bp: Option<i32>,
    opcode_3: Option<&'a [u8]>,
    samples_u16: &'a [u16],
}

impl<'a> SyntheticDngSpec<'a> {
    const fn cfa(width: u32, height: u32, samples_u16: &'a [u16]) -> Self {
        Self {
            width,
            height,
            samples_per_pixel: 1,
            photometric: DNG_PHOTOMETRIC_CFA,
            white_level: 65_535,
            baseline_exposure_ev_bp: None,
            opcode_3: None,
            samples_u16,
        }
    }
}

fn build_dng_ifd_entries(
    spec: &SyntheticDngSpec<'_>,
    strip_len: usize,
) -> Vec<(u16, u16, u32, Vec<u8>)> {
    let u32_e = |t: u16, v: u32| (t, 4_u16, 1_u32, v.to_le_bytes().to_vec());
    let u16_e = |t: u16, vs: &[u16]| {
        let b: Vec<u8> = vs.iter().flat_map(|v| v.to_le_bytes()).collect();
        (t, 3_u16, u32::try_from(vs.len()).expect("u16 len"), b)
    };
    let mut entries = vec![
        u32_e(0x00FE, 0),
        u32_e(0x0100, spec.width),
        u32_e(0x0101, spec.height),
        u16_e(0x0102, &vec![16_u16; usize::from(spec.samples_per_pixel)]),
        u16_e(0x0103, &[1]),
        u16_e(
            0x0106,
            &[u16::try_from(spec.photometric).expect("photometric u16")],
        ),
        (0x010F, 2, 7, b"Filmic\0".to_vec()),
        (0x0110, 2, 10, b"FilmicPro\0".to_vec()),
        u32_e(0x0111, 0),
        u16_e(0x0115, &[spec.samples_per_pixel]),
        u32_e(0x0116, spec.height),
        u32_e(0x0117, u32::try_from(strip_len).expect("strip_len u32")),
        u16_e(0x011C, &[1]),
        (0xC612, 1, 4, vec![1, 4, 0, 0]),
        (
            0xC61A,
            5,
            1,
            [0_u32.to_le_bytes(), 1_u32.to_le_bytes()].concat(),
        ),
        u32_e(0xC61D, spec.white_level),
        (0xC621, 10, 9, encode_srational_mat3_bp(&IDENTITY_CM_BP)),
        (0xC622, 10, 9, encode_srational_mat3_bp(&IDENTITY_CM_BP)),
        (
            0xC628,
            5,
            3,
            [10_000_u32; 3]
                .into_iter()
                .flat_map(|n| [n.to_le_bytes(), RATIONAL_SCALE_DENOM.to_le_bytes()].concat())
                .collect(),
        ),
        u16_e(0xC65A, &[ILLUM_STD_A_CODE]),
        u16_e(0xC65B, &[ILLUM_D65_CODE]),
    ];
    if spec.photometric == DNG_PHOTOMETRIC_CFA {
        entries.extend([u16_e(0x828D, &[2, 2]), (0x828E, 1, 4, vec![0, 1, 1, 2])]);
    }
    if let Some(ev_bp) = spec.baseline_exposure_ev_bp {
        entries.push((
            0xC62A,
            10,
            1,
            [ev_bp.to_le_bytes(), 10_000_i32.to_le_bytes()].concat(),
        ));
    }
    if let Some(op3) = spec.opcode_3 {
        entries.push((
            0xC74E,
            7,
            u32::try_from(op3.len()).expect("op3 len"),
            op3.to_vec(),
        ));
    }
    entries.sort_by_key(|e| e.0);
    entries
}

fn build_synthetic_dng(spec: &SyntheticDngSpec<'_>) -> Vec<u8> {
    let strip_bytes: Vec<u8> = spec
        .samples_u16
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .collect();
    let entries = build_dng_ifd_entries(spec, strip_bytes.len());
    let entry_count = u16::try_from(entries.len()).expect("ifd entry count");
    let payload_base = 8 + 2 + entries.len() * 12 + 4;
    let mut payload = Vec::new();
    let mut raw_entries: Vec<(u16, u16, u32, [u8; 4])> = Vec::with_capacity(entries.len());
    for (tag, ty, count, data) in entries {
        if tag == 0x0111 {
            raw_entries.push((tag, ty, count, [0; 4]));
        } else if data.len() <= 4 {
            let mut inline = [0_u8; 4];
            inline[..data.len()].copy_from_slice(&data);
            raw_entries.push((tag, ty, count, inline));
        } else {
            while !payload.len().is_multiple_of(4) {
                payload.push(0);
            }
            let off = u32::try_from(payload_base + payload.len()).expect("payload offset");
            payload.extend_from_slice(&data);
            raw_entries.push((tag, ty, count, off.to_le_bytes()));
        }
    }
    while !payload.len().is_multiple_of(4) {
        payload.push(0);
    }
    let strip_off = u32::try_from(payload_base + payload.len()).expect("strip offset");
    payload.extend_from_slice(&strip_bytes);
    for entry in &mut raw_entries {
        if entry.0 == 0x0111 {
            entry.3 = strip_off.to_le_bytes();
        }
    }
    let mut dng = Vec::with_capacity(payload_base + payload.len());
    dng.extend_from_slice(b"II*\0");
    dng.extend_from_slice(&8_u32.to_le_bytes());
    dng.extend_from_slice(&entry_count.to_le_bytes());
    for (tag, ty, count, raw_val) in raw_entries {
        dng.extend_from_slice(&tag.to_le_bytes());
        dng.extend_from_slice(&ty.to_le_bytes());
        dng.extend_from_slice(&count.to_le_bytes());
        dng.extend_from_slice(&raw_val);
    }
    dng.extend_from_slice(&0_u32.to_le_bytes());
    dng.extend_from_slice(&payload);
    dng
}

fn neutral_test_recipe() -> FilmRecipe {
    FilmRecipe {
        smart_exposure: false,
        smart_awb: false,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        sharpening: 0.0,
        ..FilmRecipe::default()
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "LUT lattice dimensions (<= 65) fit losslessly in f32"
)]
fn build_cube_lut_text(
    dim: usize,
    space_header: &str,
    map_fn: impl Fn([f32; 3], [usize; 3]) -> [f32; 3],
) -> String {
    let mut out =
        format!("# FILMIC_LUT_SPACE: {space_header}\nTITLE \"S58_{dim}\"\nLUT_3D_SIZE {dim}\n");
    let denom = (dim - 1) as f32;
    for bz in 0..dim {
        let b = (bz as f32) / denom;
        for gy in 0..dim {
            let g = (gy as f32) / denom;
            for rx in 0..dim {
                let r = (rx as f32) / denom;
                let [or, og, ob] = map_fn([r, g, b], [rx, gy, bz]);
                writeln!(out, "{or:.6} {og:.6} {ob:.6}").expect("append cube lut line");
            }
        }
    }
    out
}

fn max_u8_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

#[test]
fn d1a_custom_cube_lut_preserves_17_scene_linear_space_vs_33_post_display() {
    let _lock = GLOBAL_ENGINE_STATE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _reset_guard = CustomLutClearGuard;

    let (w, h) = (32_u32, 32_u32);
    let mut patch_rgb = Vec::with_capacity((w * h) as usize * RGB_CHANNELS);
    for y in 0..h {
        for x in 0..w {
            let r = 40_u8 + u8::try_from((x * 180) / (w - 1)).expect("r u8");
            let g = 35_u8 + u8::try_from((y * 175) / (h - 1)).expect("g u8");
            patch_rgb.extend_from_slice(&[r, g, 128_u8]);
        }
    }
    let bmp_bytes = encode_rgb_to_bmp(&patch_rgb, w, h);
    let recipe = neutral_test_recipe().for_rgb_input();
    let gpu = shared_test_pipeline();

    let nonlinear_gamma = |[r, g, b]: [f32; 3], _: [usize; 3]| {
        [r.powf(1.85), g.powf(0.65), (b * 0.85).clamp(0.0, 1.0)]
    };
    let cube_17_scene = build_cube_lut_text(17, "SCENE_LINEAR_REC2020", nonlinear_gamma);
    let summary_17 = parse_custom_cube_lut(cube_17_scene).expect("parse 17^3 scene LUT");
    assert_eq!(summary_17.dimension, 17);
    let active_17 = get_active_custom_lut().expect("active 17^3 custom LUT");
    assert_eq!(active_17.dimension, 17);
    assert_eq!(active_17.floats.len(), 17 * 17 * 17 * 4);
    assert_eq!(active_17.color_space, LutColorSpace::SceneLinearRec2020);

    let dev_17_scene = develop_encoded_image_bytes_with_format(
        bmp_bytes.clone(),
        recipe.clone(),
        None,
        PhotoDeliveryFormat::Jpeg,
        LOSSLESS_ENCODE_QUALITY,
    )
    .expect("develop 17^3 SceneLinearRec2020");
    let cpu_17_rgb = decode_upright_rgb_from_encoded_bytes(&dev_17_scene.jpeg_bytes)
        .expect("decode 4:4:4 q100 jpeg 17^3")
        .pixels;
    let resolved_17 = resolve_active_lut(None).expect("resolve 17^3 LUT");
    let gpu_17_rgb = gpu
        .process_rgb(&patch_rgb, w, h, &recipe, Some(&resolved_17.floats))
        .expect("GPU 17^3 SceneLinearRec2020 grade");
    let cpu_direct_17_rgb =
        filmic_engine::cpu_reference::cpu_grade_rgb_reference(&patch_rgb, w, h, &recipe, None);
    assert!(
        max_u8_diff(&cpu_direct_17_rgb, &gpu_17_rgb) <= 1,
        "17^3 SceneLinearRec2020 direct GPU vs CPU max diff {} > 1 LSB",
        max_u8_diff(&cpu_direct_17_rgb, &gpu_17_rgb)
    );
    // Q100 4:4:4 JPEG round-trips through BT.601 YCbCr + 8x8 DCT/IDCT (`B = Y + 1.772*Cb` can
    // shift up to 3 LSB on R=0 clipped cyan ramps in both fast_jpeg and jpeg-encoder).
    assert!(
        max_u8_diff(&cpu_17_rgb, &gpu_17_rgb) <= 3,
        "17^3 SceneLinearRec2020 Q100 JPEG vs GPU max diff {} > 3 LSB",
        max_u8_diff(&cpu_17_rgb, &gpu_17_rgb)
    );

    let cube_33_post = build_cube_lut_text(33, "POST_DISPLAY", nonlinear_gamma);
    parse_custom_cube_lut(cube_33_post).expect("parse 33^3 PostDisplay LUT");
    let dev_33_post = develop_encoded_image_bytes_with_format(
        bmp_bytes,
        recipe,
        None,
        PhotoDeliveryFormat::Jpeg,
        LOSSLESS_ENCODE_QUALITY,
    )
    .expect("develop 33^3 PostDisplay");
    let cpu_33_post_rgb = decode_upright_rgb_from_encoded_bytes(&dev_33_post.jpeg_bytes)
        .expect("decode 4:4:4 q100 jpeg 33^3")
        .pixels;
    assert!(
        max_u8_diff(&cpu_17_rgb, &cpu_33_post_rgb) >= 25,
        "SCENE_LINEAR_REC2020 must produce distinct transfer vs POST_DISPLAY (max diff={})",
        max_u8_diff(&cpu_17_rgb, &cpu_33_post_rgb)
    );
}

#[test]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] test channel fits in u8"
)]
fn d1b_custom_cube_lut_preserves_65_odd_knot_vs_33_resampling() {
    let _lock = GLOBAL_ENGINE_STATE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _reset_guard = CustomLutClearGuard;

    let (w, h) = (32_u32, 32_u32);
    let recipe = neutral_test_recipe().for_rgb_input();
    let gpu = shared_test_pipeline();
    let odd_knot_lut = |[r, g, b]: [f32; 3], [rx, gy, bz]: [usize; 3]| {
        if rx == 33 && gy == 33 && bz == 33 {
            [0.92, 0.12, 0.88]
        } else {
            [r, g, b]
        }
    };
    let cube_65_scene = build_cube_lut_text(65, "SCENE_LINEAR_REC2020", odd_knot_lut);
    let summary_65 = parse_custom_cube_lut(cube_65_scene).expect("parse 65^3 scene LUT");
    assert_eq!(summary_65.dimension, 65);
    let active_65 = get_active_custom_lut().expect("active 65^3 custom LUT");
    assert_eq!(active_65.dimension, 65);
    assert_eq!(active_65.floats.len(), 65 * 65 * 65 * 4);
    assert_eq!(active_65.color_space, LutColorSpace::SceneLinearRec2020);

    let target_lin = 33.0_f32 / 64.0;
    let target_u8 = (iec_61966_2_1_oetf(target_lin) * 255.0)
        .round()
        .clamp(0.0, 255.0) as u8;
    let knot_rgb = vec![target_u8; (w * h) as usize * RGB_CHANNELS];
    let knot_bmp = encode_rgb_to_bmp(&knot_rgb, w, h);

    let dev_65 = develop_encoded_image_bytes_with_format(
        knot_bmp,
        recipe.clone(),
        None,
        PhotoDeliveryFormat::Jpeg,
        LOSSLESS_ENCODE_QUALITY,
    )
    .expect("develop 65^3 odd-knot LUT");
    let cpu_65_rgb = decode_upright_rgb_from_encoded_bytes(&dev_65.jpeg_bytes)
        .expect("decode 65^3 q100 jpeg")
        .pixels;
    let gpu_65_rgb = gpu
        .process_rgb(&knot_rgb, w, h, &recipe, Some(&active_65.floats))
        .expect("GPU 65^3 odd-knot grade");
    assert!(
        max_u8_diff(&cpu_65_rgb, &gpu_65_rgb) <= 2,
        "65^3 SceneLinearRec2020 GPU vs CPU max diff {} > 2 LSB",
        max_u8_diff(&cpu_65_rgb, &gpu_65_rgb)
    );

    let uniforms_33 = FilmSimUniforms::from_recipe(&recipe, (w, h), None).with_lut_config(
        33,
        LutColorSpace::SceneLinearRec2020,
        LutInterpolationMode::MonotonePchip,
    );
    let resampled_33 = active_65.floats_33();
    let gpu_resampled_33 = gpu
        .process_rgb_with_uniforms(&knot_rgb, w, h, &recipe, Some(&resampled_33), uniforms_33)
        .expect("GPU resampled 33^3 grade");
    assert!(
        max_u8_diff(&cpu_65_rgb, &gpu_resampled_33) >= 80,
        "Native 65^3 lattice must preserve odd-index knot lost by 33^3 resampling (diff={})",
        max_u8_diff(&cpu_65_rgb, &gpu_resampled_33)
    );
}

fn stage_cfa_and_linear_raw_test_dngs(
    dir: &Path,
    (w, h): (u32, u32),
) -> (Vec<u8>, PathBuf, PathBuf) {
    let mut bayer_u16 = vec![0_u16; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let v = if x < w / 2 { 0.22_f32 } else { 0.85_f32 };
            bayer_u16[(y * w + x) as usize] = quantize_unit_u16(v);
        }
    }
    let cfa_dng = build_synthetic_dng(&SyntheticDngSpec {
        baseline_exposure_ev_bp: Some(20_000),
        ..SyntheticDngSpec::cfa(w, h, &bayer_u16)
    });
    let cfa_path = dir.join("scene_cfa.dng");
    std::fs::write(&cfa_path, &cfa_dng).expect("write cfa dng");

    let mut lr_u16 = Vec::with_capacity((w * h) as usize * 3);
    for y in 0..h {
        for x in 0..w {
            let r = if x < w / 2 { 0.72 } else { 0.25 };
            let g = if y < h / 2 { 0.20 } else { 0.65 };
            lr_u16.extend_from_slice(&[
                quantize_unit_u16(r),
                quantize_unit_u16(g),
                quantize_unit_u16(0.18),
            ]);
        }
    }
    let lr_dng = build_synthetic_dng(&SyntheticDngSpec {
        width: w,
        height: h,
        samples_per_pixel: 3,
        photometric: DNG_PHOTOMETRIC_LINEAR_RAW,
        white_level: 65_535,
        baseline_exposure_ev_bp: Some(15_000),
        opcode_3: None,
        samples_u16: &lr_u16,
    });
    let lr_path = dir.join("scene_linear_raw.dng");
    std::fs::write(&lr_path, &lr_dng).expect("write linear raw dng");
    (cfa_dng, cfa_path, lr_path)
}

#[test]
fn d2a_cli_and_batch_route_cfa_and_linear_raw_with_display_p3_icc() {
    let _lock = GLOBAL_ENGINE_STATE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _reset_guard = CustomLutClearGuard;
    let tmp = TempTestDir::new("s58_d2a_cli_batch");

    let (w, h) = (32_u32, 24_u32);
    let (cfa_dng, cfa_path, lr_path) = stage_cfa_and_linear_raw_test_dngs(&tmp.path, (w, h));

    let p3_recipe = FilmRecipe {
        color_space: filmic_engine::color_science::OutputColorSpace::DisplayP3,
        ..neutral_test_recipe()
    };
    let recipe_path = tmp.path.join("p3_recipe.json");
    std::fs::write(&recipe_path, p3_recipe.to_json().expect("json")).expect("write recipe");

    let cli_cfa_out = tmp.path.join("cli_cfa_out.jpg");
    let cli_lr_out = tmp.path.join("cli_lr_out.jpg");
    let empty_emulsion = EmulsionOverrideArgs::default();
    execute_develop(
        &cfa_path,
        &cli_cfa_out,
        None,
        Some(&recipe_path),
        &empty_emulsion,
        EXPORT_QUALITY,
    )
    .expect("CLI execute_develop on CFA DNG");
    execute_develop(
        &lr_path,
        &cli_lr_out,
        None,
        Some(&recipe_path),
        &empty_emulsion,
        EXPORT_QUALITY,
    )
    .expect("CLI execute_develop on LinearRaw DNG");

    let cli_cfa_bytes = std::fs::read(&cli_cfa_out).expect("read cli cfa jpg");
    let cli_lr_bytes = std::fs::read(&cli_lr_out).expect("read cli lr jpg");
    assert!(has_exact_display_p3_icc(&cli_cfa_bytes));
    assert!(has_exact_display_p3_icc(&cli_lr_bytes));

    let ref_cfa = develop_raw_or_fallback(&cfa_dng, &p3_recipe, None, OutputGeometry::Stored)
        .expect("ref cfa")
        .graded;
    let cli_cfa_decoded = decode_upright_rgb_from_encoded_bytes(&cli_cfa_bytes).expect("decode");
    assert!(max_u8_diff(&cli_cfa_decoded.pixels, &ref_cfa.pixels) <= 3);
    assert!(cli_cfa_decoded.pixels[((12 * w + 24) as usize) * 3] < 248);

    let srgb_src_path = tmp.path.join("srgb_input.jpg");
    let srgb_src_bytes = encode_rgb8_jpeg(
        Rgb8Image {
            pixels: &vec![180_u8; (16 * 16) * 3],
            width: 16,
            height: 16,
        },
        EXPORT_QUALITY,
        &PhotoMetadataPayloads::default(),
    )
    .expect("encode srgb input jpg");
    std::fs::write(&srgb_src_path, &srgb_src_bytes).expect("write srgb input");

    let batch_out_dir = tmp.path.join("batch_out");
    let batch_summary = execute_batch::<fn(&BatchItemReport, usize, usize)>(
        &BatchConfig {
            input_paths: vec![cfa_path, lr_path, srgb_src_path],
            output_dir: batch_out_dir.clone(),
            recipe: p3_recipe,
            threads: Some(2),
            quality: EXPORT_QUALITY,
            overwrite: true,
        },
        None,
    )
    .expect("execute_batch must succeed");
    assert_eq!((batch_summary.succeeded, batch_summary.failed), (3, 0));
    for out_name in ["scene_cfa.jpg", "scene_linear_raw.jpg", "srgb_input.jpg"] {
        let out_bytes = std::fs::read(batch_out_dir.join(out_name)).expect("read batch jpg");
        assert!(has_exact_display_p3_icc(&out_bytes));
    }
}

#[test]
fn d2b_cli_framing_preserves_wide_gamut_display_p3() {
    let _lock = GLOBAL_ENGINE_STATE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _reset_guard = CustomLutClearGuard;
    let tmp = TempTestDir::new("s58_d2b_cli_framing");

    let p3_recipe = FilmRecipe {
        color_space: filmic_engine::color_science::OutputColorSpace::DisplayP3,
        ..neutral_test_recipe()
    };
    let recipe_path = tmp.path.join("p3_recipe.json");
    std::fs::write(&recipe_path, p3_recipe.to_json().expect("json")).expect("write recipe");

    let p3_saturated_pixels: Vec<u8> = [250_u8, 28_u8, 22_u8].repeat(24 * 24);
    let p3_src_jpg = encode_rgb8_jpeg(
        Rgb8Image {
            pixels: &p3_saturated_pixels,
            width: 24,
            height: 24,
        },
        LOSSLESS_ENCODE_QUALITY,
        &PhotoMetadataPayloads {
            exif_tiff: None,
            xmp_packet: None,
            icc_profile: Some(DISPLAY_P3_ICC_PROFILE),
        },
    )
    .expect("encode P3 source jpg");
    let p3_in_path = tmp.path.join("wide_gamut_p3.jpg");
    let p3_framed_out = tmp.path.join("wide_gamut_framed.jpg");
    std::fs::write(&p3_in_path, &p3_src_jpg).expect("write P3 source");

    let shared_opts = SharedDevelopOptions {
        preset: None,
        recipe: Some(recipe_path),
        lut: None,
        emulsion: EmulsionOverrideArgs::default(),
        framing: FrameCliArgs {
            frame_style: FrameStyleArg::GalleryWhite,
            frame_aspect: FrameAspectArg::Original,
            hide_frame_sim: false,
            hide_frame_exif: false,
        },
        quality: EXPORT_QUALITY,
    };
    run_framed_single_develop(&p3_in_path, &p3_framed_out, &shared_opts)
        .expect("run_framed_single_develop on Display P3 input");
    let framed_bytes = std::fs::read(&p3_framed_out).expect("read framed P3 jpg");
    assert!(has_exact_display_p3_icc(&framed_bytes));

    let ref_imported =
        develop_imported_photo_bytes(&p3_src_jpg, &p3_recipe, None, OutputGeometry::Stored)
            .expect("develop_imported_photo_bytes")
            .graded;
    let framed_raw_p3 = image::load_from_memory(&framed_bytes)
        .expect("decode framed P3 code values")
        .to_rgb8();
    let center_px = framed_raw_p3.get_pixel(framed_raw_p3.width() / 2, framed_raw_p3.height() / 3);
    let ref_center = &ref_imported.pixels[((12 * 24 + 12) * 3)..((12 * 24 + 12) * 3 + 3)];
    assert!(max_u8_diff(&center_px.0, ref_center) <= 3);
    assert!(center_px.0[0] >= 244 && center_px.0[1] <= 32);
}

#[expect(
    clippy::cast_precision_loss,
    reason = "synthetic test image coordinates (< 512) fit losslessly in f32"
)]
fn synthesize_smooth_ca_bayer_u16(
    width: u32,
    height: u32,
    red_corner_shift_px: f32,
    blue_corner_shift_px: f32,
) -> (Vec<u16>, Vec<u16>) {
    let cx = 0.5 * (width as f32) - 0.5;
    let cy = 0.5 * (height as f32) - 0.5;
    let r_max = cx.hypot(cy);
    let inv_rm2 = 1.0 / (r_max * r_max);
    let red_k1 = red_corner_shift_px / r_max;
    let blue_k1 = blue_corner_shift_px / r_max;
    let eval_scene = |x: f32, y: f32| -> f32 {
        let r = (x - cx).hypot(y - cy);
        (0.47 + 0.37 * ((r * 0.085).sin() * 1.45).tanh()).clamp(0.08, 0.86)
    };

    let mut clean = vec![0_u16; (width * height) as usize];
    let mut aberrated = vec![0_u16; (width * height) as usize];
    for y in 0..height {
        for x in 0..width {
            let (xf, yf) = (x as f32, y as f32);
            clean[(y * width + x) as usize] = quantize_unit_u16(eval_scene(xf, yf));
            let dx = xf - cx;
            let dy = yf - cy;
            let r2 = (dx * dx + dy * dy) * inv_rm2;
            let scale = match BayerCfa::Rggb.color_at(y, x) {
                CfaColor::Green => 1.0,
                CfaColor::Red => 1.0 / (1.0 + red_k1 * r2),
                CfaColor::Blue => 1.0 / (1.0 + blue_k1 * r2),
            };
            aberrated[(y * width + x) as usize] =
                quantize_unit_u16(eval_scene(cx + dx * scale, cy + dy * scale));
        }
    }
    (clean, aberrated)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "test dimensions fit losslessly in f32"
)]
fn mean_outer_rb_fringe_u8(rgb: &[u8], width: u32, height: u32) -> f32 {
    let margin = 10_u32;
    let cx = 0.5 * (width as f32) - 0.5;
    let cy = 0.5 * (height as f32) - 0.5;
    let min_r = 0.45 * cx.hypot(cy);
    let mut sum = 0.0_f32;
    let mut count = 0_u32;
    for y in margin..(height - margin) {
        for x in margin..(width - margin) {
            if ((x as f32) - cx).hypot((y as f32) - cy) < min_r {
                continue;
            }
            let off = ((y * width + x) as usize) * RGB_CHANNELS;
            let (r, g, b) = (
                f32::from(rgb[off]),
                f32::from(rgb[off + 1]),
                f32::from(rgb[off + 2]),
            );
            sum += (r - g).abs() + (b - g).abs();
            count += 1;
        }
    }
    sum / (count.max(1) as f32)
}

#[test]
fn d3_sanitized_ca_max_applies_full_pre_demosaic_auto_ca_in_develop_dng_bytes() {
    let _lock = GLOBAL_ENGINE_STATE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _reset_guard = CustomLutClearGuard;

    assert!((normalize_auto_ca_strength(0.0) - 0.0).abs() <= 1.0e-6);
    assert!((normalize_auto_ca_strength(0.10) - 0.5).abs() <= 1.0e-6);
    assert!((normalize_auto_ca_strength(CHROMATIC_ABERRATION_MAX) - 1.0).abs() <= 1.0e-6);

    let (w, h) = (192_u32, 144_u32);
    let (clean_u16, aberrated_u16) = synthesize_smooth_ca_bayer_u16(w, h, 3.4, -3.0);
    let clean_dng = build_synthetic_dng(&SyntheticDngSpec::cfa(w, h, &clean_u16));
    let aberrated_dng = build_synthetic_dng(&SyntheticDngSpec::cfa(w, h, &aberrated_u16));

    let base_recipe = sanitize_recipe(FilmRecipe {
        chromatic_aberration_amount: 0.0,
        lens_correction: filmic_engine::recipe::LensCorrectionMode::Off,
        ..neutral_test_recipe()
    });
    let full_ca_recipe = sanitize_recipe(FilmRecipe {
        chromatic_aberration_amount: CHROMATIC_ABERRATION_MAX,
        ..neutral_test_recipe()
    });
    assert!((full_ca_recipe.chromatic_aberration_amount - 0.20).abs() <= 1.0e-6);

    let clean_rgb = dev_dng_q100_jpeg_rgb(clean_dng, base_recipe.clone());
    let before_rgb = dev_dng_q100_jpeg_rgb(aberrated_dng.clone(), base_recipe);
    let after_rgb = dev_dng_q100_jpeg_rgb(aberrated_dng, full_ca_recipe);

    let fringe_clean = mean_outer_rb_fringe_u8(&clean_rgb, w, h);
    let fringe_before = mean_outer_rb_fringe_u8(&before_rgb, w, h);
    let fringe_after = mean_outer_rb_fringe_u8(&after_rgb, w, h);
    let raw_reduction = 1.0 - (fringe_after / fringe_before);
    let excess_reduction =
        1.0 - ((fringe_after - fringe_clean).max(0.0) / (fringe_before - fringe_clean).max(1.0e-5));
    assert!(
        raw_reduction >= 0.85 && excess_reduction >= 0.85,
        "Expected >= 85% fringe reduction at sanitized 0.20: clean={fringe_clean:.3}, before={fringe_before:.3}, after={fringe_after:.3}, raw={:.1}%, excess={:.1}%",
        raw_reduction * 100.0,
        excess_reduction * 100.0
    );
}

fn mean_horizontal_step_gradient_u8(rgb: &[u8], width: u32, height: u32) -> f32 {
    let mid_x = (width / 2) as usize;
    let w = width as usize;
    let mut sum = 0.0_f32;
    let mut count = 0_u16;
    for y in 4..(height.saturating_sub(4) as usize) {
        let left_g = f32::from(rgb[(y * w + (mid_x - 1)) * 3 + 1]);
        let right_g = f32::from(rgb[(y * w + mid_x) * 3 + 1]);
        sum += (right_g - left_g).abs();
        count = count.saturating_add(1);
    }
    sum / f32::from(count.max(1))
}

fn dev_dng_preview_rgb(dng_bytes: Vec<u8>, recipe: FilmRecipe) -> Vec<u8> {
    let res = develop_dng_bytes_with_format(
        dng_bytes,
        recipe,
        None,
        PhotoDeliveryFormat::Jpeg,
        LIVE_PREVIEW_GRADED_ONLY_QUALITY,
    )
    .expect("DNG live preview");
    decode_upright_rgb_from_encoded_bytes(&res.preview_bmp_bytes)
        .expect("decode preview bmp")
        .pixels
}

fn dev_dng_q100_jpeg_rgb(dng_bytes: Vec<u8>, recipe: FilmRecipe) -> Vec<u8> {
    let res = develop_dng_bytes_with_format(
        dng_bytes,
        recipe,
        None,
        PhotoDeliveryFormat::Jpeg,
        LOSSLESS_ENCODE_QUALITY,
    )
    .expect("DNG 4:4:4 q100 JPEG export");
    decode_upright_rgb_from_encoded_bytes(&res.jpeg_bytes)
        .expect("decode q100 JPEG")
        .pixels
}

#[expect(
    clippy::cast_precision_loss,
    reason = "synthetic test dimensions fit losslessly in f32"
)]
fn build_blurred_step_cfa_u16(width: u32, height: u32) -> Vec<u16> {
    let mut out = vec![0_u16; (width * height) as usize];
    for y in 0..height {
        for x in 0..width {
            let t = (((x as f32) - 31.5) / 1.15).tanh();
            out[(y * width + x) as usize] = quantize_unit_u16(0.46 + 0.34 * t);
        }
    }
    out
}

#[test]
fn d4a_darkroom_dng_preview_refreshes_cache_for_capture_sharpening_and_auto_ca() {
    let _lock = GLOBAL_ENGINE_STATE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _reset_guard = CustomLutClearGuard;

    let (sw, sh) = (64_u32, 48_u32);
    let blur_step_u16 = build_blurred_step_cfa_u16(sw, sh);
    let step_cfa_dng = build_synthetic_dng(&SyntheticDngSpec::cfa(sw, sh, &blur_step_u16));
    let r_sharp_0 = FilmRecipe {
        capture_sharpening: 0.0,
        ..neutral_test_recipe()
    };
    let r_sharp_1 = FilmRecipe {
        capture_sharpening: 1.0,
        ..neutral_test_recipe()
    };
    let rgb_prev_0 = dev_dng_preview_rgb(step_cfa_dng.clone(), r_sharp_0);
    let rgb_prev_1 = dev_dng_preview_rgb(Vec::new(), r_sharp_1.clone());
    let rgb_prev_1_fresh = dev_dng_preview_rgb(step_cfa_dng, r_sharp_1);
    assert_eq!(rgb_prev_1, rgb_prev_1_fresh);
    let grad_0 = mean_horizontal_step_gradient_u8(&rgb_prev_0, sw, sh);
    let grad_1 = mean_horizontal_step_gradient_u8(&rgb_prev_1, sw, sh);
    assert!(grad_1 > grad_0 + 2.5);

    let (cw, ch) = (192_u32, 144_u32);
    let (_clean, aberrated_u16) = synthesize_smooth_ca_bayer_u16(cw, ch, 3.4, -3.0);
    let ca_dng = build_synthetic_dng(&SyntheticDngSpec::cfa(cw, ch, &aberrated_u16));
    let ca_off_recipe = FilmRecipe {
        lens_correction: filmic_engine::recipe::LensCorrectionMode::Off,
        ..neutral_test_recipe()
    };
    let rgb_ca_0 = dev_dng_preview_rgb(ca_dng.clone(), ca_off_recipe);
    let ca_max_recipe = FilmRecipe {
        chromatic_aberration_amount: CHROMATIC_ABERRATION_MAX,
        ..neutral_test_recipe()
    };
    let rgb_ca_prev = dev_dng_preview_rgb(Vec::new(), ca_max_recipe.clone());
    let lossless_ca_exp =
        develop_raw_or_fallback(&ca_dng, &ca_max_recipe, None, OutputGeometry::Stored)
            .expect("lossless export CA=0.20")
            .graded
            .pixels;
    let rgb_ca_exp = dev_dng_q100_jpeg_rgb(ca_dng, ca_max_recipe);
    assert!(
        mean_outer_rb_fringe_u8(&rgb_ca_prev, cw, ch)
            < mean_outer_rb_fringe_u8(&rgb_ca_0, cw, ch) * 0.15
    );
    assert_eq!(max_u8_diff(&rgb_ca_prev, &lossless_ca_exp), 0);
    assert!(max_u8_diff(&rgb_ca_prev, &rgb_ca_exp) <= 3);
}

#[test]
#[expect(
    clippy::cast_precision_loss,
    reason = "synthetic test dimensions fit losslessly in f32"
)]
fn d4b_darkroom_dng_preview_applies_linear_raw_sharpening_and_lens_opcodes() {
    let _lock = GLOBAL_ENGINE_STATE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _reset_guard = CustomLutClearGuard;

    let (sw, sh) = (64_u32, 48_u32);
    let blur_step_u16 = build_blurred_step_cfa_u16(sw, sh);
    let mut lr_step_u16 = Vec::with_capacity((sw * sh) as usize * 3);
    for &g in &blur_step_u16 {
        lr_step_u16.extend_from_slice(&[g, g, g]);
    }
    let lr_step_dng = build_synthetic_dng(&SyntheticDngSpec {
        width: sw,
        height: sh,
        samples_per_pixel: 3,
        photometric: DNG_PHOTOMETRIC_LINEAR_RAW,
        white_level: 65_535,
        baseline_exposure_ev_bp: None,
        opcode_3: None,
        samples_u16: &lr_step_u16,
    });
    let lr_rgb_0 = dev_dng_preview_rgb(lr_step_dng, neutral_test_recipe());
    let r_sharp_1 = FilmRecipe {
        capture_sharpening: 1.0,
        ..neutral_test_recipe()
    };
    let lr_rgb_1 = dev_dng_preview_rgb(Vec::new(), r_sharp_1);
    assert!(
        mean_horizontal_step_gradient_u8(&lr_rgb_1, sw, sh)
            > mean_horizontal_step_gradient_u8(&lr_rgb_0, sw, sh) + 2.5
    );

    let vig_op = DngFixVignetteRadialOpcode {
        coeffs: [0.45, 0.0, 0.0, 0.0, 0.0],
        optical_center: (0.5, 0.5),
    };
    let warp_op =
        DngWarpRectilinearOpcode::single_plane([1.08, -0.08, 0.0, 0.0, 0.0, 0.0], (0.5, 0.5));
    let op3_blob = encode_dng_opcode_list_stream(&[
        vig_op.encode_opcode_bytes(0),
        warp_op.encode_opcode_bytes(0),
    ]);
    let mut vig_cfa_u16 = vec![0_u16; (sw * sh) as usize];
    let (cx, cy) = (0.5 * (sw as f32) - 0.5, 0.5 * (sh as f32) - 0.5);
    let r_max2 = cx * cx + cy * cy;
    for y in 0..sh {
        for x in 0..sw {
            let r2 = ((x as f32) - cx).powi(2) + ((y as f32) - cy).powi(2);
            let falloff = 1.0 / (1.0 + 0.45 * (r2 / r_max2));
            vig_cfa_u16[(y * sw + x) as usize] = quantize_unit_u16(0.45 * falloff);
        }
    }
    let opcode_dng = build_synthetic_dng(&SyntheticDngSpec {
        opcode_3: Some(&op3_blob),
        ..SyntheticDngSpec::cfa(sw, sh, &vig_cfa_u16)
    });
    let op_prev_rgb = dev_dng_preview_rgb(opcode_dng.clone(), neutral_test_recipe());
    let op_lossless_exp = develop_raw_or_fallback(
        &opcode_dng,
        &neutral_test_recipe(),
        None,
        OutputGeometry::Stored,
    )
    .expect("opcode lossless export")
    .graded
    .pixels;
    let op_exp_rgb = dev_dng_q100_jpeg_rgb(opcode_dng, neutral_test_recipe());
    assert_eq!(max_u8_diff(&op_prev_rgb, &op_lossless_exp), 0);
    assert!(max_u8_diff(&op_prev_rgb, &op_exp_rgb) <= 3);
}
