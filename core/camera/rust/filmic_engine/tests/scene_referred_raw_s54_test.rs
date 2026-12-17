//! Track S54.1 comprehensive verification & GPU/SIMD parity suite:
//! 1. True `+2.0 EV` highlight recovery on calibrated DNGs (`exposure_compensation = -2.0`),
//!    `0.18` middle-grey anchor, and `2.0x` linear `+1 EV` radiance scaling (`is_raw = 1`).
//! 2. 3-pass cube-root Opposed Highlight Reconstruction on 1-channel-clipped warm sunset/skin
//!    (`G = 1.0, R = 0.80, B = 0.55`) CFA patches (zero chalk holes), 4-cardinal `+-2` hot-pixel
//!    impulse filter, and GPU `.tmpl.wgsl` vs `wide::f32x8` CPU parity via `shared_compute_device()`.
//! 3. Smooth $C^1$ `450 nm` LED achromatic-distance gamut compression (`d_c <= 0.815` exact
//!    identity, zero `< 0` hard-clamp kinks) + closed-form `Kirk 2019 CIE LMS 2006 Yrg`
//!    constant-luminance/constant-hue ray-plane gamut mapping + `Display P3` ICC embedding
//!    (JPEG `APP2` & WebP `VP8X ICCP`) + wide-gamut imported `Display P3` preservation.
//! 4. 4-phase rational `BlackLevel[4]` (`Gr != Gb`), signed `< 0.0` shadow noise preservation,
//!    `ActiveArea` crop, separated `OpcodeList1/2/3` (`MapOrigin`/`MapSpacing`), `cpp == 3`
//!    `LinearRaw` (`PhotometricInterpretation = 34892`), and `McCamy` mired + CIE `CAT16` adaptation.

use std::io::Write;

use filmic_engine::{
    api::{develop_dng_bytes, develop_dng_bytes_with_format},
    capture::{
        develop::{
            OutputGeometry, develop_imported_photo_bytes, develop_raw_or_fallback,
            encode_finished_photo,
        },
        exif_xmp::{PhotoEmbedMetadata, PhotoExifMetadata},
        image_ops::{
            DisplayP3TransferCurve, decode_display_p3_rgb8_to_linear_rec2020,
            detect_embedded_display_p3_profile,
        },
    },
    color_science::{
        DISPLAY_P3_ICC_PROFILE, OutputColorSpace, PhotoDeliveryFormat, PhotoMetadataPayloads,
        Rgb8Image, SRGB_ICC_PROFILE, compress_out_of_gamut_rec2020,
        compress_out_of_gamut_rec2020_in_place_simd, encode_rgb8_jpeg,
        gamut_map_and_encode_rec2020_yrg, gamut_map_linear_rec2020_yrg,
        gamut_map_rec2020_plane_to_rgb8_simd, iec_61966_2_1_eotf, iec_61966_2_1_oetf,
        linear_display_p3_to_rec2020, linear_rec2020_to_srgb, linear_srgb_to_rec2020,
        rec2020_to_yrg, ych_to_yrg, yrg_to_rec2020, yrg_to_ych,
    },
    constants::{
        DNG_PHOTOMETRIC_CFA, DNG_PHOTOMETRIC_LINEAR_RAW, GAMUT_COMPRESS_THRESHOLD, RGB_CHANNELS,
        U8_MAX_F32,
    },
    cpu_reference::{
        cpu_grade_display_rec2020_plane_owned_with_noise_reference,
        cpu_grade_scene_rec2020_plane_with_noise_reference,
    },
    gpu_compute_kernels::FilmicComputePipeline,
    pipeline::{
        cfa::BayerCfa,
        dng_opcode::{
            DngCalibrationInput, extract_dng_tiff_metadata, parse_dng_opcode_list_gain_maps,
            solve_dng_color_calibration, user_wb_cat16_rec2020_matrix,
        },
        grading::shared_compute_device,
        negative::{decode_dng_mosaic, try_decode_linear_raw_dng},
        raw::{BayerPrepareHlreconConfig, cpu_prepare_and_hlrecon_bayer},
    },
    recipe::FilmRecipe,
};
use flate2::{Compression, write::ZlibEncoder};

const U16_FULL_SCALE: f32 = 65_535.0;
const ARCHIVAL_QUALITY: u8 = 98;
const FLOAT_PARITY_TOLERANCE: f32 = 1.0e-4;
const YRG_ROUNDTRIP_TOLERANCE: f32 = 2.0e-5;
const YRG_HUE_TOLERANCE_DEG: f32 = 0.05;
const GPU_CPU_MAX_MEAN_LSB: f32 = 1.0;
const DNG_OPCODE_GAIN_MAP: u32 = 9;
const DNG_OPCODE_VERSION: u32 = 0x0103_0000;
const RATIONAL_SCALE_DENOM: u32 = 10_000;
const ILLUM_STD_A_CODE: u16 = 17;
const ILLUM_D65_CODE: u16 = 21;
const TEST_IMG_W: u32 = 48;
const TEST_IMG_H: u32 = 32;
const PATCH_DIM: usize = 32;
const MID_GREY_LINEAR: f32 = 0.18;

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

const STD_A_COLOR_MATRIX: [[f32; 3]; 3] = [
    [1.302_0, -0.621_0, -0.118_0],
    [-0.352_0, 1.168_0, 0.208_0],
    [-0.049_0, 0.154_0, 0.618_0],
];

const D65_COLOR_MATRIX: [[f32; 3]; 3] = [
    [1.124_0, -0.481_0, -0.092_0],
    [-0.311_0, 1.132_0, 0.201_0],
    [-0.038_0, 0.132_0, 0.549_0],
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
    opcode_1: Option<&'a [u8]>,
    opcode_2: Option<&'a [u8]>,
    opcode_3: Option<&'a [u8]>,
    samples_u16: &'a [u16],
}

struct GainMapBlobSpec<'a> {
    top: u32,
    left: u32,
    bottom: u32,
    right: u32,
    plane: u32,
    planes: u32,
    row_pitch: u32,
    col_pitch: u32,
    points_v: u32,
    points_h: u32,
    spacing_v: f64,
    spacing_h: f64,
    origin_v: f64,
    origin_h: f64,
    map_planes: u32,
    gains: &'a [f32],
}

fn quantize_unit_u16(val: f32) -> u16 {
    let clamped = val.clamp(0.0, 1.0);
    for step in 0..=u16::MAX {
        if f32::from(step) + 0.5 >= clamped * U16_FULL_SCALE {
            return step;
        }
    }
    u16::MAX
}

fn quantize_unit_u8(val: f32) -> u8 {
    let clamped = val.clamp(0.0, 1.0);
    for step in 0..=u8::MAX {
        if f32::from(step) + 0.5 >= clamped * U8_MAX_F32 {
            return step;
        }
    }
    u8::MAX
}

fn build_gain_map_opcode_blob(spec: &GainMapBlobSpec<'_>) -> Vec<u8> {
    let param_len = 76_u32 + u32::try_from(spec.gains.len() * 4).expect("gain len fits u32");
    let mut buf = Vec::with_capacity(20 + param_len as usize);
    for header_word in [1_u32, DNG_OPCODE_GAIN_MAP, DNG_OPCODE_VERSION, 0, param_len] {
        buf.extend_from_slice(&header_word.to_be_bytes());
    }
    for word in [
        spec.top,
        spec.left,
        spec.bottom,
        spec.right,
        spec.plane,
        spec.planes,
        spec.row_pitch,
        spec.col_pitch,
        spec.points_v,
        spec.points_h,
    ] {
        buf.extend_from_slice(&word.to_be_bytes());
    }
    for coord in [spec.spacing_v, spec.spacing_h, spec.origin_v, spec.origin_h] {
        buf.extend_from_slice(&coord.to_be_bytes());
    }
    buf.extend_from_slice(&spec.map_planes.to_be_bytes());
    for &g in spec.gains {
        buf.extend_from_slice(&g.to_bits().to_be_bytes());
    }
    buf
}

fn encode_srational_mat3_bp(mat_bp: &[[i32; 3]; 3]) -> Vec<u8> {
    let denom = 10_000_i32;
    mat_bp
        .iter()
        .flatten()
        .flat_map(|&num| [num.to_le_bytes(), denom.to_le_bytes()].concat())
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
        enc.write_all(&raw_bytes).expect("zlib compress strip");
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
    let push_u32 = |out: &mut Vec<_>, tag: u16, v: u32| {
        out.push((tag, 4, 1, v.to_le_bytes().to_vec()));
    };
    let push_u16 = |out: &mut Vec<_>, tag: u16, vals: &[u16]| {
        let bytes: Vec<u8> = vals.iter().flat_map(|v| v.to_le_bytes()).collect();
        out.push((tag, 3, u32::try_from(vals.len()).unwrap(), bytes));
    };

    push_u32(&mut entries, 0x00FE, 0);
    push_u32(&mut entries, 0x0100, spec.width);
    push_u32(&mut entries, 0x0101, spec.height);
    push_u16(
        &mut entries,
        0x0102,
        &vec![16_u16; usize::from(spec.samples_per_pixel)],
    );
    push_u16(&mut entries, 0x0103, &[spec.compression]);
    push_u16(
        &mut entries,
        0x0106,
        &[u16::try_from(spec.photometric).unwrap()],
    );
    entries.push((0x010F, 2, 7, b"Filmic\0".to_vec()));
    entries.push((0x0110, 2, 10, b"FilmicPro\0".to_vec()));
    push_u32(&mut entries, 0x0111, 0);
    push_u16(&mut entries, 0x0115, &[spec.samples_per_pixel]);
    push_u32(&mut entries, 0x0116, spec.height);
    push_u32(&mut entries, 0x0117, u32::try_from(strip_len).unwrap());
    push_u16(&mut entries, 0x011C, &[1]);
    push_u16(&mut entries, 0x013D, &[spec.predictor]);
    if spec.photometric == DNG_PHOTOMETRIC_CFA {
        push_u16(&mut entries, 0x828D, &[2, 2]);
        entries.push((0x828E, 1, 4, vec![0, 1, 1, 2]));
    }
    entries.push((0xC612, 1, 4, vec![1, 4, 0, 0]));

    let bl_bytes: Vec<u8> = spec
        .black_levels
        .iter()
        .flat_map(|&(n, d)| [n.to_le_bytes(), d.to_le_bytes()].concat())
        .collect();
    entries.push((
        0xC61A,
        5,
        u32::try_from(spec.black_levels.len()).unwrap(),
        bl_bytes,
    ));
    let wl_bytes: Vec<u8> = spec
        .white_levels
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .collect();
    entries.push((
        0xC61D,
        4,
        u32::try_from(spec.white_levels.len()).unwrap(),
        wl_bytes,
    ));
    if let Some(cm1) = spec.cm1_bp {
        entries.push((0xC621, 10, 9, encode_srational_mat3_bp(&cm1)));
    }
    if let Some(cm2) = spec.cm2_bp {
        entries.push((0xC622, 10, 9, encode_srational_mat3_bp(&cm2)));
    }
    let asn_bytes: Vec<u8> = spec
        .as_shot_neutral_bp
        .iter()
        .flat_map(|&num| [num.to_le_bytes(), RATIONAL_SCALE_DENOM.to_le_bytes()].concat())
        .collect();
    entries.push((0xC628, 5, 3, asn_bytes));
    push_u16(&mut entries, 0xC65A, &[spec.illum_pair.0]);
    push_u16(&mut entries, 0xC65B, &[spec.illum_pair.1]);
    if let Some(aa) = spec.active_area {
        entries.push((
            0xC68D,
            4,
            4,
            aa.iter().flat_map(|v| v.to_le_bytes()).collect(),
        ));
    }
    for (tag, opt_blob) in [
        (0xC740_u16, spec.opcode_1),
        (0xC741_u16, spec.opcode_2),
        (0xC74E_u16, spec.opcode_3),
    ] {
        if let Some(blob) = opt_blob {
            entries.push((tag, 7, u32::try_from(blob.len()).unwrap(), blob.to_vec()));
        }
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

#[test]
fn calibrated_dng_recovers_plus_2ev_highlights_and_scales_linear_radiance_2x_per_ev() {
    const WB_R: f32 = 2.25;
    const WB_G: f32 = 1.00;
    const WB_B: f32 = 1.65;
    const BAND_LEVELS: [f32; 3] = [0.75, 1.45, 2.15];

    let (w, h) = (TEST_IMG_W as usize, TEST_IMG_H as usize);
    let mut samples = vec![0_u16; w * h];
    for y in 0..h {
        for x in 0..w {
            let scene_lin = BAND_LEVELS[(x * 3) / w];
            let wb_ch = match (y & 1, x & 1) {
                (0, 0) => WB_R,
                (1, 1) => WB_B,
                _ => WB_G,
            };
            samples[y * w + x] = quantize_unit_u16(scene_lin / wb_ch);
        }
    }

    let dng = build_synthetic_dng(&SyntheticDngSpec {
        width: TEST_IMG_W,
        height: TEST_IMG_H,
        samples_per_pixel: 1,
        photometric: DNG_PHOTOMETRIC_CFA,
        compression: 1,
        predictor: 1,
        black_levels: &[(0, 1)],
        white_levels: &[65_535],
        active_area: None,
        as_shot_neutral_bp: [4_444, 10_000, 6_061],
        cm1_bp: Some(STD_A_COLOR_MATRIX_BP),
        cm2_bp: Some(D65_COLOR_MATRIX_BP),
        illum_pair: (ILLUM_STD_A_CODE, ILLUM_D65_CODE),
        opcode_1: None,
        opcode_2: None,
        opcode_3: None,
        samples_u16: &samples,
    });

    let mut pulled = neutral_raw_recipe();
    pulled.exposure_compensation = -2.0;
    let dev = develop_raw_or_fallback(&dng, &pulled, None, OutputGeometry::Stored)
        .expect("develop calibrated highlight wedge DNG at -2.0 EV");
    let luma_at = |bx: usize| -> f32 {
        let off = ((h / 2) * w + bx * (w / 3) + (w / 6)) * RGB_CHANNELS;
        (f32::from(dev.graded.pixels[off])
            + f32::from(dev.graded.pixels[off + 1])
            + f32::from(dev.graded.pixels[off + 2]))
            / 3.0
    };
    let (l0, l1, l2) = (luma_at(0), luma_at(1), luma_at(2));
    assert!(
        l2 > l1 + 10.0 && l1 > l0 + 14.0,
        "Pulling exposure_compensation = -2.0 must monotonically recover >1.0 highlight steps (got {l0:.1}, {l1:.1}, {l2:.1})"
    );

    let mid_plane = vec![[MID_GREY_LINEAR; RGB_CHANNELS]; 64];
    let double_plane = vec![[MID_GREY_LINEAR * 2.0; RGB_CHANNELS]; 64];
    let base_rec = neutral_raw_recipe();
    let mut plus1_rec = base_rec.clone();
    plus1_rec.exposure_compensation = 1.0;

    let out_mid =
        cpu_grade_scene_rec2020_plane_with_noise_reference(&mid_plane, 8, 8, &base_rec, None, None);
    let out_plus1 = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &mid_plane, 8, 8, &plus1_rec, None, None,
    );
    let out_double = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &double_plane,
        8,
        8,
        &base_rec,
        None,
        None,
    );
    assert!(
        (120..=134).contains(&out_mid[0]),
        "0.18 linear middle grey must map to display middle grey (~127), got {}",
        out_mid[0]
    );
    assert!(
        out_plus1[0].abs_diff(out_double[0]) <= 1,
        "+1.0 EV must scale scene-linear radiance by exact 2.0x ({} vs {}), never 4.59x!",
        out_plus1[0],
        out_double[0]
    );
}

#[test]
fn opposed_hlrecon_preserves_1ch_clipped_sunset_chroma_and_matches_gpu_wgsl_to_1e4() {
    const HALO_RGB: [f32; 3] = [0.68, 0.85, 0.4675];
    const CORE_RGB: [f32; 3] = [0.80, 1.00, 0.55];
    const HOT_PX_X: usize = 3;
    const HOT_PX_Y: usize = 3;

    let mut samples = vec![0_u16; PATCH_DIM * PATCH_DIM];
    for y in 0..PATCH_DIM {
        for x in 0..PATCH_DIM {
            let rgb = if (10..22).contains(&x) && (10..22).contains(&y) {
                CORE_RGB
            } else {
                HALO_RGB
            };
            let ch_val = match (y & 1, x & 1) {
                (0, 0) => rgb[0],
                (1, 1) => rgb[2],
                _ => rgb[1],
            };
            samples[y * PATCH_DIM + x] = quantize_unit_u16(ch_val);
        }
    }
    for sy in 1..6 {
        for sx in 1..6 {
            samples[sy * PATCH_DIM + sx] = 3_200;
        }
    }
    samples[HOT_PX_Y * PATCH_DIM + HOT_PX_X] = 48_000;

    let cfg = BayerPrepareHlreconConfig {
        width: PATCH_DIM,
        height: PATCH_DIM,
        cfa: BayerCfa::Rggb,
        phase_black_levels: [0.0; 4],
        phase_white_levels: [U16_FULL_SCALE; 4],
        wb_gains_rgb: [1.0, 1.0, 1.0],
        kappa_rgb: [1.0, 1.0, 1.0],
        opcode_list_2: &[],
        hot_pixel_filter: true,
        highlight_recon: true,
    };
    let cpu_cfa = cpu_prepare_and_hlrecon_bayer(&cfg, &samples);

    assert!(
        cpu_cfa[HOT_PX_Y * PATCH_DIM + HOT_PX_X] < 0.10,
        "4-cardinal same-color hot-pixel filter must suppress isolated impulse"
    );
    let (core_r, core_g, core_b) = (
        cpu_cfa[16 * PATCH_DIM + 16],
        cpu_cfa[16 * PATCH_DIM + 17],
        cpu_cfa[17 * PATCH_DIM + 17],
    );
    assert!(
        (core_r - CORE_RGB[0]).abs() <= 1.0e-3 && (core_b - CORE_RGB[2]).abs() <= 1.0e-3,
        "Unclipped R/B channels in 1-channel-clipped sunset must remain untouched (R={core_r:.4}, B={core_b:.4})"
    );
    assert!(
        core_g >= 1.0 && core_r - core_b > 0.22,
        "Warm sunset chroma must survive with zero chalk holes (R={core_r:.4}, G={core_g:.4}, B={core_b:.4})"
    );

    if let Some((device, backend)) = shared_compute_device() {
        let pipeline = FilmicComputePipeline::new(device).expect("GPU pipeline init");
        let gpu_cfa = pipeline
            .prepare_and_hlrecon_bayer(&cfg, &samples)
            .expect("GPU 3-pass prepare_and_hlrecon_bayer");
        let max_diff = gpu_cfa
            .iter()
            .zip(&cpu_cfa)
            .map(|(g, c)| (g - c).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            max_diff <= FLOAT_PARITY_TOLERANCE,
            "{backend} bayer_prepare_and_hlrecon GPU vs SIMD max float diff {max_diff:.6} > {FLOAT_PARITY_TOLERANCE}"
        );

        let rec = neutral_raw_recipe();
        let dim_u32 = u32::try_from(PATCH_DIM).unwrap();
        let gpu_dem = pipeline
            .demosaic_scene_linear_f32_with_noise(&gpu_cfa, dim_u32, dim_u32, &rec, None)
            .expect("GPU demosaic_scene_linear_f32");
        let gpu_graded = pipeline
            .process_scene_rec2020_plane_with_noise(&gpu_dem, dim_u32, dim_u32, &rec, None, None)
            .expect("GPU process_scene_rec2020_plane");
        let cpu_graded = cpu_grade_scene_rec2020_plane_with_noise_reference(
            &gpu_dem, dim_u32, dim_u32, &rec, None, None,
        );
        let mean_lsb: f32 = gpu_graded
            .iter()
            .zip(&cpu_graded)
            .map(|(&g, &c)| f32::from(g.abs_diff(c)))
            .sum::<f32>()
            / f32::from(u16::try_from(gpu_graded.len()).unwrap());
        assert!(
            mean_lsb <= GPU_CPU_MAX_MEAN_LSB,
            "{backend} scene-linear Rec.2020 grade GPU vs CPU mean diff {mean_lsb:.3} LSB > {GPU_CPU_MAX_MEAN_LSB}"
        );
    }
}

#[test]
fn smooth_450nm_led_gamut_compression_and_kirk_2019_yrg_preserve_constant_hue_and_luminance() {
    let interior = [0.42_f32, 0.31, 0.25];
    assert_eq!(
        compress_out_of_gamut_rec2020(interior).map(f32::to_bits),
        interior.map(f32::to_bits)
    );

    let led_450nm = [-0.08_f32, -0.20, 1.25];
    let comp_led = compress_out_of_gamut_rec2020(led_450nm);
    assert!(
        comp_led[0] > comp_led[1] && comp_led[1] > 0.0 && (comp_led[2] - 1.25).abs() <= 1e-6,
        "450 nm LED must smoothly compress negative lobes without < 0 clamp posterization: {comp_led:?}"
    );
    let step = 1.0e-4_f32;
    let c_below =
        compress_out_of_gamut_rec2020([1.0, 1.0 - (GAMUT_COMPRESS_THRESHOLD - step), 1.0]);
    let c_at = compress_out_of_gamut_rec2020([1.0, 1.0 - GAMUT_COMPRESS_THRESHOLD, 1.0]);
    let c_above =
        compress_out_of_gamut_rec2020([1.0, 1.0 - (GAMUT_COMPRESS_THRESHOLD + step), 1.0]);
    let slope_left = (c_at[1] - c_below[1]) / step;
    let slope_right = (c_above[1] - c_at[1]) / step;
    assert!(
        (slope_left - slope_right).abs() <= 5.0e-3,
        "Gamut compression must be C^1-continuous across d = 0.815: left={slope_left:.5} vs right={slope_right:.5}"
    );

    let mut simd_plane = vec![interior; 19];
    simd_plane[1] = led_450nm;
    simd_plane[17] = led_450nm;
    compress_out_of_gamut_rec2020_in_place_simd(&mut simd_plane);
    for ch in 0..RGB_CHANNELS {
        assert!((simd_plane[1][ch] - comp_led[ch]).abs() <= 1.0e-6);
        assert!((simd_plane[17][ch] - comp_led[ch]).abs() <= 1.0e-6);
    }

    let wide_emerald_2020 = [0.05_f32, 0.82, 0.14];
    let yrg = rec2020_to_yrg(wide_emerald_2020);
    let rt_2020 = yrg_to_rec2020(ych_to_yrg(yrg_to_ych(yrg)));
    for ch in 0..RGB_CHANNELS {
        assert!((rt_2020[ch] - wide_emerald_2020[ch]).abs() <= YRG_ROUNDTRIP_TOLERANCE);
    }
    let ych_in = yrg_to_ych(yrg);
    for space in [OutputColorSpace::Srgb, OutputColorSpace::DisplayP3] {
        let mapped_target = gamut_map_linear_rec2020_yrg(wide_emerald_2020, space);
        let mapped_2020 = match space {
            OutputColorSpace::Srgb => linear_srgb_to_rec2020(mapped_target),
            OutputColorSpace::DisplayP3 => linear_display_p3_to_rec2020(mapped_target),
        };
        let ych_out = yrg_to_ych(rec2020_to_yrg(mapped_2020));
        let hue_diff_deg = (ych_out[2] - ych_in[2]).to_degrees().abs();
        assert!(
            (ych_out[0] - ych_in[0]).abs() <= YRG_ROUNDTRIP_TOLERANCE
                && hue_diff_deg <= YRG_HUE_TOLERANCE_DEG,
            "Kirk 2019 Yrg ray-plane mapping into {space:?} must preserve constant Y and hue"
        );
    }
    let simd_p3 = gamut_map_rec2020_plane_to_rgb8_simd(
        &vec![wide_emerald_2020; 17],
        OutputColorSpace::DisplayP3,
    );
    let scalar_p3 =
        gamut_map_and_encode_rec2020_yrg(wide_emerald_2020, OutputColorSpace::DisplayP3)
            .map(quantize_unit_u8);
    assert!(simd_p3[0].abs_diff(scalar_p3[0]) <= 1 && simd_p3[1].abs_diff(scalar_p3[1]) <= 1);
}

fn build_uniform_2x2_gain_map_blob(
    (bottom, right): (u32, u32),
    (spacing, origin): (f64, f64),
    gains: &[f32; 4],
) -> Vec<u8> {
    build_gain_map_opcode_blob(&GainMapBlobSpec {
        top: 0,
        left: 0,
        bottom,
        right,
        plane: 0,
        planes: 1,
        row_pitch: 1,
        col_pitch: 1,
        points_v: 2,
        points_h: 2,
        spacing_v: spacing,
        spacing_h: spacing,
        origin_v: origin,
        origin_h: origin,
        map_planes: 1,
        gains,
    })
}

#[test]
fn display_p3_icc_export_and_imported_wide_gamut_preservation_match_gpu_to_1_lsb() {
    let p3_pixels: Vec<u8> = (0..256).flat_map(|_| [0_u8, 232, 108]).collect();
    let p3_jpeg = encode_rgb8_jpeg(
        Rgb8Image {
            pixels: &p3_pixels,
            width: 16,
            height: 16,
        },
        100,
        &PhotoMetadataPayloads {
            icc_profile: Some(DISPLAY_P3_ICC_PROFILE),
            ..PhotoMetadataPayloads::default()
        },
    )
    .expect("encode Display P3 source JPEG");
    assert_eq!(
        detect_embedded_display_p3_profile(&p3_jpeg),
        Some(DisplayP3TransferCurve::SrgbPiecewise)
    );

    let decoded_2020 =
        decode_display_p3_rgb8_to_linear_rec2020(&p3_pixels, DisplayP3TransferCurve::SrgbPiecewise);
    assert!(linear_rec2020_to_srgb(decoded_2020[0])[0] < -0.05);

    let mut p3_recipe = FilmRecipe {
        color_space: OutputColorSpace::DisplayP3,
        smart_awb: false,
        smart_exposure: false,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default().for_rgb_input()
    };
    let imported_p3 =
        develop_imported_photo_bytes(&p3_jpeg, &p3_recipe, None, OutputGeometry::Stored)
            .expect("develop imported Display P3 photo into Display P3");
    let exif = PhotoExifMetadata::default();
    let embed_p3 = PhotoEmbedMetadata {
        exif: &exif,
        capture_time: None,
        recipe: &p3_recipe,
        stock_id: None,
        user_caption: None,
    };
    for fmt in [PhotoDeliveryFormat::Jpeg, PhotoDeliveryFormat::Webp] {
        let out_bytes =
            encode_finished_photo(&imported_p3.graded, fmt, ARCHIVAL_QUALITY, &embed_p3)
                .expect("encode Display P3 container");
        assert!(detect_embedded_display_p3_profile(&out_bytes).is_some());
    }
    assert_ne!(SRGB_ICC_PROFILE, DISPLAY_P3_ICC_PROFILE);

    let px_p3 = [
        imported_p3.graded.pixels[0],
        imported_p3.graded.pixels[1],
        imported_p3.graded.pixels[2],
    ];
    let lin_p3_out = px_p3.map(|b| iec_61966_2_1_eotf(f32::from(b) / U8_MAX_F32));
    let srgb_equiv = linear_rec2020_to_srgb(linear_display_p3_to_rec2020(lin_p3_out));
    assert!(srgb_equiv[0] < -0.02, "sRGB R={:.4}", srgb_equiv[0]);

    if let Some((device, _)) = shared_compute_device() {
        let pipeline = FilmicComputePipeline::new(device).expect("GPU pipeline");
        let disp_plane: Vec<[f32; 3]> = decoded_2020
            .iter()
            .map(|px| px.map(iec_61966_2_1_oetf))
            .collect();
        p3_recipe.color_space = OutputColorSpace::DisplayP3;
        let gpu_p3 = pipeline
            .process_display_rec2020_plane_with_noise(&disp_plane, 16, 16, &p3_recipe, None, None)
            .expect("GPU Display P3 grade");
        let cpu_p3 = cpu_grade_display_rec2020_plane_owned_with_noise_reference(
            disp_plane, 16, 16, &p3_recipe, None, None,
        );
        let max_lsb = gpu_p3
            .iter()
            .zip(&cpu_p3)
            .map(|(&g, &c)| g.abs_diff(c))
            .max()
            .unwrap_or(0);
        assert!(
            max_lsb <= 1,
            "Display P3 GPU vs CPU max diff {max_lsb} > 1 LSB"
        );
    }
}

#[test]
fn four_phase_black_active_area_and_opcode123_separation_preserve_signed_noise_and_phases() {
    let (full_w, full_h) = (24_u32, 20_u32);
    let mut raw_samples = vec![9_999_u16; (full_w * full_h) as usize];
    let phase_blacks_q4: [(u32, u32); 4] = [(1603, 4), (1681, 4), (1922, 4), (1640, 4)];
    let phase_blacks_u16_base: [u16; 4] = [401, 420, 481, 410];

    for y in 2..18_usize {
        for x in 4..20_usize {
            let (ay, ax) = (y - 2, x - 4);
            let slot = ((ay & 1) << 1) | (ax & 1);
            raw_samples[y * (full_w as usize) + x] = if ay == 0 && ax == 0 {
                390_u16
            } else {
                phase_blacks_u16_base[slot] + 8_000
            };
        }
    }

    let op2_blob = build_uniform_2x2_gain_map_blob((16, 16), (0.50, 0.25), &[1.0, 1.5, 1.0, 1.5]);
    let op3_blob = build_uniform_2x2_gain_map_blob((16, 16), (1.0, 0.0), &[1.35, 1.35, 1.35, 1.35]);
    let parsed_op2 = parse_dng_opcode_list_gain_maps(&op2_blob);
    assert!((parsed_op2[0].map_origin_h - 0.25).abs() <= 1e-9);
    assert!((parsed_op2[0].map_spacing_h - 0.50).abs() <= 1e-9);

    let cfa_dng = build_synthetic_dng(&SyntheticDngSpec {
        width: full_w,
        height: full_h,
        samples_per_pixel: 1,
        photometric: DNG_PHOTOMETRIC_CFA,
        compression: 8,
        predictor: 2,
        black_levels: &phase_blacks_q4,
        white_levels: &[65_535; 4],
        active_area: Some([2, 4, 18, 20]),
        as_shot_neutral_bp: [10_000, 10_000, 10_000],
        cm1_bp: Some(STD_A_COLOR_MATRIX_BP),
        cm2_bp: Some(D65_COLOR_MATRIX_BP),
        illum_pair: (ILLUM_D65_CODE, ILLUM_STD_A_CODE),
        opcode_1: None,
        opcode_2: Some(&op2_blob),
        opcode_3: Some(&op3_blob),
        samples_u16: &raw_samples,
    });

    let meta = extract_dng_tiff_metadata(&cfa_dng);
    assert_eq!(meta.opcodes.opcode_list_2.len(), 1);
    assert_eq!(meta.opcodes.opcode_list_3.len(), 1);
    assert_eq!(
        meta.black_levels_f32.map(|arr| arr.map(f32::to_bits)),
        Some([400.75_f32, 420.25, 480.50, 410.00].map(f32::to_bits))
    );

    let mosaic = decode_dng_mosaic(&cfa_dng).expect("decode cropped 4-phase DNG");
    assert_eq!((mosaic.size.width, mosaic.size.height), (16, 16));
    let sl = mosaic
        .scene_linear
        .as_ref()
        .expect("calibrated DNG must carry SceneLinearRawPayload");
    assert!(sl.cfa_f32[0] < 0.0);
    let (green_red_row, green_blue_row) = (sl.cfa_f32[8 * 16 + 3], sl.cfa_f32[9 * 16 + 2]);
    assert!(
        (green_red_row - green_blue_row).abs() <= 2.0e-3,
        "4-phase Gr != Gb black subtraction must equalize green phases: {green_red_row:.5} vs {green_blue_row:.5}"
    );
    let dev_cfa = develop_dng_bytes(cfa_dng, neutral_raw_recipe(), None, ARCHIVAL_QUALITY)
        .expect("develop cropped OpcodeList2+3 DNG");
    assert_eq!((dev_cfa.width, dev_cfa.height), (16, 16));
}

#[test]
fn mccamy_mired_cat16_adaptation_and_cpp3_linear_raw_dng_work_end_to_end() {
    let cal_a = solve_dng_color_calibration(&DngCalibrationInput {
        calib_illum_1: Some(u32::from(ILLUM_STD_A_CODE)),
        calib_illum_2: Some(u32::from(ILLUM_D65_CODE)),
        color_matrix_1: Some(STD_A_COLOR_MATRIX),
        color_matrix_2: Some(D65_COLOR_MATRIX),
        camera_calib_1: Some([[1.02, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.98]]),
        camera_calib_2: Some([[0.99, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.01]]),
        analog_balance: Some([1.05, 1.0, 1.02]),
        as_shot_neutral: Some([0.60, 1.0, 0.50]),
        ..DngCalibrationInput::default()
    });
    let cal_b = solve_dng_color_calibration(&DngCalibrationInput {
        calib_illum_1: Some(u32::from(ILLUM_D65_CODE)),
        calib_illum_2: Some(u32::from(ILLUM_STD_A_CODE)),
        color_matrix_1: Some(D65_COLOR_MATRIX),
        color_matrix_2: Some(STD_A_COLOR_MATRIX),
        camera_calib_1: Some([[0.99, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.01]]),
        camera_calib_2: Some([[1.02, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.98]]),
        analog_balance: Some([1.05, 1.0, 1.02]),
        as_shot_neutral: Some([0.60, 1.0, 0.50]),
        ..DngCalibrationInput::default()
    });
    assert_eq!(
        cal_a.cam_to_rec2020_d65.map(|row| row.map(f32::to_bits)),
        cal_b.cam_to_rec2020_d65.map(|row| row.map(f32::to_bits))
    );
    assert!(
        (3_500.0..=5_000.0).contains(&cal_a.shot_cct_kelvin),
        "Expected warm-white ~4200K CCT, got {}",
        cal_a.shot_cct_kelvin
    );

    let warm_cat16 = user_wb_cat16_rec2020_matrix(7_000.0, 15.0);
    let cool_cat16 = user_wb_cat16_rec2020_matrix(3_400.0, -15.0);
    assert!(warm_cat16[0][0] > 1.03 && warm_cat16[2][2] < 0.97);
    assert!(cool_cat16[2][2] > 1.03 && cool_cat16[0][0] < 0.97);

    let (lr_w, lr_h) = (16_u32, 16_u32);
    let mut lr_samples = Vec::with_capacity((lr_w * lr_h * 3) as usize);
    for _ in 0..(lr_w * lr_h) {
        lr_samples.extend_from_slice(&[24_000_u16, 16_000, 9_000]);
    }
    let linear_raw_dng = build_synthetic_dng(&SyntheticDngSpec {
        width: lr_w,
        height: lr_h,
        samples_per_pixel: 3,
        photometric: DNG_PHOTOMETRIC_LINEAR_RAW,
        compression: 8,
        predictor: 2,
        black_levels: &[(500, 1), (500, 1), (500, 1)],
        white_levels: &[65_535, 65_535, 65_535],
        active_area: None,
        as_shot_neutral_bp: [8_500, 10_000, 9_000],
        cm1_bp: Some(STD_A_COLOR_MATRIX_BP),
        cm2_bp: Some(D65_COLOR_MATRIX_BP),
        illum_pair: (ILLUM_STD_A_CODE, ILLUM_D65_CODE),
        opcode_1: None,
        opcode_2: None,
        opcode_3: None,
        samples_u16: &lr_samples,
    });

    let lr_decoded = try_decode_linear_raw_dng(&linear_raw_dng, 200)
        .expect("must detect LinearRaw DNG")
        .expect("must decode Deflate Predictor=2 LinearRaw DNG");
    assert_eq!(lr_decoded.plane_rec2020.len(), (lr_w * lr_h) as usize);

    let mut p3_raw_recipe = neutral_raw_recipe();
    p3_raw_recipe.color_space = OutputColorSpace::DisplayP3;
    let lr_dev = develop_dng_bytes_with_format(
        linear_raw_dng,
        p3_raw_recipe,
        None,
        PhotoDeliveryFormat::Jpeg,
        ARCHIVAL_QUALITY,
    )
    .expect("develop cpp==3 LinearRaw DNG to Display P3 JPEG");
    assert_eq!((lr_dev.width, lr_dev.height), (lr_w, lr_h));
    assert!(detect_embedded_display_p3_profile(&lr_dev.jpeg_bytes).is_some());
}
