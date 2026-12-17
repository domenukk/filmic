//! Hermetic synthetic frame builders, YUV420/P010/BGRA/ARGB adapters, and pixel analyzers for
//! `s81_video_tilt_motion_and_parity_test`.

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use filmic_engine::{
    constants::{LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS, RGBA_CHANNELS},
    native_video_bridge::{
        DecodedFrameFormat, DecodedSampleBits, DecodedTransfer, DecodedYuvMatrix, RawYuvPlane,
        RawYuvPlanes, YuvSampleFormat, develop_decoded_frame_into_planes,
        develop_session::{
            NegativeTransfer, filmic_video_develop_begin, filmic_video_develop_bgra,
            filmic_video_develop_end, filmic_video_develop_p010, rgb10_to_ycbcr10_video,
        },
    },
    recipe::FilmRecipe,
    video_pipeline::{
        LogTransferKind, VideoFrameReframe, VideoGradeKeyframe, VideoGradeTimelineEnvelope,
        encode_linear_rec2020_pixel_to_log_rgb10,
    },
    yuv_preview::YuvPlane,
};

pub const FRAME_W: u32 = 128;
pub const FRAME_H: u32 = 96;
pub const TOTAL_TIMELINE_FRAMES: u64 = 101;
pub const FRAME_START: u64 = 0;
pub const FRAME_Q1: u64 = 25;
pub const FRAME_MID: u64 = 50;
pub const FRAME_Q3: u64 = 75;
pub const FRAME_END: u64 = 100;
pub const KEN_BURNS_FRAMES: [u64; 5] = [FRAME_START, FRAME_Q1, FRAME_MID, FRAME_Q3, FRAME_END];

pub const SKY_RGB_U8: [u8; RGB_CHANNELS] = [224, 218, 202];
pub const GROUND_RGB_U8: [u8; RGB_CHANNELS] = [56, 64, 76];
pub const SKY_REC2020: [f32; RGB_CHANNELS] = [0.68, 0.64, 0.54];
pub const GROUND_REC2020: [f32; RGB_CHANNELS] = [0.09, 0.11, 0.14];

pub const BACKDROP_RGB_U8: [u8; RGB_CHANNELS] = [36, 40, 46];
pub const LANDMARK_RGB_U8: [u8; RGB_CHANNELS] = [242, 236, 220];
pub const BACKDROP_REC2020: [f32; RGB_CHANNELS] = [0.04, 0.045, 0.055];
pub const LANDMARK_REC2020: [f32; RGB_CHANNELS] = [0.82, 0.78, 0.70];
pub const LANDMARK_CENTER_U: f32 = 0.42;
pub const LANDMARK_CENTER_V: f32 = 0.54;
pub const LANDMARK_HALF_RADIUS_PX: i32 = 5;
pub const LANDMARK_LUMA_THRESHOLD: f32 = 135.0;

pub const WARM_SKY_RGB_U8: [u8; RGB_CHANNELS] = [232, 166, 82];
pub const WARM_GROUND_RGB_U8: [u8; RGB_CHANNELS] = [152, 86, 48];
pub const WARM_SKY_REC2020: [f32; RGB_CHANNELS] = [0.72, 0.34, 0.10];
pub const WARM_GROUND_REC2020: [f32; RGB_CHANNELS] = [0.28, 0.11, 0.05];

pub const MID_GREY_RGB_U8: [u8; RGB_CHANNELS] = [136, 136, 136];
pub const MID_GREY_REC2020: [f32; RGB_CHANNELS] = [0.24, 0.24, 0.24];

const OPAQUE_ALPHA_U8: u8 = 0xFF;
const BGRA_B: usize = 0;
const BGRA_G: usize = 1;
const BGRA_R: usize = 2;
const P010_BYTES_PER_SAMPLE: usize = 2;
const P010_CHROMA_PAIR_BYTES: usize = 4;
const P010_MSB_SHIFT: u32 = 6;
const CHROMA_SUBSAMPLE: usize = 2;
const BYTE_MAX_F32: f32 = 255.0;
const CHROMA_MID_F32: f32 = 128.0;
const BT709_KR: f32 = 0.2126;
const BT709_KG: f32 = 0.7152;
const BT709_KB: f32 = 0.0722;
const BT709_CB_DIV: f32 = 1.8556;
const BT709_CR_DIV: f32 = 1.5748;
const EDGE_PROBE_MARGIN_DIVISOR: usize = 8;
const CORNER_PATCH_SIDE: usize = 4;
const CENTER_PATCH_HALF: usize = 8;
const GRAIN_INTERIOR_MARGIN: usize = 16;
const EDGE_SLOPE_FLOOR: f32 = 1.0e-4;
const CENTER_2X_OFFSET_FRAC: f32 = 0.25;

static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

pub struct ScratchDir(pub PathBuf);

impl ScratchDir {
    pub fn new(tag: &str) -> Self {
        let root = std::env::var_os("TMPDIR")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join("filmic-scratch");
        let id = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = root.join(format!("s81_{tag}_{}_{id}", std::process::id()));
        fs::create_dir_all(&dir).expect("create scratch dir");
        Self(dir)
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        if self.0.exists()
            && let Err(err) = fs::remove_dir_all(&self.0)
        {
            log::warn!("failed cleaning scratch dir {}: {err}", self.0.display());
        }
    }
}

pub fn neutral_video_recipe() -> FilmRecipe {
    FilmRecipe {
        smart_awb: false,
        smart_exposure: false,
        film_stock: None,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        halation_amount: 0.0,
        sharpening: 0.0,
        clarity: 0.0,
        contrast: 1.0,
        saturation: 1.0,
        ..FilmRecipe::default()
    }
}

pub fn encode_timeline_recipe_json(
    base: &FilmRecipe,
    keyframes: Vec<VideoGradeKeyframe>,
    total_frames: u64,
    static_reframe: Option<VideoFrameReframe>,
) -> String {
    let base_json = base.to_json().expect("serialize base recipe");
    let mut map: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&base_json).expect("deserialize recipe map");
    let env = VideoGradeTimelineEnvelope {
        video_grade_keyframes: keyframes,
        video_total_frames: total_frames,
        video_crop_zoom: static_reframe.map(|rf| rf.crop_zoom),
        video_pan_x: static_reframe.map(|rf| rf.pan_x),
        video_pan_y: static_reframe.map(|rf| rf.pan_y),
        ..VideoGradeTimelineEnvelope::default()
    };
    let env_val = serde_json::to_value(&env).expect("serialize timeline envelope");
    for (k, v) in env_val.as_object().expect("envelope object") {
        if !v.is_null() {
            map.insert(k.clone(), v.clone());
        }
    }
    serde_json::to_string(&map).expect("serialize merged timeline recipe")
}

pub fn build_horizon_rgb8(width: u32, height: u32, top: [u8; 3], bot: [u8; 3]) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let mid = h / 2;
    let mut out = vec![0_u8; w * h * RGB_CHANNELS];
    for y in 0..h {
        let px = if y < mid { top } else { bot };
        for x in 0..w {
            let off = (y * w + x) * RGB_CHANNELS;
            out[off..off + RGB_CHANNELS].copy_from_slice(&px);
        }
    }
    out
}

pub fn build_horizon_rec2020(
    width: u32,
    height: u32,
    top: [f32; 3],
    bot: [f32; 3],
) -> Vec<[f32; RGB_CHANNELS]> {
    let (w, h) = (width as usize, height as usize);
    let mid = h / 2;
    (0..h)
        .flat_map(|y| std::iter::repeat_n(if y < mid { top } else { bot }, w))
        .collect()
}

pub fn build_checker_grid_rgb8(width: u32, height: u32, period: usize) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let mut out = vec![0_u8; w * h * RGB_CHANNELS];
    for y in 0..h {
        for x in 0..w {
            let cell = ((x / period) + (y / period)).is_multiple_of(2);
            let px = if cell { SKY_RGB_U8 } else { GROUND_RGB_U8 };
            let off = (y * w + x) * RGB_CHANNELS;
            out[off..off + RGB_CHANNELS].copy_from_slice(&px);
        }
    }
    out
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "small synthetic test dimensions (128x96)"
)]
pub fn build_landmark_rgb8(width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let cx = ((width as f32) * LANDMARK_CENTER_U).round() as i32;
    let cy = ((height as f32) * LANDMARK_CENTER_V).round() as i32;
    let mut out = vec![0_u8; w * h * RGB_CHANNELS];
    for y in 0..h {
        for x in 0..w {
            let inside = (x as i32 - cx).abs() <= LANDMARK_HALF_RADIUS_PX
                && (y as i32 - cy).abs() <= LANDMARK_HALF_RADIUS_PX;
            let px = if inside {
                LANDMARK_RGB_U8
            } else {
                BACKDROP_RGB_U8
            };
            let off = (y * w + x) * RGB_CHANNELS;
            out[off..off + RGB_CHANNELS].copy_from_slice(&px);
        }
    }
    out
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "small synthetic test dimensions (128x96)"
)]
pub fn build_landmark_rec2020(width: u32, height: u32) -> Vec<[f32; RGB_CHANNELS]> {
    let (w, h) = (width as usize, height as usize);
    let cx = ((width as f32) * LANDMARK_CENTER_U).round() as i32;
    let cy = ((height as f32) * LANDMARK_CENTER_V).round() as i32;
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let inside = (x as i32 - cx).abs() <= LANDMARK_HALF_RADIUS_PX
                && (y as i32 - cy).abs() <= LANDMARK_HALF_RADIUS_PX;
            out.push(if inside {
                LANDMARK_REC2020
            } else {
                BACKDROP_REC2020
            });
        }
    }
    out
}

pub fn rgb8_to_bgra8(rgb: &[u8]) -> Vec<u8> {
    let mut bgra = Vec::with_capacity((rgb.len() / RGB_CHANNELS) * RGBA_CHANNELS);
    for px in rgb.as_chunks::<RGB_CHANNELS>().0 {
        bgra.extend_from_slice(&[px[2], px[1], px[0], OPAQUE_ALPHA_U8]);
    }
    bgra
}

pub fn bgra8_to_rgb8(bgra: &[u8]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity((bgra.len() / RGBA_CHANNELS) * RGB_CHANNELS);
    for px in bgra.as_chunks::<RGBA_CHANNELS>().0 {
        rgb.extend_from_slice(&[px[BGRA_R], px[BGRA_G], px[BGRA_B]]);
    }
    rgb
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0.0..=255.0 before cast"
)]
pub fn rgb8_to_full_range_i420(rgb: &[u8], width: u32, height: u32) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let (cols, rows) = (width as usize, height as usize);
    let (cw, ch) = (cols / CHROMA_SUBSAMPLE, rows / CHROMA_SUBSAMPLE);
    let mut y_plane = vec![0_u8; cols * rows];
    let mut u_plane = vec![0_u8; cw * ch];
    let mut v_plane = vec![0_u8; cw * ch];
    let to_ycbcr = |px: &[u8]| -> (u8, u8, u8) {
        let (red, green, blue) = (f32::from(px[0]), f32::from(px[1]), f32::from(px[2]));
        let luma = BT709_KR * red + BT709_KG * green + BT709_KB * blue;
        let blue_diff = CHROMA_MID_F32 + (blue - luma) / BT709_CB_DIV;
        let red_diff = CHROMA_MID_F32 + (red - luma) / BT709_CR_DIV;
        (
            luma.round().clamp(0.0, BYTE_MAX_F32) as u8,
            blue_diff.round().clamp(0.0, BYTE_MAX_F32) as u8,
            red_diff.round().clamp(0.0, BYTE_MAX_F32) as u8,
        )
    };
    for row in 0..rows {
        for col in 0..cols {
            let off = (row * cols + col) * RGB_CHANNELS;
            let (luma, blue_c, red_c) = to_ycbcr(&rgb[off..off + RGB_CHANNELS]);
            y_plane[row * cols + col] = luma;
            if row.is_multiple_of(CHROMA_SUBSAMPLE) && col.is_multiple_of(CHROMA_SUBSAMPLE) {
                let ci = (row / CHROMA_SUBSAMPLE) * cw + (col / CHROMA_SUBSAMPLE);
                u_plane[ci] = blue_c;
                v_plane[ci] = red_c;
            }
        }
    }
    (y_plane, u_plane, v_plane)
}

pub fn i420_full_range_to_rgb8(
    y_buf: &[u8],
    u_buf: &[u8],
    v_buf: &[u8],
    width: u32,
    height: u32,
) -> Vec<u8> {
    let (cols, rows) = (width as usize, height as usize);
    let cw = cols / CHROMA_SUBSAMPLE;
    let fmt = DecodedFrameFormat {
        width,
        height,
        bits: DecodedSampleBits::Eight,
        matrix: DecodedYuvMatrix::Bt709,
        full_range: false,
        transfer: DecodedTransfer::Sdr,
        rotation_degrees: 0,
    };
    let mut rgb = vec![0_u8; cols * rows * RGB_CHANNELS];
    let ok = filmic_engine::native_video_bridge::decoded_yuv420_to_rgb_into(
        YuvPlane {
            data: y_buf,
            row_stride: cols,
            pixel_stride: 1,
        },
        YuvPlane {
            data: u_buf,
            row_stride: cw,
            pixel_stride: 1,
        },
        YuvPlane {
            data: v_buf,
            row_stride: cw,
            pixel_stride: 1,
        },
        &fmt,
        &mut rgb,
    );
    assert!(ok, "decode output I420 planes to RGB8");
    rgb
}

pub fn rec2020_to_p010_bytes(
    plane: &[[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    transfer: LogTransferKind,
) -> (Vec<u8>, Vec<u8>) {
    let (w, h) = (width as usize, height as usize);
    let (cw, ch) = (w.div_ceil(CHROMA_SUBSAMPLE), h.div_ceil(CHROMA_SUBSAMPLE));
    let mut y_bytes = vec![0_u8; w * h * P010_BYTES_PER_SAMPLE];
    let mut uv_bytes = vec![0_u8; cw * ch * P010_CHROMA_PAIR_BYTES];
    for row in 0..h {
        for col in 0..w {
            let rgb10 = encode_linear_rec2020_pixel_to_log_rgb10(plane[row * w + col], transfer);
            let [luma10, blue10, red10] = rgb10_to_ycbcr10_video(rgb10);
            let yo = (row * w + col) * P010_BYTES_PER_SAMPLE;
            y_bytes[yo..yo + P010_BYTES_PER_SAMPLE]
                .copy_from_slice(&(luma10 << P010_MSB_SHIFT).to_le_bytes());
            if row.is_multiple_of(CHROMA_SUBSAMPLE) && col.is_multiple_of(CHROMA_SUBSAMPLE) {
                let uvo = ((row / CHROMA_SUBSAMPLE) * cw + (col / CHROMA_SUBSAMPLE))
                    * P010_CHROMA_PAIR_BYTES;
                uv_bytes[uvo..uvo + P010_BYTES_PER_SAMPLE]
                    .copy_from_slice(&(blue10 << P010_MSB_SHIFT).to_le_bytes());
                uv_bytes[uvo + P010_BYTES_PER_SAMPLE..uvo + P010_CHROMA_PAIR_BYTES]
                    .copy_from_slice(&(red10 << P010_MSB_SHIFT).to_le_bytes());
            }
        }
    }
    (y_bytes, uv_bytes)
}

pub fn run_decoded_sdr_frame(
    src_rgb: &[u8],
    width: u32,
    height: u32,
    recipe_json: &str,
    stock_name: Option<&str>,
    frame_index: u64,
) -> Vec<u8> {
    let (y_in, u_in, v_in) = rgb8_to_full_range_i420(src_rgb, width, height);
    let (w, h) = (width as usize, height as usize);
    let (cw, ch) = (w / CHROMA_SUBSAMPLE, h / CHROMA_SUBSAMPLE);
    let (mut y_out, mut u_out, mut v_out) =
        (vec![0_u8; w * h], vec![0_u8; cw * ch], vec![0_u8; cw * ch]);
    let fmt = DecodedFrameFormat {
        width,
        height,
        bits: DecodedSampleBits::Eight,
        matrix: DecodedYuvMatrix::Bt709,
        full_range: true,
        transfer: DecodedTransfer::Sdr,
        rotation_degrees: 0,
    };
    let raw_out = RawYuvPlanes {
        y: RawYuvPlane {
            ptr: y_out.as_mut_ptr(),
            len: y_out.len(),
            row_stride: w,
            pixel_stride: 1,
        },
        u: RawYuvPlane {
            ptr: u_out.as_mut_ptr(),
            len: u_out.len(),
            row_stride: cw,
            pixel_stride: 1,
        },
        v: Some(RawYuvPlane {
            ptr: v_out.as_mut_ptr(),
            len: v_out.len(),
            row_stride: cw,
            pixel_stride: 1,
        }),
    };
    // SAFETY: `y_out`, `u_out`, and `v_out` are disjoint live mutable Vecs matching `len`.
    let ok = unsafe {
        develop_decoded_frame_into_planes(
            [
                YuvPlane {
                    data: &y_in,
                    row_stride: w,
                    pixel_stride: 1,
                },
                YuvPlane {
                    data: &u_in,
                    row_stride: cw,
                    pixel_stride: 1,
                },
                YuvPlane {
                    data: &v_in,
                    row_stride: cw,
                    pixel_stride: 1,
                },
            ],
            &fmt,
            recipe_json,
            stock_name,
            frame_index,
            (width, height, YuvSampleFormat::Sdr8),
            raw_out,
        )
    };
    assert!(ok, "develop_decoded_frame_into_planes SDR succeeded");
    i420_full_range_to_rgb8(&y_out, &u_out, &v_out, width, height)
}

pub fn run_decoded_hlg10_p010_frame(
    src_rec2020: &[[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    recipe_json: &str,
    stock_name: Option<&str>,
    frame_index: u64,
) -> Vec<u8> {
    let (y_in, uv_in) =
        rec2020_to_p010_bytes(src_rec2020, width, height, LogTransferKind::Hlg10Bt2020);
    let (w, h) = (width as usize, height as usize);
    let (cw, ch) = (w / CHROMA_SUBSAMPLE, h / CHROMA_SUBSAMPLE);
    let (mut y_out, mut u_out, mut v_out) =
        (vec![0_u8; w * h], vec![0_u8; cw * ch], vec![0_u8; cw * ch]);
    let uv_stride = cw * P010_CHROMA_PAIR_BYTES;
    let fmt = DecodedFrameFormat {
        width,
        height,
        bits: DecodedSampleBits::TenInSixteen,
        matrix: DecodedYuvMatrix::Bt2020,
        full_range: false,
        transfer: DecodedTransfer::Hlg10Bt2020,
        rotation_degrees: 0,
    };
    let raw_out = RawYuvPlanes {
        y: RawYuvPlane {
            ptr: y_out.as_mut_ptr(),
            len: y_out.len(),
            row_stride: w,
            pixel_stride: 1,
        },
        u: RawYuvPlane {
            ptr: u_out.as_mut_ptr(),
            len: u_out.len(),
            row_stride: cw,
            pixel_stride: 1,
        },
        v: Some(RawYuvPlane {
            ptr: v_out.as_mut_ptr(),
            len: v_out.len(),
            row_stride: cw,
            pixel_stride: 1,
        }),
    };
    // SAFETY: `y_out`, `u_out`, and `v_out` are disjoint live mutable Vecs matching `len`.
    let ok = unsafe {
        develop_decoded_frame_into_planes(
            [
                YuvPlane {
                    data: &y_in,
                    row_stride: w * P010_BYTES_PER_SAMPLE,
                    pixel_stride: P010_BYTES_PER_SAMPLE,
                },
                YuvPlane {
                    data: &uv_in,
                    row_stride: uv_stride,
                    pixel_stride: P010_CHROMA_PAIR_BYTES,
                },
                YuvPlane {
                    data: &uv_in[P010_BYTES_PER_SAMPLE..],
                    row_stride: uv_stride,
                    pixel_stride: P010_CHROMA_PAIR_BYTES,
                },
            ],
            &fmt,
            recipe_json,
            stock_name,
            frame_index,
            (width, height, YuvSampleFormat::Sdr8),
            raw_out,
        )
    };
    assert!(ok, "develop_decoded_frame_into_planes HLG10 P010 succeeded");
    i420_full_range_to_rgb8(&y_out, &u_out, &v_out, width, height)
}

pub fn run_c_abi_bgra_frames(
    src_rgb: &[u8],
    width: u32,
    height: u32,
    recipe_json: &str,
    frames: &[u64],
) -> Vec<Vec<u8>> {
    let src_bgra = rgb8_to_bgra8(src_rgb);
    let stride = (width as usize) * RGBA_CHANNELS;
    // SAFETY: Recipe slice is live UTF-8; returned session is freed once after grading.
    let session = unsafe {
        filmic_video_develop_begin(
            recipe_json.as_ptr(),
            recipe_json.len(),
            std::ptr::null(),
            0,
            NegativeTransfer::Sdr as u32,
            width,
            height,
        )
    };
    assert!(
        !session.is_null(),
        "filmic_video_develop_begin SDR must succeed"
    );
    let mut results = Vec::with_capacity(frames.len());
    for &frame_idx in frames {
        let mut dst = vec![0_u8; src_bgra.len()];
        // SAFETY: `session` is valid; `src_bgra` and `dst` are disjoint valid slices.
        let ok = unsafe {
            filmic_video_develop_bgra(
                session,
                src_bgra.as_ptr(),
                src_bgra.len(),
                stride,
                dst.as_mut_ptr(),
                dst.len(),
                stride,
                frame_idx,
            )
        };
        assert!(ok, "filmic_video_develop_bgra frame {frame_idx} succeeded");
        results.push(bgra8_to_rgb8(&dst));
    }
    // SAFETY: `session` came from `filmic_video_develop_begin` and is dropped once.
    unsafe { filmic_video_develop_end(session) };
    results
}

pub fn run_c_abi_p010_frames(
    src_rec2020: &[[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    recipe_json: &str,
    transfer: NegativeTransfer,
    log_kind: LogTransferKind,
    frames: &[u64],
) -> Vec<Vec<u8>> {
    let (y_in, uv_in) = rec2020_to_p010_bytes(src_rec2020, width, height, log_kind);
    let (w, h) = (width as usize, height as usize);
    let y_stride = w * P010_BYTES_PER_SAMPLE;
    let uv_stride = w.div_ceil(CHROMA_SUBSAMPLE) * P010_CHROMA_PAIR_BYTES;
    let dst_stride = w * RGBA_CHANNELS;
    // SAFETY: Recipe slice is live UTF-8; returned session is freed once after grading.
    let session = unsafe {
        filmic_video_develop_begin(
            recipe_json.as_ptr(),
            recipe_json.len(),
            std::ptr::null(),
            0,
            transfer as u32,
            width,
            height,
        )
    };
    assert!(
        !session.is_null(),
        "filmic_video_develop_begin P010 must succeed"
    );
    let mut results = Vec::with_capacity(frames.len());
    for &frame_idx in frames {
        let mut dst = vec![0_u8; dst_stride * h];
        // SAFETY: `session`, `y_in`, `uv_in`, and `dst` are valid and non-overlapping.
        let ok = unsafe {
            filmic_video_develop_p010(
                session,
                y_in.as_ptr(),
                y_in.len(),
                y_stride,
                uv_in.as_ptr(),
                uv_in.len(),
                uv_stride,
                dst.as_mut_ptr(),
                dst.len(),
                dst_stride,
                frame_idx,
            )
        };
        assert!(ok, "filmic_video_develop_p010 frame {frame_idx} succeeded");
        results.push(bgra8_to_rgb8(&dst));
    }
    // SAFETY: `session` came from `filmic_video_develop_begin` and is dropped once.
    unsafe { filmic_video_develop_end(session) };
    results
}

pub fn pixel_luma(rgb: &[u8], width: u32, x: usize, y: usize) -> f32 {
    let off = (y * (width as usize) + x) * RGB_CHANNELS;
    LUMA_R * f32::from(rgb[off])
        + LUMA_G * f32::from(rgb[off + 1])
        + LUMA_B * f32::from(rgb[off + 2])
}

#[expect(
    clippy::cast_precision_loss,
    reason = "small test image coordinates (<= 128) fit losslessly in f32"
)]
pub fn measure_horizon_tilt_dy(rgb: &[u8], width: u32, height: u32) -> f32 {
    let (w, h) = (width as usize, height as usize);
    let margin = w / EDGE_PROBE_MARGIN_DIVISOR;
    let edge_y = |col: usize| -> f32 {
        let top_l = pixel_luma(rgb, width, col, CORNER_PATCH_SIDE);
        let bot_l = pixel_luma(rgb, width, col, h - 1 - CORNER_PATCH_SIDE);
        let mid_l = f32::midpoint(top_l, bot_l);
        for y in 1..h {
            let prev = pixel_luma(rgb, width, col, y - 1);
            let curr = pixel_luma(rgb, width, col, y);
            if (prev - mid_l) * (curr - mid_l) <= 0.0 {
                let denom = (curr - prev).abs().max(EDGE_SLOPE_FLOOR);
                let frac = ((prev - mid_l).abs() / denom).clamp(0.0, 1.0);
                return ((y - 1) as f32) + frac;
            }
        }
        (h as f32) * 0.5
    };
    edge_y(w - 1 - margin) - edge_y(margin)
}

pub fn min_corner_luma(rgb: &[u8], width: u32, height: u32) -> f32 {
    let (w, h) = (width as usize, height as usize);
    let mut min_l = BYTE_MAX_F32;
    for dy in 0..CORNER_PATCH_SIDE {
        for dx in 0..CORNER_PATCH_SIDE {
            for (x, y) in [
                (dx, dy),
                (w - 1 - dx, dy),
                (dx, h - 1 - dy),
                (w - 1 - dx, h - 1 - dy),
            ] {
                min_l = min_l.min(pixel_luma(rgb, width, x, y));
            }
        }
    }
    min_l
}

#[expect(
    clippy::cast_precision_loss,
    reason = "small test image coordinates and pixel counts fit cleanly in f32"
)]
pub fn measure_landmark_centroid_and_area(
    rgb: &[u8],
    width: u32,
    height: u32,
    threshold: f32,
) -> (f32, f32, usize) {
    let (w, h) = (width as usize, height as usize);
    let (mut sum_x, mut sum_y, mut sum_w, mut count) = (0.0_f32, 0.0_f32, 0.0_f32, 0_usize);
    for y in 0..h {
        for x in 0..w {
            let l = pixel_luma(rgb, width, x, y);
            if l >= threshold {
                let weight = l - threshold + 1.0;
                sum_x += (x as f32) * weight;
                sum_y += (y as f32) * weight;
                sum_w += weight;
                count += 1;
            }
        }
    }
    assert!(
        count > 0,
        "expected visible bright landmark pixels above {threshold}"
    );
    (sum_x / sum_w, sum_y / sum_w, count)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "sample count in 128x96 interior fits losslessly in f32"
)]
pub fn measure_interior_adjacent_grain_diff(rgb: &[u8], width: u32, height: u32) -> f32 {
    let (w, h) = (width as usize, height as usize);
    let mut total = 0.0_f32;
    let mut pairs = 0_usize;
    for y in GRAIN_INTERIOR_MARGIN..(h - GRAIN_INTERIOR_MARGIN) {
        for x in GRAIN_INTERIOR_MARGIN..(w - GRAIN_INTERIOR_MARGIN - 1) {
            let l0 = pixel_luma(rgb, width, x, y);
            let lx = pixel_luma(rgb, width, x + 1, y);
            let ly = pixel_luma(rgb, width, x, y + 1);
            total += (lx - l0).abs() + (ly - l0).abs();
            pairs += 2;
        }
    }
    total / (pairs as f32)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "small patch pixel counts fit losslessly in f32"
)]
pub fn measure_vignette_center_to_corner_drop(rgb: &[u8], width: u32, height: u32) -> f32 {
    let (w, h) = (width as usize, height as usize);
    let (cx, cy) = (w / 2, h / 2);
    let mut center_sum = 0.0_f32;
    let mut center_n = 0_usize;
    for y in (cy - CENTER_PATCH_HALF)..(cy + CENTER_PATCH_HALF) {
        for x in (cx - CENTER_PATCH_HALF)..(cx + CENTER_PATCH_HALF) {
            center_sum += pixel_luma(rgb, width, x, y);
            center_n += 1;
        }
    }
    let mut corner_sum = 0.0_f32;
    let mut corner_n = 0_usize;
    for dy in 0..CORNER_PATCH_SIDE {
        for dx in 0..CORNER_PATCH_SIDE {
            for (x, y) in [
                (dx, dy),
                (w - 1 - dx, dy),
                (dx, h - 1 - dy),
                (w - 1 - dx, h - 1 - dy),
            ] {
                corner_sum += pixel_luma(rgb, width, x, y);
                corner_n += 1;
            }
        }
    }
    (center_sum / (center_n as f32)) - (corner_sum / (corner_n as f32))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "128x96 pixel count fits losslessly in f32"
)]
pub fn mean_channel_spread(rgb: &[u8]) -> f32 {
    let total: f32 = rgb
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .map(|px| {
            let hi = px[0].max(px[1]).max(px[2]);
            let lo = px[0].min(px[1]).min(px[2]);
            f32::from(hi - lo)
        })
        .sum();
    total / ((rgb.len() / RGB_CHANNELS) as f32)
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "small synthetic frame coordinates clamped to [0, dim - 1]"
)]
pub fn simulate_postgrade_2x_bilinear_rgb8(rgb: &[u8], width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let inv_zoom = 0.5_f32;
    let x0 = (width as f32) * CENTER_2X_OFFSET_FRAC;
    let y0 = (height as f32) * CENTER_2X_OFFSET_FRAC;
    let mut out = vec![0_u8; w * h * RGB_CHANNELS];
    for dy in 0..h {
        let sy = (y0 + ((dy as f32) + 0.5) * inv_zoom - 0.5).clamp(0.0, (h - 1) as f32);
        let y0_i = (sy.floor() as usize).min(h - 1);
        let y1_i = (y0_i + 1).min(h - 1);
        let fy = sy - (y0_i as f32);
        for dx in 0..w {
            let sx = (x0 + ((dx as f32) + 0.5) * inv_zoom - 0.5).clamp(0.0, (w - 1) as f32);
            let x0_i = (sx.floor() as usize).min(w - 1);
            let x1_i = (x0_i + 1).min(w - 1);
            let fx = sx - (x0_i as f32);
            let out_o = (dy * w + dx) * RGB_CHANNELS;
            for ch in 0..RGB_CHANNELS {
                let p00 = f32::from(rgb[(y0_i * w + x0_i) * RGB_CHANNELS + ch]);
                let p01 = f32::from(rgb[(y0_i * w + x1_i) * RGB_CHANNELS + ch]);
                let p10 = f32::from(rgb[(y1_i * w + x0_i) * RGB_CHANNELS + ch]);
                let p11 = f32::from(rgb[(y1_i * w + x1_i) * RGB_CHANNELS + ch]);
                let top = p00 * (1.0 - fx) + p01 * fx;
                let bot = p10 * (1.0 - fx) + p11 * fx;
                out[out_o + ch] = (top * (1.0 - fy) + bot * fy)
                    .round()
                    .clamp(0.0, BYTE_MAX_F32) as u8;
            }
        }
    }
    out
}

#[expect(
    clippy::cast_precision_loss,
    reason = "row width fits losslessly in f32"
)]
pub fn row_luma_diff(a: &[u8], b: &[u8], width: u32, row: usize) -> f32 {
    let w = width as usize;
    let sum: f32 = (0..w)
        .map(|x| (pixel_luma(a, width, x, row) - pixel_luma(b, width, x, row)).abs())
        .sum();
    sum / (w as f32)
}
