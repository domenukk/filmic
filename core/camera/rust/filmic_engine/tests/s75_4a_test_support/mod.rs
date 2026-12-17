//! Shared hermetic fixtures, DNG/SDR/P010/BGRA synthetic scene builders, and matrix/pixel
//! comparison helpers for Track `S75.4A` integration tests.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use dng_io::{
    DngCompressionMode, DngHueSatMap, DngHueSatMapDims, DngProfileAndCfaSpec,
    DngProfileGainTableMap, DngProfileTableEncoding, DngProfileTables, DngProfileToneCurve,
    DngSize, PostRawExposureMetadata, SampleByteOrder, SensorBlackLevels, SensorDngMetadata,
    SensorDngOpticalCalibration, Srational, Urational, write_mosaic_dng_with_profile_and_cfa,
};
use filmic_engine::{
    capture::{
        develop::{OutputGeometry, develop_raw_or_fallback},
        photo_frame::{PhotoFrameSpec, PhotoFrameStyle, render_photo_frame_for_color_space},
    },
    cli::{
        io::{load_input, process_gpu_rgb},
        run_from_args,
    },
    color_science::{OutputColorSpace, SpectralGlassFilter, filmic_hdr::GainMapInnerRect},
    constants::{
        COLOR_MATRIX_LEN, DNG_PHOTOMETRIC_LINEAR_RAW, RGB_CHANNELS, RGBA_CHANNELS, TIFF_LE_HEADER,
    },
    native_video_bridge::develop_session::{
        NegativeTransfer, P010FramePlanes, VideoDevelopSession,
    },
    pipeline::{
        RgbBuffer,
        dng_inspect::{TIFF_TAG_PROFILE_GAIN_TABLE_MAP, TIFF_TAG_PROFILE_NAME},
    },
    recipe::FilmRecipe,
};

pub const MAX_PARITY_LSB: u8 = 1;
pub const MATRIX_EPSILON: f32 = 1.0e-5;
pub const MIN_MATRIX_DOMAIN_SEPARATION: f32 = 0.05;
pub const PURE_RED_U8: [u8; RGB_CHANNELS] = [235, 24, 18];
pub const PURE_BLUE_U8: [u8; RGB_CHANNELS] = [18, 30, 240];
pub const SDR_CYAN_U8: [u8; RGB_CHANNELS] = [22, 168, 224];
pub const SDR_AMBER_U8: [u8; RGB_CHANNELS] = [228, 142, 24];
pub const MID_GREY_U8: [u8; RGB_CHANNELS] = [128, 128, 128];
pub const MIN_WORKING_DOMAIN_GLASS_DELTA_U8: u8 = 5;
pub const MIN_MIST_DELTA_U8: u8 = 3;
pub const SDR_TEST_JPEG_QUALITY: u8 = 95;

pub const TEST_DNG_W: u32 = 18;
pub const TEST_DNG_H: u32 = 12;
pub const TEST_WHITE_LEVEL_12BIT: u32 = 4_095;
pub const TEST_BLACK_LEVEL_12BIT: u16 = 64;
pub const TEST_RED_SIGNAL_U16: u16 = 3_400;
pub const TEST_GREEN_SIGNAL_U16: u16 = 2_100;
pub const TEST_BLUE_SIGNAL_U16: u16 = 2_900;
pub const TEST_AMBER_R_U16: u16 = 3_200;
pub const TEST_AMBER_G_U16: u16 = 2_250;
pub const TEST_AMBER_B_U16: u16 = 320;
pub const ASN_DENOM: u32 = 10_000;
pub const ASN_R_NUM: u32 = 5_800;
pub const ASN_G_NUM: u32 = 10_000;
pub const ASN_B_NUM: u32 = 6_900;
pub const ILLUM_STD_A_ID: u16 = 17;
pub const ILLUM_D65_ID: u16 = 21;

pub const LINEAR_RAW_WHITE_U16: u16 = 16_383;
pub const LINEAR_RAW_BLACK_U16: u16 = 128;

const HUE_DIVS_SMALL: u32 = 3;
const SAT_DIVS_SMALL: u32 = 2;
const VAL_DIVS_SMALL: u32 = 2;
const TEST_HUE_SHIFT_DEG: f32 = 6.0;
const TEST_SAT_SCALE: f32 = 1.12;
const TEST_VAL_SCALE: f32 = 1.04;
const CURVE_KNOT_LO_X: f32 = 0.25;
const CURVE_KNOT_LO_Y: f32 = 0.22;
const CURVE_KNOT_HI_X: f32 = 0.75;
const CURVE_KNOT_HI_Y: f32 = 0.80;

const LINEAR_RAW_BITS_PER_SAMPLE: u16 = 16;
const LINEAR_RAW_SPP: u16 = 3;
const TIFF_HEADER_SIZE: usize = 8;
const IFD_ENTRY_BYTES: usize = 12;
const TIFF_TYPE_BYTE: u16 = 1;
const TIFF_TYPE_ASCII: u16 = 2;
const TIFF_TYPE_SHORT: u16 = 3;
const TIFF_TYPE_LONG: u16 = 4;
const TIFF_TYPE_RATIONAL: u16 = 5;
const TIFF_TYPE_UNDEFINED: u16 = 7;
const TIFF_TYPE_SRATIONAL: u16 = 10;
const TAG_IMAGE_WIDTH: u16 = 0x0100;
const TAG_IMAGE_LENGTH: u16 = 0x0101;
const TAG_BITS_PER_SAMPLE: u16 = 0x0102;
const TAG_COMPRESSION: u16 = 0x0103;
const TAG_PHOTOMETRIC: u16 = 0x0106;
const TAG_MAKE: u16 = 0x010F;
const TAG_MODEL: u16 = 0x0110;
const TAG_STRIP_OFFSETS: u16 = 0x0111;
const TAG_SAMPLES_PER_PIXEL: u16 = 0x0115;
const TAG_ROWS_PER_STRIP: u16 = 0x0116;
const TAG_STRIP_BYTE_COUNTS: u16 = 0x0117;
const TAG_PLANAR_CONFIG: u16 = 0x011C;
const TAG_DNG_VERSION: u16 = 0xC612;
const TAG_BLACK_LEVEL: u16 = 0xC61A;
const TAG_WHITE_LEVEL: u16 = 0xC61D;
const TAG_COLOR_MATRIX_1: u16 = 0xC621;
const TAG_AS_SHOT_NEUTRAL: u16 = 0xC628;
const DNG_1_6_VERSION: [u8; RGBA_CHANNELS] = [1, 6, 0, 0];
const GAIN_GRID_POINTS: usize = 2;
const GAIN_TABLE_NODES: usize = 2;
const GAIN_NEUTRAL_VALUE: f32 = 1.05;
const RIMM_UNIFORM_WEIGHTS: [f32; 5] = [0.2, 0.6, 0.2, 0.0, 0.0];
const SRATIONAL_SCALE: i32 = 10_000;

const OPAQUE_ALPHA: u8 = 0xFF;
const P010_SHIFT: u32 = 6;
const VIDEO_Y_OFFSET_10BIT: f32 = 64.0;
const VIDEO_Y_SCALE_10BIT: f32 = 876.0;
const VIDEO_C_OFFSET_10BIT: f32 = 512.0;
const VIDEO_C_SCALE_10BIT: f32 = 896.0;
const VIDEO_C_MIN_10BIT: f32 = 64.0;
const VIDEO_C_MAX_10BIT: f32 = 960.0;
const VIDEO_Y_MAX_10BIT: f32 = 940.0;
const BT2020_KR: f32 = 0.2627;
const BT2020_KG: f32 = 0.6780;
const BT2020_KB: f32 = 0.0593;
const BT2020_CB_DIV: f32 = 1.8814;
const BT2020_CR_DIV: f32 = 1.4746;
const LOG_RED_PATCH: [f32; RGB_CHANNELS] = [0.82, 0.14, 0.10];
const LOG_CYAN_PATCH: [f32; RGB_CHANNELS] = [0.14, 0.68, 0.78];
const LOG_AMBER_PATCH: [f32; RGB_CHANNELS] = [0.78, 0.56, 0.12];

static SCRATCH_COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct ScratchDir(pub PathBuf);

impl ScratchDir {
    pub fn new(label: &str) -> Self {
        let base = std::env::var_os("TMPDIR")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join("filmic-scratch");
        let seq = SCRATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = base.join(format!("s75_4a_{label}_{}_{seq}", std::process::id()));
        fs::create_dir_all(&dir).expect("create filmic-scratch test directory");
        Self(dir)
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        if self.0.exists()
            && let Err(err) = fs::remove_dir_all(&self.0)
        {
            log::warn!("ScratchDir cleanup warning for {}: {err}", self.0.display());
        }
    }
}

pub fn max_u8_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

pub fn max_f32_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f32, f32::max)
}

pub fn run_reference_video_bgra(
    src_bgra: &[u8],
    recipe: &FilmRecipe,
    width: u32,
    height: u32,
) -> Vec<u8> {
    let json = recipe.to_json().expect("serialize recipe");
    let mut session = VideoDevelopSession::new(&json, None, NegativeTransfer::Sdr, width, height)
        .expect("init SDR video session");
    let stride = (width as usize) * RGBA_CHANNELS;
    let mut out = vec![0_u8; src_bgra.len()];
    session
        .develop_bgra(src_bgra, stride, &mut out, stride, 0)
        .expect("develop reference SDR BGRA");
    out
}

pub fn run_reference_video_p010(
    src_p010: &[u8],
    recipe: &FilmRecipe,
    transfer: NegativeTransfer,
    width: u32,
    height: u32,
) -> Vec<u8> {
    let json = recipe.to_json().expect("serialize recipe");
    let mut session =
        VideoDevelopSession::new(&json, None, transfer, width, height).expect("init Log session");
    let w = width as usize;
    let h = height as usize;
    let y_stride = w * 2;
    let y_bytes = y_stride * h;
    let uv_stride = w.div_ceil(2) * RGBA_CHANNELS;
    let bgra_stride = w * RGBA_CHANNELS;
    let mut out = vec![0_u8; bgra_stride * h];
    let planes = P010FramePlanes {
        y: &src_p010[..y_bytes],
        y_stride,
        uv: &src_p010[y_bytes..],
        uv_stride,
    };
    session
        .develop_p010(&planes, &mut out, bgra_stride, 0)
        .expect("develop reference Log P010");
    out
}

pub fn mean_abs_u8_diff(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    if a.is_empty() {
        return 0.0;
    }
    let total: u64 = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| u64::from(x.abs_diff(y)))
        .sum();
    let count = u32::try_from(a.len()).expect("pixel byte count fits u32");
    let total_u32 = u32::try_from(total).expect("diff sum fits u32");
    f64::from(total_u32) / f64::from(count)
}

pub fn max_matrix_diff(a: &FilmRecipe, b: &FilmRecipe) -> f32 {
    let ma = a.color_matrix_array();
    let mb = b.color_matrix_array();
    ma.iter()
        .zip(mb.iter())
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f32, f32::max)
}

pub fn assert_recipe_matches_glass_matrix(
    actual: &FilmRecipe,
    base: &FilmRecipe,
    flt_mat3: [[f32; RGB_CHANNELS]; RGB_CHANNELS],
) {
    assert_eq!(actual.color_matrix.len(), COLOR_MATRIX_LEN);
    let before = base.color_matrix_array();
    let after = actual.color_matrix_array();
    for r in 0..RGB_CHANNELS {
        let row = r * RGBA_CHANNELS;
        for c in 0..RGB_CHANNELS {
            let exp = before[row] * flt_mat3[0][c]
                + before[row + 1] * flt_mat3[1][c]
                + before[row + 2] * flt_mat3[2][c];
            assert!(
                (after[row + c] - exp).abs() <= MATRIX_EPSILON,
                "matrix[{r},{c}] got {}, expected {exp}",
                after[row + c]
            );
        }
        assert!(
            (after[row + RGB_CHANNELS] - before[row + RGB_CHANNELS]).abs() <= MATRIX_EPSILON,
            "matrix offset row {r} drifted"
        );
    }
}

pub fn extract_framed_inner_rgb(img: &image::RgbImage, rect: GainMapInnerRect) -> Vec<u8> {
    let mut out = Vec::with_capacity((rect.width as usize) * (rect.height as usize) * RGB_CHANNELS);
    for dy in 0..rect.height {
        for dx in 0..rect.width {
            let px = img.get_pixel(rect.x + dx, rect.y + dy);
            out.extend_from_slice(&px.0);
        }
    }
    out
}

pub fn build_multicolor_sdr_image() -> image::RgbImage {
    let third = TEST_DNG_W / u32::try_from(RGB_CHANNELS).expect("3");
    let mut img = image::RgbImage::new(TEST_DNG_W, TEST_DNG_H);
    for y in 0..TEST_DNG_H {
        for x in 0..TEST_DNG_W {
            let px = if x < third {
                PURE_RED_U8
            } else if x < third * 2 {
                SDR_CYAN_U8
            } else {
                SDR_AMBER_U8
            };
            img.put_pixel(x, y, image::Rgb(px));
        }
    }
    img
}

pub fn build_multicolor_bgra_frame(width: u32, height: u32) -> Vec<u8> {
    let third = width / u32::try_from(RGB_CHANNELS).expect("3");
    let mut out = Vec::with_capacity((width as usize) * (height as usize) * RGBA_CHANNELS);
    for _y in 0..height {
        for x in 0..width {
            let [r, g, b] = if x < third {
                PURE_RED_U8
            } else if x < third * 2 {
                SDR_CYAN_U8
            } else {
                SDR_AMBER_U8
            };
            out.extend_from_slice(&[b, g, r, OPAQUE_ALPHA]);
        }
    }
    out
}

// SAFETY-OF-CAST: Clamped 10-bit Y'CbCr codes in [64, 960] fit losslessly in u16.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped 10-bit video-range codes in [64, 960] fit losslessly in u16"
)]
fn unit_rgb_to_ycbcr10_bt2020([r, g, b]: [f32; RGB_CHANNELS]) -> [u16; RGB_CHANNELS] {
    let y_norm = BT2020_KR * r + BT2020_KG * g + BT2020_KB * b;
    let luma10 = (VIDEO_Y_OFFSET_10BIT + VIDEO_Y_SCALE_10BIT * y_norm)
        .round()
        .clamp(VIDEO_Y_OFFSET_10BIT, VIDEO_Y_MAX_10BIT) as u16;
    let blue_c10 = (VIDEO_C_OFFSET_10BIT + VIDEO_C_SCALE_10BIT * (b - y_norm) / BT2020_CB_DIV)
        .round()
        .clamp(VIDEO_C_MIN_10BIT, VIDEO_C_MAX_10BIT) as u16;
    let red_c10 = (VIDEO_C_OFFSET_10BIT + VIDEO_C_SCALE_10BIT * (r - y_norm) / BT2020_CR_DIV)
        .round()
        .clamp(VIDEO_C_MIN_10BIT, VIDEO_C_MAX_10BIT) as u16;
    [luma10, blue_c10, red_c10]
}

pub fn build_multicolor_p010_frame(width: u32, height: u32) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let cw = w.div_ceil(2);
    let ch = h.div_ceil(2);
    let third = w / RGB_CHANNELS;
    let mut y_plane = Vec::with_capacity(w * h * 2);
    let mut uv_plane = Vec::with_capacity(cw * ch * RGBA_CHANNELS);
    for row in 0..h {
        for col in 0..w {
            let rgb = if col < third {
                LOG_RED_PATCH
            } else if col < third * 2 {
                LOG_CYAN_PATCH
            } else {
                LOG_AMBER_PATCH
            };
            let [luma10, blue_c10, red_c10] = unit_rgb_to_ycbcr10_bt2020(rgb);
            y_plane.extend_from_slice(&(luma10 << P010_SHIFT).to_le_bytes());
            if row.is_multiple_of(2) && col.is_multiple_of(2) {
                uv_plane.extend_from_slice(&(blue_c10 << P010_SHIFT).to_le_bytes());
                uv_plane.extend_from_slice(&(red_c10 << P010_SHIFT).to_le_bytes());
            }
        }
    }
    let mut out = Vec::with_capacity(y_plane.len() + uv_plane.len());
    out.extend_from_slice(&y_plane);
    out.extend_from_slice(&uv_plane);
    out
}

pub struct GlassDomainFixtures {
    pub scratch: ScratchDir,
    pub dng_bytes: Vec<u8>,
    pub dng_path: PathBuf,
    pub sdr_png_path: PathBuf,
    pub sdr_jpg_path: PathBuf,
}

pub struct GlassDomainRecipes {
    pub rec_709: FilmRecipe,
    pub wrong_2020_on_sdr: FilmRecipe,
    pub rec_2020: FilmRecipe,
    pub wrong_709_on_dng: FilmRecipe,
}

pub fn write_glass_domain_fixtures(label: &str) -> GlassDomainFixtures {
    let scratch = ScratchDir::new(label);
    let dng_bytes = build_multicolor_bayer_dng();
    let dng_path = scratch.0.join("raw_scene.dng");
    fs::write(&dng_path, &dng_bytes).expect("write raw_scene.dng");

    let sdr_img = build_multicolor_sdr_image();
    let sdr_png_path = scratch.0.join("sdr_scene.png");
    sdr_img.save(&sdr_png_path).expect("write sdr_scene.png");
    let sdr_jpg_path = scratch.0.join("sdr_scene.jpg");
    let mut jpg_bytes = Vec::new();
    let jpg_enc =
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg_bytes, SDR_TEST_JPEG_QUALITY);
    image::ImageEncoder::write_image(
        jpg_enc,
        sdr_img.as_raw(),
        TEST_DNG_W,
        TEST_DNG_H,
        image::ExtendedColorType::Rgb8,
    )
    .expect("encode sdr_scene.jpg");
    fs::write(&sdr_jpg_path, &jpg_bytes).expect("write sdr_scene.jpg");

    GlassDomainFixtures {
        scratch,
        dng_bytes,
        dng_path,
        sdr_png_path,
        sdr_jpg_path,
    }
}

pub fn build_glass_domain_recipes(
    base_recipe: &FilmRecipe,
    flt: SpectralGlassFilter,
) -> GlassDomainRecipes {
    let mut rec_709 = base_recipe.for_rgb_input();
    flt.apply_to_recipe_matrix(&mut rec_709);
    let mut wrong_2020_on_sdr = base_recipe.for_raw_input();
    flt.apply_to_recipe_matrix(&mut wrong_2020_on_sdr);
    let wrong_2020_on_sdr = wrong_2020_on_sdr.for_rgb_input();

    let mut rec_2020 = base_recipe.for_raw_input();
    flt.apply_to_recipe_matrix(&mut rec_2020);
    let mut wrong_709_on_dng = base_recipe.for_rgb_input();
    flt.apply_to_recipe_matrix(&mut wrong_709_on_dng);
    let wrong_709_on_dng = wrong_709_on_dng.for_raw_input();

    GlassDomainRecipes {
        rec_709,
        wrong_2020_on_sdr,
        rec_2020,
        wrong_709_on_dng,
    }
}

pub fn build_multicolor_bayer_dng() -> Vec<u8> {
    let (w, h) = (TEST_DNG_W as usize, TEST_DNG_H as usize);
    let third = w / RGB_CHANNELS;
    let ped = TEST_BLACK_LEVEL_12BIT * 2;
    let mut raw_le = Vec::with_capacity(w * h * 2);
    for y in 0..h {
        for x in 0..w {
            let (r_s, g_s, b_s) = if x < third {
                (TEST_RED_SIGNAL_U16, ped, ped)
            } else if x < third * 2 {
                (ped, TEST_GREEN_SIGNAL_U16, TEST_BLUE_SIGNAL_U16)
            } else {
                (TEST_AMBER_R_U16, TEST_AMBER_G_U16, TEST_AMBER_B_U16)
            };
            let s = match (y & 1, x & 1) {
                (0, 0) => r_s,
                (0, 1) | (1, 0) => g_s,
                _ => b_s,
            };
            raw_le.extend_from_slice(&s.to_le_bytes());
        }
    }
    let id_cm = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].map(Srational::from_f32);
    let meta = SensorDngMetadata {
        black_levels: SensorBlackLevels::Scalar(TEST_BLACK_LEVEL_12BIT),
        camera_white_level: Some(TEST_WHITE_LEVEL_12BIT),
        color_matrix_1: Some(id_cm),
        color_matrix_2: Some(id_cm),
        calibration_illuminant_1: Some(ILLUM_STD_A_ID),
        calibration_illuminant_2: Some(ILLUM_D65_ID),
        as_shot_neutral: Some([Urational(ASN_DENOM, ASN_DENOM); RGB_CHANNELS]),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };
    let mut dng = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut dng,
        &raw_le,
        DngSize {
            width: TEST_DNG_W,
            height: TEST_DNG_H,
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        DngProfileAndCfaSpec {
            cfa_layout: None,
            profile_tables: None,
        },
    )
    .expect("encode multicolor Bayer DNG");
    dng
}

struct IfdBuilder(Vec<(u16, u16, u32, Vec<u8>, bool)>);

impl IfdBuilder {
    fn long(&mut self, tag: u16, v: u32) {
        self.0
            .push((tag, TIFF_TYPE_LONG, 1, v.to_le_bytes().to_vec(), false));
    }
    fn short(&mut self, tag: u16, v: u16) {
        self.0
            .push((tag, TIFF_TYPE_SHORT, 1, v.to_le_bytes().to_vec(), false));
    }
    fn shorts(&mut self, tag: u16, vals: &[u16]) {
        let b = vals.iter().copied().flat_map(u16::to_le_bytes).collect();
        self.0.push((
            tag,
            TIFF_TYPE_SHORT,
            u32::try_from(vals.len()).expect("u32"),
            b,
            false,
        ));
    }
    fn ascii(&mut self, tag: u16, nul_str: &[u8]) {
        self.0.push((
            tag,
            TIFF_TYPE_ASCII,
            u32::try_from(nul_str.len()).expect("u32"),
            nul_str.to_vec(),
            false,
        ));
    }
    fn raw(&mut self, tag: u16, ty: u16, cnt: u32, data: Vec<u8>, ptr: bool) {
        self.0.push((tag, ty, cnt, data, ptr));
    }
    fn finish(mut self) -> Vec<u8> {
        self.0.sort_by_key(|s| s.0);
        let ifd_bytes = 2 + self.0.len() * IFD_ENTRY_BYTES + RGBA_CHANNELS;
        let mut heap = Vec::new();
        let mut out = Vec::from(TIFF_LE_HEADER);
        out.extend_from_slice(&u32::try_from(TIFF_HEADER_SIZE).expect("8").to_le_bytes());
        out.extend_from_slice(&u16::try_from(self.0.len()).expect("u16").to_le_bytes());
        for (tag, ty, cnt, data, force_ptr) in self.0 {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&ty.to_le_bytes());
            out.extend_from_slice(&cnt.to_le_bytes());
            if !force_ptr && data.len() <= RGBA_CHANNELS {
                let mut inl = [0_u8; RGBA_CHANNELS];
                inl[..data.len()].copy_from_slice(&data);
                out.extend_from_slice(&inl);
            } else {
                let off = u32::try_from(TIFF_HEADER_SIZE + ifd_bytes + heap.len()).expect("u32");
                heap.extend_from_slice(&data);
                if !heap.len().is_multiple_of(2) {
                    heap.push(0);
                }
                out.extend_from_slice(&off.to_le_bytes());
            }
        }
        out.extend_from_slice(&0_u32.to_le_bytes());
        out.extend_from_slice(&heap);
        out
    }
}

pub fn build_linear_raw_dng_with_profile_tags() -> Vec<u8> {
    let gain = DngProfileGainTableMap {
        points_v: GAIN_GRID_POINTS,
        points_h: GAIN_GRID_POINTS,
        map_spacing_v: 1.0,
        map_spacing_h: 1.0,
        map_origin_v: 0.0,
        map_origin_h: 0.0,
        points_n: GAIN_TABLE_NODES,
        input_weights: RIMM_UNIFORM_WEIGHTS,
        gains: vec![GAIN_NEUTRAL_VALUE; GAIN_GRID_POINTS * GAIN_GRID_POINTS * GAIN_TABLE_NODES],
    }
    .encode_bytes(SampleByteOrder::Little);
    let sample_cnt = (TEST_DNG_W as usize) * (TEST_DNG_H as usize) * (LINEAR_RAW_SPP as usize);
    let strip: Vec<u8> = (0..sample_cnt)
        .flat_map(|i| {
            [
                TEST_RED_SIGNAL_U16,
                TEST_GREEN_SIGNAL_U16,
                TEST_BLUE_SIGNAL_U16,
            ][i % RGB_CHANNELS]
                .to_le_bytes()
        })
        .collect();
    let cm1: Vec<u8> = (0..RGB_CHANNELS * RGB_CHANNELS)
        .flat_map(|i| {
            [
                if i % (RGB_CHANNELS + 1) == 0 {
                    SRATIONAL_SCALE
                } else {
                    0
                },
                SRATIONAL_SCALE,
            ]
        })
        .flat_map(i32::to_le_bytes)
        .collect();
    let asn: Vec<u8> = [
        ASN_R_NUM, ASN_DENOM, ASN_G_NUM, ASN_DENOM, ASN_B_NUM, ASN_DENOM,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
    let mut b = IfdBuilder(Vec::new());
    b.long(TAG_IMAGE_WIDTH, TEST_DNG_W);
    b.long(TAG_IMAGE_LENGTH, TEST_DNG_H);
    b.shorts(
        TAG_BITS_PER_SAMPLE,
        &[LINEAR_RAW_BITS_PER_SAMPLE; RGB_CHANNELS],
    );
    b.short(TAG_COMPRESSION, 1);
    b.short(
        TAG_PHOTOMETRIC,
        u16::try_from(DNG_PHOTOMETRIC_LINEAR_RAW).expect("u16"),
    );
    b.ascii(TAG_MAKE, b"Apple\0");
    b.ascii(TAG_MODEL, b"iPhone ProRAW\0");
    b.long(
        TAG_STRIP_BYTE_COUNTS,
        u32::try_from(strip.len()).expect("u32"),
    );
    b.raw(TAG_STRIP_OFFSETS, TIFF_TYPE_LONG, 1, strip, true);
    b.short(TAG_SAMPLES_PER_PIXEL, LINEAR_RAW_SPP);
    b.long(TAG_ROWS_PER_STRIP, TEST_DNG_H);
    b.short(TAG_PLANAR_CONFIG, 1);
    b.raw(
        TAG_DNG_VERSION,
        TIFF_TYPE_BYTE,
        u32::try_from(RGBA_CHANNELS).expect("4"),
        DNG_1_6_VERSION.to_vec(),
        false,
    );
    b.shorts(TAG_BLACK_LEVEL, &[LINEAR_RAW_BLACK_U16; RGB_CHANNELS]);
    b.shorts(TAG_WHITE_LEVEL, &[LINEAR_RAW_WHITE_U16; RGB_CHANNELS]);
    b.raw(
        TAG_COLOR_MATRIX_1,
        TIFF_TYPE_SRATIONAL,
        u32::try_from(RGB_CHANNELS * RGB_CHANNELS).expect("9"),
        cm1,
        false,
    );
    b.raw(
        TAG_AS_SHOT_NEUTRAL,
        TIFF_TYPE_RATIONAL,
        u32::try_from(RGB_CHANNELS).expect("3"),
        asn,
        false,
    );
    b.ascii(TIFF_TAG_PROFILE_NAME, b"ProRAW Profile\0");
    b.raw(
        TIFF_TAG_PROFILE_GAIN_TABLE_MAP,
        TIFF_TYPE_UNDEFINED,
        u32::try_from(gain.len()).expect("u32"),
        gain,
        false,
    );
    b.finish()
}

pub fn build_profile_tables_fixture() -> DngProfileTables {
    let dims = DngHueSatMapDims {
        hue_divisions: HUE_DIVS_SMALL,
        sat_divisions: SAT_DIVS_SMALL,
        val_divisions: VAL_DIVS_SMALL,
    };
    let count = (HUE_DIVS_SMALL * SAT_DIVS_SMALL * VAL_DIVS_SMALL) as usize;
    let table: Vec<f32> = (0..count)
        .flat_map(|i| {
            if i % (SAT_DIVS_SMALL as usize) == 0 {
                [0.0, 1.0, 1.0]
            } else {
                [TEST_HUE_SHIFT_DEG, TEST_SAT_SCALE, TEST_VAL_SCALE]
            }
        })
        .collect();
    DngProfileTables {
        hue_sat_map_1: Some(
            DngHueSatMap::from_flat_floats(dims, DngProfileTableEncoding::Srgb, &table)
                .expect("m1"),
        ),
        hue_sat_map_2: Some(
            DngHueSatMap::from_flat_floats(dims, DngProfileTableEncoding::Srgb, &table)
                .expect("m2"),
        ),
        look_table: Some(
            DngHueSatMap::from_flat_floats(dims, DngProfileTableEncoding::Linear, &table)
                .expect("lk"),
        ),
        tone_curve: Some(
            DngProfileToneCurve::from_points(vec![
                [0.0, 0.0],
                [CURVE_KNOT_LO_X, CURVE_KNOT_LO_Y],
                [CURVE_KNOT_HI_X, CURVE_KNOT_HI_Y],
                [1.0, 1.0],
            ])
            .expect("tc"),
        ),
        warnings: Vec::new(),
    }
}

pub fn write_srgb_tiff_fixture(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    let img = build_multicolor_sdr_image();
    img.save_with_format(&path, image::ImageFormat::Tiff)
        .expect("write 8-bit sRGB TIFF fixture");
    path
}

pub fn write_display_p3_tiff_fixture(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    let img = build_multicolor_sdr_image();
    let samples_16 = img_codecs::widen_rgb8_to_rgb16(img.as_raw());
    let rgb16 = img_codecs::Rgb16Image {
        samples: &samples_16,
        width: img.width(),
        height: img.height(),
    };
    let meta = img_codecs::PhotoMetadataPayloads {
        exif_tiff: None,
        xmp_packet: None,
        icc_profile: Some(img_codecs::DISPLAY_P3_ICC_PROFILE),
    };
    let bytes =
        img_codecs::encode_rgb16_tiff(rgb16, img_codecs::OutputColorSpace::DisplayP3, &meta)
            .expect("encode 16-bit Display P3 TIFF fixture");
    fs::write(&path, bytes).expect("write Display P3 TIFF fixture");
    path
}

pub fn compute_gallery_white_inner_rect(developed: &RgbBuffer) -> GainMapInnerRect {
    let frame_spec = PhotoFrameSpec {
        style: PhotoFrameStyle::GalleryWhite,
        ..PhotoFrameSpec::default()
    };
    render_photo_frame_for_color_space(developed, &frame_spec, OutputColorSpace::Srgb)
        .expect("compute framed inner rect")
        .1
}

pub fn assert_cli_develop_sdr_glass_domain(
    fixtures: &GlassDomainFixtures,
    slug: &str,
    recipes: &GlassDomainRecipes,
) {
    for (tag, sdr_src) in [
        ("png", &fixtures.sdr_png_path),
        ("jpg", &fixtures.sdr_jpg_path),
    ] {
        let expected_709 =
            process_gpu_rgb(load_input(sdr_src).expect("load sdr"), &recipes.rec_709)
                .expect("ref 709");
        let wrong_2020 = process_gpu_rgb(
            load_input(sdr_src).expect("load sdr"),
            &recipes.wrong_2020_on_sdr,
        )
        .expect("wrong 2020 on sdr");
        assert!(
            max_u8_diff(&expected_709.pixels, &wrong_2020.pixels)
                >= MIN_WORKING_DOMAIN_GLASS_DELTA_U8,
            "{slug}/{tag} Rec.709 vs Rec.2020 must separate on SDR"
        );

        let out_path = fixtures.scratch.0.join(format!("dev_{slug}_{tag}.png"));
        run_from_args([
            "filmic",
            "develop",
            sdr_src.to_str().expect("utf8"),
            "-o",
            out_path.to_str().expect("utf8"),
            "--grain",
            "0.0",
            "--glass-filter",
            slug,
        ])
        .expect("CLI develop SDR with --glass-filter");
        let cli_pixels = image::open(&out_path)
            .expect("decode SDR PNG")
            .to_rgb8()
            .into_raw();
        assert!(
            max_u8_diff(&cli_pixels, &expected_709.pixels) <= MAX_PARITY_LSB,
            "CLI develop {slug}/{tag} must apply Rec.709 glass matrix"
        );
        assert!(
            max_u8_diff(&cli_pixels, &wrong_2020.pixels) >= MIN_WORKING_DOMAIN_GLASS_DELTA_U8,
            "CLI develop {slug}/{tag} must not apply Rec.2020 glass matrix to SDR"
        );
    }
}

pub fn assert_cli_develop_dng_glass_domain(
    fixtures: &GlassDomainFixtures,
    slug: &str,
    recipes: &GlassDomainRecipes,
) -> (Vec<u8>, Vec<u8>) {
    let expected_dng = develop_raw_or_fallback(
        &fixtures.dng_bytes,
        &recipes.rec_2020,
        None,
        OutputGeometry::Stored,
    )
    .expect("ref DNG 2020")
    .graded;
    let wrong_dng = develop_raw_or_fallback(
        &fixtures.dng_bytes,
        &recipes.wrong_709_on_dng,
        None,
        OutputGeometry::Stored,
    )
    .expect("wrong DNG 709")
    .graded;
    assert!(
        max_u8_diff(&expected_dng.pixels, &wrong_dng.pixels) >= MIN_WORKING_DOMAIN_GLASS_DELTA_U8,
        "{slug} Rec.2020 vs Rec.709 must separate on DNG"
    );
    let dng_out = fixtures.scratch.0.join(format!("dev_{slug}_dng.png"));
    run_from_args([
        "filmic",
        "develop",
        fixtures.dng_path.to_str().expect("utf8"),
        "-o",
        dng_out.to_str().expect("utf8"),
        "--grain",
        "0.0",
        "--glass-filter",
        slug,
    ])
    .expect("CLI develop DNG with --glass-filter");
    let cli_dng_pixels = image::open(&dng_out)
        .expect("decode DNG PNG")
        .to_rgb8()
        .into_raw();
    assert!(
        max_u8_diff(&cli_dng_pixels, &expected_dng.pixels) <= MAX_PARITY_LSB,
        "CLI develop {slug} DNG must apply Rec.2020 glass matrix"
    );
    assert!(
        max_u8_diff(&cli_dng_pixels, &wrong_dng.pixels) >= MIN_WORKING_DOMAIN_GLASS_DELTA_U8,
        "CLI develop {slug} DNG must not apply Rec.709 glass matrix"
    );
    (expected_dng.pixels, wrong_dng.pixels)
}

pub fn assert_cli_batch_mixed_glass_domain(
    fixtures: &GlassDomainFixtures,
    slug: &str,
    recipes: &GlassDomainRecipes,
    expected_dng_pixels: &[u8],
    wrong_dng_pixels: &[u8],
) {
    let batch_dir = fixtures.scratch.0.join(format!("batch_mixed_{slug}"));
    run_from_args([
        "filmic",
        "batch",
        fixtures.sdr_png_path.to_str().expect("utf8"),
        fixtures.dng_path.to_str().expect("utf8"),
        "-o",
        batch_dir.to_str().expect("utf8"),
        "--grain",
        "0.0",
        "--glass-filter",
        slug,
        "--format",
        "png",
        "--overwrite",
        "-j",
        "2",
    ])
    .expect("CLI mixed batch with --glass-filter");
    let batch_sdr = image::open(batch_dir.join("sdr_scene.png"))
        .expect("batch sdr")
        .to_rgb8()
        .into_raw();
    let batch_dng = image::open(batch_dir.join("raw_scene.png"))
        .expect("batch dng")
        .to_rgb8()
        .into_raw();
    let expected_sdr_png = process_gpu_rgb(
        load_input(&fixtures.sdr_png_path).expect("load sdr png"),
        &recipes.rec_709,
    )
    .expect("ref sdr png 709");
    let wrong_sdr_png = process_gpu_rgb(
        load_input(&fixtures.sdr_png_path).expect("load sdr png"),
        &recipes.wrong_2020_on_sdr,
    )
    .expect("wrong sdr png 2020");
    assert!(
        max_u8_diff(&batch_sdr, &expected_sdr_png.pixels) <= MAX_PARITY_LSB,
        "CLI batch {slug} SDR must apply Rec.709 glass matrix"
    );
    assert!(
        max_u8_diff(&batch_sdr, &wrong_sdr_png.pixels) >= MIN_WORKING_DOMAIN_GLASS_DELTA_U8,
        "CLI batch {slug} SDR must not apply Rec.2020 glass matrix"
    );
    assert!(
        max_u8_diff(&batch_dng, expected_dng_pixels) <= MAX_PARITY_LSB,
        "CLI batch {slug} DNG must apply Rec.2020 glass matrix"
    );
    assert!(
        max_u8_diff(&batch_dng, wrong_dng_pixels) >= MIN_WORKING_DOMAIN_GLASS_DELTA_U8,
        "CLI batch {slug} DNG must not apply Rec.709 glass matrix"
    );
}

pub fn assert_framed_single_sdr_glass_domain(
    fixtures: &GlassDomainFixtures,
    slug: &str,
    recipes: &GlassDomainRecipes,
) -> GainMapInnerRect {
    let expected_709 = process_gpu_rgb(
        load_input(&fixtures.sdr_png_path).expect("load sdr png"),
        &recipes.rec_709,
    )
    .expect("ref sdr 709");
    let wrong_2020 = process_gpu_rgb(
        load_input(&fixtures.sdr_png_path).expect("load sdr png"),
        &recipes.wrong_2020_on_sdr,
    )
    .expect("wrong sdr 2020");
    let inner_rect = compute_gallery_white_inner_rect(&expected_709);

    let sdr_out = fixtures
        .scratch
        .0
        .join(format!("framed_dev_{slug}_sdr.png"));
    run_from_args([
        "filmic",
        "develop",
        fixtures.sdr_png_path.to_str().expect("utf8"),
        "-o",
        sdr_out.to_str().expect("utf8"),
        "--grain",
        "0.0",
        "--glass-filter",
        slug,
        "--frame-style",
        "gallery-white",
    ])
    .expect("CLI framed develop SDR with --glass-filter");
    let framed_sdr_img = image::open(&sdr_out)
        .expect("decode framed SDR PNG")
        .to_rgb8();
    assert!(
        framed_sdr_img.width() > TEST_DNG_W && framed_sdr_img.height() > TEST_DNG_H,
        "framed SDR output must include border canvas"
    );
    let inner_sdr = extract_framed_inner_rgb(&framed_sdr_img, inner_rect);
    let diff_709 = max_u8_diff(&inner_sdr, &expected_709.pixels);
    let diff_2020 = max_u8_diff(&inner_sdr, &wrong_2020.pixels);
    assert!(
        diff_709 <= MAX_PARITY_LSB,
        "framed CLI develop {slug} SDR must apply Rec.709 glass matrix (diff_709={diff_709}, diff_2020={diff_2020})"
    );
    assert!(
        diff_2020 >= MIN_WORKING_DOMAIN_GLASS_DELTA_U8,
        "framed CLI develop {slug} SDR must not apply Rec.2020 glass matrix (diff_709={diff_709}, diff_2020={diff_2020})"
    );
    inner_rect
}

pub fn assert_framed_single_dng_glass_domain(
    fixtures: &GlassDomainFixtures,
    slug: &str,
    recipes: &GlassDomainRecipes,
    inner_rect: GainMapInnerRect,
) {
    let expected_dng = develop_raw_or_fallback(
        &fixtures.dng_bytes,
        &recipes.rec_2020,
        None,
        OutputGeometry::Stored,
    )
    .expect("ref dng 2020")
    .graded;
    let wrong_dng = develop_raw_or_fallback(
        &fixtures.dng_bytes,
        &recipes.wrong_709_on_dng,
        None,
        OutputGeometry::Stored,
    )
    .expect("wrong dng 709")
    .graded;
    let dng_out = fixtures
        .scratch
        .0
        .join(format!("framed_dev_{slug}_dng.png"));
    run_from_args([
        "filmic",
        "develop",
        fixtures.dng_path.to_str().expect("utf8"),
        "-o",
        dng_out.to_str().expect("utf8"),
        "--grain",
        "0.0",
        "--glass-filter",
        slug,
        "--frame-style",
        "gallery-white",
    ])
    .expect("CLI framed develop DNG with --glass-filter");
    let framed_dng_img = image::open(&dng_out)
        .expect("decode framed DNG PNG")
        .to_rgb8();
    let inner_dng = extract_framed_inner_rgb(&framed_dng_img, inner_rect);
    assert!(
        max_u8_diff(&inner_dng, &expected_dng.pixels) <= MAX_PARITY_LSB,
        "framed CLI develop {slug} DNG must apply Rec.2020 glass matrix"
    );
    assert!(
        max_u8_diff(&inner_dng, &wrong_dng.pixels) >= MIN_WORKING_DOMAIN_GLASS_DELTA_U8,
        "framed CLI develop {slug} DNG must not apply Rec.709 glass matrix"
    );
}
