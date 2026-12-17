//! Track S54.1 adversarial blocker remediation E2E regression suite (`B1`–`B5`):
//! - `B1`: Wide-gamut `Display P3` photo import preserved end-to-end across Darkroom live preview
//!   (`quality <= 1` + `&[]` cache scrub), Darkroom export (`JPEG`/`WebP`), `load_capture`
//!   (`develop_capture_file_with_delivery`), `cli::io`, and `pipeline::batch`.
//! - `B2`: Primary camera capture (`load_capture` / `develop_capture_file_with_delivery`) &
//!   homogeneous multi-exposure (`composite_and_develop_multi_exposure_dng_files`) route Bayer
//!   DNGs through `decode_dng_mosaic` (preserving `NoiseProfile`, 4-phase `f32` `BlackLevel`,
//!   `ActiveArea`, `OpcodeList3`, and `> 1.0` highlights) and support `cpp == 3` `LinearRaw` DNGs.
//! - `B3`: `decode_dng_mosaic` & `normalized_mosaic` keep `mosaic.samples` linear (never baking
//!   `cam_to_srgb`, `0.80` shoulder, or sRGB gamma), `write_negative_dng` preserves linear scene
//!   calibration tags, and `composite_raw_mosaics` composites in unbounded scene-linear space.
//! - `B4`: Interactive Darkroom DNG preview (`develop_dng_bytes_with_format` at `quality <= 1`)
//!   grades cached `SceneLinearRec2020` with `is_raw = 1`, matching full export (`quality = 98`).
//! - `B5`: 4-phase `row_pitch = 2, col_pitch = 2` `OpcodeList2` `GainMap` (`g_R != g_G != g_B`)
//!   GPU `.tmpl.wgsl` (Mesa Lavapipe) vs `wide::f32x8` SIMD parity within `<= 1e-4`.

use std::{io::Write, path::PathBuf};

use filmic_engine::{
    api::{
        capture::{
            CaptureDeliveryOptions, CaptureTier, MultiExposureDevelopDngFilesRequest,
            composite_and_develop_multi_exposure_dng_files, develop_capture_file_with_delivery,
            merge_and_develop_burst_dng_files,
        },
        develop_dng_bytes_with_format, develop_encoded_image_bytes_with_format,
        inspect_raw_dng_bytes,
    },
    capture::{
        develop::{OutputGeometry, develop_mosaic},
        finishing::{AspectFrame, CaptureFinishing, FramingSpec, OutputResolution},
        image_ops::detect_embedded_display_p3_profile,
        transform::TiffOrientation,
    },
    cli::io::{load_input, process_gpu_rgb},
    color_science::{
        DISPLAY_P3_ICC_PROFILE, PhotoDeliveryFormat, PhotoMetadataPayloads, Rgb8Image,
        encode_rgb8_jpeg, iec_61966_2_1_eotf, linear_display_p3_to_rec2020, linear_rec2020_to_srgb,
    },
    constants::{DNG_PHOTOMETRIC_CFA, DNG_PHOTOMETRIC_LINEAR_RAW, RGB_CHANNELS, U8_MAX_F32},
    gpu_compute_kernels::FilmicComputePipeline,
    pipeline::{
        batch::{BatchConfig, BatchItemReport, execute_batch},
        cfa::BayerCfa,
        dng_opcode::parse_dng_opcode_list_gain_maps,
        grading::shared_compute_device,
        multi_exposure::{
            BorderCoveragePolicy, EvCompensationMode, MultiExposureBlendMode, MultiExposureConfig,
            RegistrationMode, composite_raw_mosaics,
        },
        negative::{decode_dng_mosaic, decode_raw_image, normalized_mosaic},
        raw::{BayerPrepareHlreconConfig, cpu_prepare_and_hlrecon_bayer},
    },
    recipe::FilmRecipe,
};
use flate2::{Compression, write::ZlibEncoder};

const U16_FULL_SCALE: f32 = 65_535.0;
const EXPORT_QUALITY: u8 = 98;
const LIVE_PREVIEW_WITH_THUMB_QUALITY: u8 = 0;
const LIVE_PREVIEW_GRADED_ONLY_QUALITY: u8 = 1;
const DNG_OPCODE_GAIN_MAP: u32 = 9;
const DNG_OPCODE_VERSION: u32 = 0x0103_0000;
const RATIONAL_SCALE_DENOM: u32 = 10_000;
const ILLUM_STD_A_CODE: u16 = 17;
const ILLUM_D65_CODE: u16 = 21;
const FLOAT_PARITY_TOLERANCE: f32 = 1.0e-4;

const STD_A_COLOR_MATRIX_BP: [[i32; 3]; 3] = [
    [13_020, -6_210, -1_180],
    [-3_520, 11_680, 2_080],
    [-490, 1_540, 6_180],
];

const D65_COLOR_MATRIX_BP: [[i32; 3]; 3] = [
    [11_240, -4_810, -920],
    [-3_110, 11_320, 2_010],
    [-380, 1_320, 5_490],
];

struct SyntheticDngSpec<'a> {
    width: u32,
    height: u32,
    samples_per_pixel: u16,
    photometric: u32,
    compression: u16,
    predictor: u16,
    black_levels: &'a [(u32, u32)],
    white_levels: &'a [u32],
    active_area: Option<[u32; 4]>,
    as_shot_neutral_bp: [u32; 3],
    cm1_bp: Option<[[i32; 3]; 3]>,
    cm2_bp: Option<[[i32; 3]; 3]>,
    illum_pair: (u16, u16),
    noise_profile: Option<(f64, f64)>,
    opcode_2: Option<&'a [u8]>,
    opcode_3: Option<&'a [u8]>,
    samples_u16: &'a [u16],
}

impl<'a> SyntheticDngSpec<'a> {
    fn cfa_base(width: u32, height: u32, samples_u16: &'a [u16]) -> Self {
        Self {
            width,
            height,
            samples_per_pixel: 1,
            photometric: DNG_PHOTOMETRIC_CFA,
            compression: 1,
            predictor: 1,
            black_levels: &[(0, 1)],
            white_levels: &[65_535],
            active_area: None,
            as_shot_neutral_bp: [10_000, 10_000, 10_000],
            cm1_bp: Some(STD_A_COLOR_MATRIX_BP),
            cm2_bp: Some(D65_COLOR_MATRIX_BP),
            illum_pair: (ILLUM_STD_A_CODE, ILLUM_D65_CODE),
            noise_profile: None,
            opcode_2: None,
            opcode_3: None,
            samples_u16,
        }
    }
}

struct GainMapEntrySpec<'a> {
    rect: [u32; 4],
    pitch: (u32, u32),
    points: (u32, u32),
    spacing: (f64, f64),
    origin: (f64, f64),
    gains: &'a [f32],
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

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded f32 fits in u16"
)]
fn quantize_unit_u16(val: f32) -> u16 {
    (val.clamp(0.0, 1.0) * U16_FULL_SCALE).round() as u16
}

fn build_multi_gain_map_opcode_blob(entries: &[GainMapEntrySpec<'_>]) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&u32::try_from(entries.len()).unwrap().to_be_bytes());
    for spec in entries {
        let param_len = 76_u32 + u32::try_from(spec.gains.len() * 4).unwrap();
        for w in [
            DNG_OPCODE_GAIN_MAP,
            DNG_OPCODE_VERSION,
            0,
            param_len,
            spec.rect[0],
            spec.rect[1],
            spec.rect[2],
            spec.rect[3],
            0,
            1,
            spec.pitch.0,
            spec.pitch.1,
            spec.points.0,
            spec.points.1,
        ] {
            buf.extend_from_slice(&w.to_be_bytes());
        }
        for c in [spec.spacing.0, spec.spacing.1, spec.origin.0, spec.origin.1] {
            buf.extend_from_slice(&c.to_be_bytes());
        }
        buf.extend_from_slice(&1_u32.to_be_bytes());
        for &g in spec.gains {
            buf.extend_from_slice(&g.to_bits().to_be_bytes());
        }
    }
    buf
}

fn encode_srational_mat3_bp(mat_bp: &[[i32; 3]; 3]) -> Vec<u8> {
    mat_bp
        .iter()
        .flatten()
        .flat_map(|&num| [num.to_le_bytes(), 10_000_i32.to_le_bytes()].concat())
        .collect()
}

fn pack_strip_bytes_for_dng(spec: &SyntheticDngSpec<'_>) -> Vec<u8> {
    let cpp = usize::from(spec.samples_per_pixel);
    let row_len = (spec.width as usize) * cpp;
    let mut words = spec.samples_u16.to_vec();
    if spec.predictor == 2 && row_len > cpp {
        for row in words.chunks_exact_mut(row_len) {
            for idx in (cpp..row_len).rev() {
                row[idx] = row[idx].wrapping_sub(row[idx - cpp]);
            }
        }
    }
    let raw_bytes: Vec<u8> = words.into_iter().flat_map(u16::to_le_bytes).collect();
    if spec.compression == 8 {
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(&raw_bytes).expect("zlib write");
        enc.finish().expect("zlib finish")
    } else {
        raw_bytes
    }
}

fn collect_dng_ifd_entries(
    spec: &SyntheticDngSpec<'_>,
    strip_len: usize,
) -> Vec<(u16, u16, u32, Vec<u8>)> {
    let mut entries: Vec<(u16, u16, u32, Vec<u8>)> = Vec::new();
    let u32_e = |t: u16, v: u32| (t, 4_u16, 1_u32, v.to_le_bytes().to_vec());
    let u16_e = |t: u16, vs: &[u16]| {
        let b: Vec<u8> = vs.iter().flat_map(|v| v.to_le_bytes()).collect();
        (t, 3_u16, u32::try_from(vs.len()).unwrap(), b)
    };
    entries.extend([
        u32_e(0x00FE, 0),
        u32_e(0x0100, spec.width),
        u32_e(0x0101, spec.height),
        u16_e(0x0102, &vec![16_u16; usize::from(spec.samples_per_pixel)]),
        u16_e(0x0103, &[spec.compression]),
        u16_e(0x0106, &[u16::try_from(spec.photometric).unwrap()]),
        (0x010F, 2, 7, b"Filmic\0".to_vec()),
        (0x0110, 2, 10, b"FilmicPro\0".to_vec()),
        u32_e(0x0111, 0),
        u16_e(0x0115, &[spec.samples_per_pixel]),
        u32_e(0x0116, spec.height),
        u32_e(0x0117, u32::try_from(strip_len).unwrap()),
        u16_e(0x011C, &[1]),
        u16_e(0x013D, &[spec.predictor]),
        (0xC612, 1, 4, vec![1, 4, 0, 0]),
    ]);
    if spec.photometric == DNG_PHOTOMETRIC_CFA {
        entries.extend([u16_e(0x828D, &[2, 2]), (0x828E, 1, 4, vec![0, 1, 1, 2])]);
    }
    if spec.black_levels.len() == 4 {
        entries.push(u16_e(0xC619, &[2, 2]));
    }
    let bl: Vec<u8> = spec
        .black_levels
        .iter()
        .flat_map(|&(n, d)| [n.to_le_bytes(), d.to_le_bytes()].concat())
        .collect();
    entries.push((
        0xC61A,
        5,
        u32::try_from(spec.black_levels.len()).unwrap(),
        bl,
    ));
    let wl: Vec<u8> = spec
        .white_levels
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .collect();
    entries.push((
        0xC61D,
        4,
        u32::try_from(spec.white_levels.len()).unwrap(),
        wl,
    ));
    if let Some(cm1) = spec.cm1_bp {
        entries.push((0xC621, 10, 9, encode_srational_mat3_bp(&cm1)));
    }
    if let Some(cm2) = spec.cm2_bp {
        entries.push((0xC622, 10, 9, encode_srational_mat3_bp(&cm2)));
    }
    let asn: Vec<u8> = spec
        .as_shot_neutral_bp
        .iter()
        .flat_map(|&n| [n.to_le_bytes(), RATIONAL_SCALE_DENOM.to_le_bytes()].concat())
        .collect();
    entries.extend([
        (0xC628, 5, 3, asn),
        u16_e(0xC65A, &[spec.illum_pair.0]),
        u16_e(0xC65B, &[spec.illum_pair.1]),
    ]);
    if let Some(aa) = spec.active_area {
        entries.push((
            0xC68D,
            4,
            4,
            aa.iter().flat_map(|v| v.to_le_bytes()).collect(),
        ));
    }
    for (tag, opt_blob) in [(0xC741_u16, spec.opcode_2), (0xC74E_u16, spec.opcode_3)] {
        if let Some(blob) = opt_blob {
            entries.push((tag, 7, u32::try_from(blob.len()).unwrap(), blob.to_vec()));
        }
    }
    if let Some((np_a, np_b)) = spec.noise_profile {
        entries.push((
            0xC761,
            12,
            2,
            [np_a.to_le_bytes(), np_b.to_le_bytes()].concat(),
        ));
    }
    entries.sort_by_key(|e| e.0);
    entries
}

fn build_synthetic_dng(spec: &SyntheticDngSpec<'_>) -> Vec<u8> {
    let strip_bytes = pack_strip_bytes_for_dng(spec);
    let entries = collect_dng_ifd_entries(spec, strip_bytes.len());
    let entry_count = u16::try_from(entries.len()).unwrap();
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
            let off = u32::try_from(payload_base + payload.len()).unwrap();
            payload.extend_from_slice(&data);
            raw_entries.push((tag, ty, count, off.to_le_bytes()));
        }
    }
    while !payload.len().is_multiple_of(4) {
        payload.push(0);
    }
    let strip_off = u32::try_from(payload_base + payload.len()).unwrap();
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

fn neutral_raw_recipe() -> FilmRecipe {
    FilmRecipe {
        smart_awb: false,
        smart_exposure: false,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default().for_raw_input()
    }
}

fn default_native_finishing() -> CaptureFinishing {
    CaptureFinishing {
        framing: FramingSpec {
            crop_factor: 1.0,
            aspect: AspectFrame::Native,
        },
        orientation: TiffOrientation::TopLeft,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: None,
    }
}

fn p3_rgb8_to_linear_srgb(px: [u8; 3]) -> [f32; 3] {
    let lin_p3 = px.map(|b| iec_61966_2_1_eotf(f32::from(b) / U8_MAX_F32));
    linear_rec2020_to_srgb(linear_display_p3_to_rec2020(lin_p3))
}

fn build_highlight_wedge_dng() -> Vec<u8> {
    const WB: [f32; 3] = [2.25, 1.00, 1.65];
    const BANDS: [f32; 3] = [0.75, 1.45, 2.15];
    let (w, h) = (48_usize, 32_usize);
    let mut samples = vec![0_u16; w * h];
    for y in 0..h {
        for x in 0..w {
            let wb_ch = match (y & 1, x & 1) {
                (0, 0) => WB[0],
                (1, 1) => WB[2],
                _ => WB[1],
            };
            samples[y * w + x] = quantize_unit_u16(BANDS[(x * 3) / w] / wb_ch);
        }
    }
    build_synthetic_dng(&SyntheticDngSpec {
        as_shot_neutral_bp: [4_444, 10_000, 6_061],
        noise_profile: Some((3.6e-3, 1.2e-4)),
        ..SyntheticDngSpec::cfa_base(48, 32, &samples)
    })
}

fn pstr(path: &std::path::Path) -> String {
    path.to_string_lossy().into_owned()
}

fn decode_rgb_bytes(encoded: &[u8]) -> Vec<u8> {
    image::load_from_memory(encoded)
        .expect("decode image")
        .to_rgb8()
        .into_raw()
}

fn avg_me_config() -> MultiExposureConfig {
    MultiExposureConfig {
        blend_mode: MultiExposureBlendMode::Average,
        ev_compensation: EvCompensationMode::None,
        registration: RegistrationMode::None,
        border_policy: BorderCoveragePolicy::NormalizeByCoverage,
    }
}

fn sample_band_lumas(rgb: &[u8], w: usize, h: usize) -> [f32; 3] {
    std::array::from_fn(|bx| {
        let off = ((h / 2) * w + bx * (w / 3) + (w / 6)) * RGB_CHANNELS;
        (f32::from(rgb[off]) + f32::from(rgb[off + 1]) + f32::from(rgb[off + 2])) / 3.0
    })
}

fn build_display_p3_test_jpeg_and_recipe() -> (Vec<u8>, FilmRecipe) {
    let (w, h) = (24_u32, 16_u32);
    let mut p3_pixels = Vec::with_capacity((w * h) as usize * RGB_CHANNELS);
    for _y in 0..h {
        for x in 0..w {
            p3_pixels.extend_from_slice(if x < w / 2 {
                &[0_u8, 232, 108]
            } else {
                &[255_u8, 0, 12]
            });
        }
    }
    assert!(p3_rgb8_to_linear_srgb([0, 232, 108])[0] < -0.05);
    assert!(p3_rgb8_to_linear_srgb([255, 0, 12])[0] > 1.15);
    let p3_jpeg = encode_rgb8_jpeg(
        Rgb8Image {
            pixels: &p3_pixels,
            width: w,
            height: h,
        },
        100,
        &PhotoMetadataPayloads {
            icc_profile: Some(DISPLAY_P3_ICC_PROFILE),
            ..PhotoMetadataPayloads::default()
        },
    )
    .expect("encode Display P3 JPEG");
    let p3_recipe = FilmRecipe {
        color_space: filmic_engine::color_science::OutputColorSpace::DisplayP3,
        smart_awb: false,
        smart_exposure: false,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default().for_rgb_input()
    };
    (p3_jpeg, p3_recipe)
}

fn assert_p3_wide_gamut_preserved(rgb: &[u8], label: &str) {
    let (left_off, right_off) = ((8 * 24 + 4) * RGB_CHANNELS, (8 * 24 + 18) * RGB_CHANNELS);
    let emerald = p3_rgb8_to_linear_srgb([rgb[left_off], rgb[left_off + 1], rgb[left_off + 2]]);
    let crimson = p3_rgb8_to_linear_srgb([rgb[right_off], rgb[right_off + 1], rgb[right_off + 2]]);
    assert!(
        emerald[0] < -0.02 && crimson[0] > 1.05 && crimson[1] < -0.01,
        "{label} must preserve Display P3 emerald ({:.4}) and crimson ({:.4}, {:.4})",
        emerald[0],
        crimson[0],
        crimson[1]
    );
}

#[test]
fn b1a_darkroom_preview_and_export_preserve_display_p3_wide_gamut() {
    let (p3_jpeg, p3_recipe) = build_display_p3_test_jpeg_and_recipe();
    for src in [p3_jpeg.clone(), Vec::new()] {
        let live = develop_encoded_image_bytes_with_format(
            src,
            p3_recipe.clone(),
            None,
            PhotoDeliveryFormat::Jpeg,
            LIVE_PREVIEW_GRADED_ONLY_QUALITY,
        )
        .unwrap();
        assert_p3_wide_gamut_preserved(
            &decode_rgb_bytes(&live.preview_bmp_bytes),
            "Darkroom preview",
        );
    }
    for fmt in [PhotoDeliveryFormat::Jpeg, PhotoDeliveryFormat::Webp] {
        let exported = develop_encoded_image_bytes_with_format(
            p3_jpeg.clone(),
            p3_recipe.clone(),
            None,
            fmt,
            EXPORT_QUALITY,
        )
        .unwrap();
        assert!(detect_embedded_display_p3_profile(&exported.jpeg_bytes).is_some());
        assert_p3_wide_gamut_preserved(&decode_rgb_bytes(&exported.jpeg_bytes), "Darkroom export");
    }
}

#[test]
fn b1b_load_capture_cli_and_batch_preserve_display_p3_wide_gamut() {
    let (p3_jpeg, p3_recipe) = build_display_p3_test_jpeg_and_recipe();
    let tmp = TempTestDir::new("b1_p3");
    let (src_path, cap_out, batch_dir) = (
        tmp.path.join("in_p3.jpg"),
        tmp.path.join("cap_out.jpg"),
        tmp.path.join("batch_out"),
    );
    std::fs::write(&src_path, &p3_jpeg).unwrap();

    let delivered = develop_capture_file_with_delivery(
        pstr(&src_path),
        pstr(&cap_out),
        p3_recipe.clone(),
        None,
        default_native_finishing(),
        CaptureDeliveryOptions::jpeg(EXPORT_QUALITY),
    )
    .unwrap();
    assert_eq!(delivered.developed.tier, CaptureTier::HardwareJpeg);
    let cap_bytes = std::fs::read(&cap_out).unwrap();
    assert!(detect_embedded_display_p3_profile(&cap_bytes).is_some());
    assert_p3_wide_gamut_preserved(&decode_rgb_bytes(&cap_bytes), "load_capture P3");

    let cli_graded = process_gpu_rgb(load_input(&src_path).unwrap(), &p3_recipe).unwrap();
    assert_p3_wide_gamut_preserved(&cli_graded.pixels, "cli::io::process_gpu_rgb P3");

    let batch_report = execute_batch::<fn(&BatchItemReport, usize, usize)>(
        &BatchConfig {
            input_paths: vec![src_path],
            output_dir: batch_dir.clone(),
            recipe: p3_recipe,
            quality: EXPORT_QUALITY,
            overwrite: true,
            threads: Some(2),
        },
        None,
    )
    .unwrap();
    assert_eq!(batch_report.succeeded, 1);
    let batch_bytes = std::fs::read(batch_dir.join("in_p3.jpg")).unwrap();
    assert!(detect_embedded_display_p3_profile(&batch_bytes).is_some());
    assert_p3_wide_gamut_preserved(&decode_rgb_bytes(&batch_bytes), "batch worker P3");
}

#[test]
fn b2a_load_capture_and_multi_exposure_route_through_decode_dng_mosaic() {
    let (full_w, full_h, act_w, act_h) = (56_u32, 36_u32, 48_usize, 32_usize);
    let phase_blacks_q4: [(u32, u32); 4] = [(1603, 4), (1681, 4), (1922, 4), (1640, 4)];
    let phase_blacks_u16: [u16; 4] = [401, 420, 481, 410];
    let (bands, wb) = ([0.60_f32, 1.15, 1.70], [2.10_f32, 1.00, 1.60]);

    let mut raw_samples = vec![12_345_u16; (full_w * full_h) as usize];
    for ay in 0..act_h {
        for ax in 0..act_w {
            let slot = ((ay & 1) << 1) | (ax & 1);
            let wb_ch = match (ay & 1, ax & 1) {
                (0, 0) => wb[0],
                (1, 1) => wb[2],
                _ => wb[1],
            };
            let span = U16_FULL_SCALE - f32::from(phase_blacks_u16[slot]);
            let level = (bands[(ax * 3) / act_w] / wb_ch).clamp(0.0, 1.0);
            raw_samples[(ay + 2) * (full_w as usize) + (ax + 4)] =
                phase_blacks_u16[slot] + quantize_unit_u16((level * span) / U16_FULL_SCALE);
        }
    }
    let op3_blob = build_multi_gain_map_opcode_blob(&[GainMapEntrySpec {
        rect: [0, 0, 32, 48],
        pitch: (1, 1),
        points: (2, 2),
        spacing: (1.0, 1.0),
        origin: (0.0, 0.0),
        gains: &[1.35, 1.35, 1.35, 1.35],
    }]);
    let cfa_dng = build_synthetic_dng(&SyntheticDngSpec {
        compression: 8,
        predictor: 2,
        black_levels: &phase_blacks_q4,
        white_levels: &[65_535; 4],
        active_area: Some([2, 4, 34, 52]),
        as_shot_neutral_bp: [4_762, 10_000, 6_250],
        noise_profile: Some((4.2e-3, 1.5e-4)),
        opcode_3: Some(&op3_blob),
        ..SyntheticDngSpec::cfa_base(full_w, full_h, &raw_samples)
    });
    let decoded_noise = decode_dng_mosaic(&cfa_dng).unwrap().dng_noise.unwrap();
    assert!((decoded_noise.noise_a - 4.2e-3).abs() <= 1e-6);

    let tmp = TempTestDir::new("b2a_cfa");
    let (cfa_path, cfa_jpg, me_jpg) = (
        tmp.path.join("cam_cfa.dng"),
        tmp.path.join("cam_cfa.jpg"),
        tmp.path.join("me_cfa.jpg"),
    );
    std::fs::write(&cfa_path, &cfa_dng).unwrap();
    let pulled_recipe = FilmRecipe {
        exposure_compensation: -2.0,
        ..neutral_raw_recipe()
    };

    let cfa_delivered = develop_capture_file_with_delivery(
        pstr(&cfa_path),
        pstr(&cfa_jpg),
        pulled_recipe.clone(),
        None,
        default_native_finishing(),
        CaptureDeliveryOptions::jpeg(EXPORT_QUALITY),
    )
    .unwrap();
    assert_eq!(cfa_delivered.developed.tier, CaptureTier::Raw);
    // Inspecting the negative reports the same `ActiveArea` size the capture pipeline recorded.
    let inspected = inspect_raw_dng_bytes(cfa_dng.clone()).unwrap();
    assert_eq!(
        (inspected.width as usize, inspected.height as usize),
        (act_w, act_h)
    );
    let recorded = cfa_delivered
        .developed
        .manifest
        .raw_metadata
        .as_ref()
        .unwrap();
    assert_eq!(
        (recorded.width, recorded.height),
        (inspected.width, inspected.height)
    );
    let cfa_out_rgb = image::load_from_memory(&std::fs::read(&cfa_jpg).unwrap())
        .unwrap()
        .to_rgb8();
    assert_eq!((cfa_out_rgb.width(), cfa_out_rgb.height()), (48, 32));
    let [b0, b1, b2] = sample_band_lumas(cfa_out_rgb.as_raw(), act_w, act_h);
    assert!(b2 > b1 + 8.0 && b1 > b0 + 10.0);

    let me_res =
        composite_and_develop_multi_exposure_dng_files(MultiExposureDevelopDngFilesRequest {
            input_paths: vec![pstr(&cfa_path), pstr(&cfa_path)],
            output_jpeg_path: pstr(&me_jpg),
            output_dng_path: None,
            recipe: pulled_recipe,
            stock_id: None,
            finishing: default_native_finishing(),
            jpeg_quality: EXPORT_QUALITY,
            config: avg_me_config(),
        })
        .unwrap();
    let me_rgb = image::load_from_memory(&std::fs::read(&me_res.output_jpeg_path).unwrap())
        .unwrap()
        .to_rgb8();
    assert_eq!((me_rgb.width(), me_rgb.height()), (48, 32));
    let [m0, m1, m2] = sample_band_lumas(me_rgb.as_raw(), act_w, act_h);
    assert!(m2 > m1 + 8.0 && m1 > m0 + 10.0);
}

#[test]
fn b2b_load_capture_develops_cpp3_linear_raw_dng_end_to_end() {
    let (lr_w, lr_h) = (48_usize, 32_usize);
    let (bands, wb) = ([0.60_f32, 1.15, 1.70], [2.10_f32, 1.00, 1.60]);
    let mut lr_samples = Vec::with_capacity(lr_w * lr_h * 3);
    for _y in 0..lr_h {
        for x in 0..lr_w {
            let lin = bands[(x * 3) / lr_w];
            lr_samples.extend(wb.map(|w_ch| quantize_unit_u16(lin / w_ch)));
        }
    }
    let lr_dng = build_synthetic_dng(&SyntheticDngSpec {
        samples_per_pixel: 3,
        photometric: DNG_PHOTOMETRIC_LINEAR_RAW,
        compression: 8,
        predictor: 2,
        black_levels: &[(0, 1), (0, 1), (0, 1)],
        white_levels: &[65_535, 65_535, 65_535],
        as_shot_neutral_bp: [4_762, 10_000, 6_250],
        noise_profile: Some((2.0e-3, 8.0e-5)),
        ..SyntheticDngSpec::cfa_base(48, 32, &lr_samples)
    });
    let tmp = TempTestDir::new("b2b_proraw");
    let (lr_path, lr_jpg) = (tmp.path.join("proraw.dng"), tmp.path.join("proraw.jpg"));
    std::fs::write(&lr_path, &lr_dng).unwrap();
    let pulled = FilmRecipe {
        exposure_compensation: -2.0,
        ..neutral_raw_recipe()
    };
    let lr_delivered = develop_capture_file_with_delivery(
        pstr(&lr_path),
        pstr(&lr_jpg),
        pulled,
        None,
        default_native_finishing(),
        CaptureDeliveryOptions::jpeg(EXPORT_QUALITY),
    )
    .unwrap();
    assert_eq!(lr_delivered.developed.tier, CaptureTier::Raw);
    let cfa_str = lr_delivered
        .developed
        .manifest
        .raw_metadata
        .as_ref()
        .map(|m| m.cfa_pattern.as_str());
    assert_eq!(cfa_str, Some("LinearRaw"));
    let [lr0, lr1, lr2] = sample_band_lumas(
        &decode_rgb_bytes(&std::fs::read(&lr_jpg).unwrap()),
        lr_w,
        lr_h,
    );
    assert!(lr2 > lr1 + 8.0 && lr1 > lr0 + 10.0);
}

#[test]
fn b3_decode_dng_mosaic_keeps_linear_u16_samples_and_composite_raw_mosaics_preserves_scene_linear()
{
    let (w, h) = (16_usize, 16_usize);
    let mut cfa_u16 = vec![0_u16; w * h];
    for y in 0..h {
        for x in 0..w {
            let lin_ch = match (y & 1, x & 1) {
                (0, 0) => 0.40_f32,
                (1, 1) => 0.15_f32,
                _ => 0.25_f32,
            };
            cfa_u16[y * w + x] = quantize_unit_u16(lin_ch);
        }
    }
    let calibrated_mid_dng = build_synthetic_dng(&SyntheticDngSpec::cfa_base(16, 16, &cfa_u16));

    let mosaic = decode_dng_mosaic(&calibrated_mid_dng).unwrap();
    let norm_rawloader = normalized_mosaic(decode_raw_image(&calibrated_mid_dng).unwrap()).unwrap();
    for m in [&mosaic, &norm_rawloader] {
        assert!(m.scene_linear.is_some());
        let (r_s, g_s, b_s) = (
            m.samples[4 * w + 4],
            m.samples[4 * w + 5],
            m.samples[5 * w + 5],
        );
        assert!(
            r_s.abs_diff(quantize_unit_u16(0.40)) <= 2
                && g_s.abs_diff(quantize_unit_u16(0.25)) <= 2
                && b_s.abs_diff(quantize_unit_u16(0.15)) <= 2,
            "mosaic.samples must remain linear CFA without cam_to_srgb/sRGB OETF (R={r_s}, G={g_s}, B={b_s})"
        );
    }

    let wedge_dng = build_highlight_wedge_dng();
    let frames = [
        decode_dng_mosaic(&wedge_dng).unwrap(),
        decode_dng_mosaic(&wedge_dng).unwrap(),
    ];
    let composited = composite_raw_mosaics(&frames, &avg_me_config()).unwrap();
    assert!(composited.scene_linear.is_some());
    let pulled = FilmRecipe {
        exposure_compensation: -2.0,
        ..neutral_raw_recipe()
    };
    let dev_comp = develop_mosaic(&composited, &pulled, None, OutputGeometry::Stored).unwrap();
    let [c0, c1, c2] = sample_band_lumas(&dev_comp.graded.pixels, 48, 32);
    assert!(c2 > c1 + 10.0 && c1 > c0 + 14.0);

    let tmp = TempTestDir::new("b3_neg_dng");
    let (f0, f1, out_jpg, out_dng) = (
        tmp.path.join("f0.dng"),
        tmp.path.join("f1.dng"),
        tmp.path.join("merged.jpg"),
        tmp.path.join("merged_neg.dng"),
    );
    std::fs::write(&f0, &calibrated_mid_dng).unwrap();
    std::fs::write(&f1, &calibrated_mid_dng).unwrap();
    merge_and_develop_burst_dng_files(
        vec![pstr(&f0), pstr(&f1)],
        pstr(&out_jpg),
        Some(pstr(&out_dng)),
        neutral_raw_recipe(),
        None,
        default_native_finishing(),
        EXPORT_QUALITY,
    )
    .unwrap();
    let reopened = decode_dng_mosaic(&std::fs::read(&out_dng).unwrap()).unwrap();
    assert!(
        reopened
            .scene_linear
            .as_ref()
            .is_some_and(|sl| sl.calibration.has_camera_matrix)
    );
}

#[test]
fn b4_darkroom_live_preview_dng_grades_scene_linear_rec2020_matching_full_export() {
    let (wedge_dng, base) = (build_highlight_wedge_dng(), neutral_raw_recipe());
    let seeded = develop_dng_bytes_with_format(
        wedge_dng.clone(),
        base.clone(),
        None,
        PhotoDeliveryFormat::Jpeg,
        LIVE_PREVIEW_WITH_THUMB_QUALITY,
    )
    .unwrap();
    assert!(seeded.ungraded_bmp_bytes.starts_with(&[0xFF, 0xD8, 0xFF]));

    let cases = [
        FilmRecipe {
            exposure_compensation: -2.0,
            ..base.clone()
        },
        FilmRecipe {
            exposure_compensation: 1.0,
            ..base.clone()
        },
        FilmRecipe {
            exposure_compensation: -1.5,
            temperature: 7_100.0,
            tint: 16.0,
            color_space: filmic_engine::color_science::OutputColorSpace::DisplayP3,
            ..base
        },
    ];
    for (idx, rec) in cases.into_iter().enumerate() {
        let prev = develop_dng_bytes_with_format(
            Vec::new(),
            rec.clone(),
            None,
            PhotoDeliveryFormat::Jpeg,
            LIVE_PREVIEW_GRADED_ONLY_QUALITY,
        )
        .unwrap();
        let full = develop_dng_bytes_with_format(
            wedge_dng.clone(),
            rec,
            None,
            PhotoDeliveryFormat::Jpeg,
            EXPORT_QUALITY,
        )
        .unwrap();
        let prev_b = sample_band_lumas(&decode_rgb_bytes(&prev.preview_bmp_bytes), 48, 32);
        let full_b = sample_band_lumas(&decode_rgb_bytes(&full.jpeg_bytes), 48, 32);
        if idx == 0 {
            assert!(prev_b[2] > prev_b[1] + 10.0 && prev_b[1] > prev_b[0] + 14.0);
        }
        for b in 0..3 {
            assert!((prev_b[b] - full_b[b]).abs() <= 2.5);
        }
    }
}

#[test]
fn b5_four_phase_opcode_list2_gain_map_gpu_wgsl_matches_cpu_simd_within_1e4() {
    const DIM: usize = 32;
    let phase_gains: [[f32; 9]; 4] = [
        [2.10, 2.25, 2.15, 2.20, 2.35, 2.25, 2.15, 2.25, 2.18],
        [1.01, 1.03, 1.02, 1.02, 1.05, 1.03, 1.01, 1.03, 1.02],
        [1.03, 1.05, 1.04, 1.04, 1.07, 1.05, 1.03, 1.05, 1.04],
        [1.75, 1.88, 1.80, 1.82, 1.95, 1.86, 1.78, 1.85, 1.80],
    ];
    let entries: Vec<GainMapEntrySpec<'_>> = (0..4_u32)
        .map(|slot| GainMapEntrySpec {
            rect: [slot >> 1, slot & 1, 32, 32],
            pitch: (2, 2),
            points: (3, 3),
            spacing: (0.5, 0.5),
            origin: (0.0, 0.0),
            gains: &phase_gains[slot as usize],
        })
        .collect();
    let opcode_list_2 =
        parse_dng_opcode_list_gain_maps(&build_multi_gain_map_opcode_blob(&entries));
    assert_eq!(opcode_list_2.len(), 4);

    let mut samples = vec![0_u16; DIM * DIM];
    for y in 0..DIM {
        for x in 0..DIM {
            let core = (10..22).contains(&x) && (10..22).contains(&y);
            let (c_val, h_val) = match (y & 1, x & 1) {
                (0, 0) => (0.64, 0.48),
                (1, 1) => (0.62, 0.46),
                _ => (1.00, 0.78),
            };
            samples[y * DIM + x] = quantize_unit_u16(if core { c_val } else { h_val });
        }
    }

    let cfg = BayerPrepareHlreconConfig {
        width: DIM,
        height: DIM,
        cfa: BayerCfa::Rggb,
        phase_black_levels: [0.0; 4],
        phase_white_levels: [U16_FULL_SCALE; 4],
        wb_gains_rgb: [1.05, 1.00, 1.02],
        kappa_rgb: [1.0, 1.0, 1.0],
        opcode_list_2: &opcode_list_2,
        hot_pixel_filter: true,
        highlight_recon: true,
    };

    let cpu_cfa = cpu_prepare_and_hlrecon_bayer(&cfg, &samples);
    let (device, backend) = shared_compute_device().expect("Vulkan / Lavapipe compute device");
    let gpu_cfa = FilmicComputePipeline::new(device)
        .unwrap()
        .prepare_and_hlrecon_bayer(&cfg, &samples)
        .unwrap();
    let max_diff = gpu_cfa
        .iter()
        .zip(&cpu_cfa)
        .map(|(g, c)| (g - c).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff <= FLOAT_PARITY_TOLERANCE,
        "{backend} max_diff={max_diff:.6}"
    );
}
