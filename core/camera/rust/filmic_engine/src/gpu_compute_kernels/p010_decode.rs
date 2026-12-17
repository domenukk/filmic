//! Typed push-constant contract and packing helpers for the GPU 10-bit `P010` bilinear decode
//! compute kernel (`p010_decode.tmpl.wgsl`).

use bytemuck::{Pod, Zeroable};

use crate::video_pipeline::{LogTransferKind, VideoFrameReframe};

/// Workgroup edge size of `p010_decode.tmpl.wgsl` (`16×16`).
pub const P010_DECODE_WG_SIZE: u32 = 16;

/// `P010DecodeUniforms::flags` bit requesting full-range `[0..1023]` instead of video-range.
pub const P010_FLAG_FULL_RANGE: u32 = 1;
/// `P010DecodeUniforms::flags` bit requesting bilinear 4:2:0 chroma upsampling.
pub const P010_FLAG_BILINEAR_CHROMA: u32 = 2;
/// `P010DecodeUniforms::flags` bit 0 of the clockwise quarter-turn rotation field (`90°` CW).
pub const P010_FLAG_ROTATE_90: u32 = 4;
/// `P010DecodeUniforms::flags` bit 1 of the clockwise quarter-turn rotation field (`180°` CW).
pub const P010_FLAG_ROTATE_180: u32 = 8;
/// `P010DecodeUniforms::flags` bit applying the Camera2 `HLG10` BT.2100 OOTF calibration (`Y_s^0.2 * 2.4616`).
pub const P010_FLAG_CAMERA_HLG10_OOTF: u32 = 16;
/// `P010DecodeUniforms::flags` bit swapping semi-planar `CrCb` pairs into `(Cb, Cr)`.
pub const P010_FLAG_SWAP_UV: u32 = 32;
/// `P010DecodeUniforms::flags` bit enabling subpixel bilinear upright `Linear Rec.2020` reframing.
pub const P010_FLAG_REFRAME: u32 = 64;

const P010_ROTATION_FLAG_SHIFT: u32 = 2;
const P010_REFRAME_HALF: f32 = 0.5;
const P010_IDENTITY_INV_ZOOM: f32 = 1.0;
const P010_MIN_REFRAME_DIM: u32 = 2;

/// Clockwise quarter-turn orientation applied inside `p010_decode.tmpl.wgsl` so rotated mobile
/// camera streams unpack directly into upright `Linear Rec.2020` tiles with zero CPU transpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u32)]
pub enum P010Rotation {
    #[default]
    Deg0 = 0,
    Deg90 = 1,
    Deg180 = 2,
    Deg270 = 3,
}

impl P010Rotation {
    /// Converts a clockwise quarter-turn count (`0..4`) into [`P010Rotation`].
    #[must_use]
    pub const fn from_quarter_turns_cw(turns: u8) -> Self {
        match turns % 4 {
            1 => Self::Deg90,
            2 => Self::Deg180,
            3 => Self::Deg270,
            _ => Self::Deg0,
        }
    }

    /// Upright `(width, height)` produced when rotating sensor dimensions `(src_w, src_h)`.
    #[must_use]
    pub const fn upright_dimensions(self, src_w: u32, src_h: u32) -> (u32, u32) {
        match self {
            Self::Deg0 | Self::Deg180 => (src_w, src_h),
            Self::Deg90 | Self::Deg270 => (src_h, src_w),
        }
    }
}

/// Strongly-typed Log transfer selector for [`P010DecodeUniforms`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum P010LogTransfer {
    /// Academy S-2016-001 `ACEScct` (`AP1` -> `Rec.2020`).
    AcesCctAp1 = 1,
    /// ITU-R BT.2100 / BT.2408 `HLG10` (`BT.2020`).
    Hlg10Bt2020 = 2,
    /// `Apple Log` (`BT.2020`).
    AppleLogBt2020 = 3,
}

impl From<LogTransferKind> for P010LogTransfer {
    #[inline]
    fn from(kind: LogTransferKind) -> Self {
        match kind {
            LogTransferKind::AcesCctAp1 => Self::AcesCctAp1,
            LogTransferKind::Hlg10Bt2020 => Self::Hlg10Bt2020,
            LogTransferKind::AppleLogBt2020 => Self::AppleLogBt2020,
        }
    }
}

/// Push-constant payload matching `struct P010DecodeUniforms` in `p010_decode.tmpl.wgsl` (`64` bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct P010DecodeUniforms {
    /// Full video frame width in luma samples.
    pub full_width: u32,
    /// Full video frame height in luma samples.
    pub full_height: u32,
    /// Horizontal tile origin in upright output coordinates.
    pub tile_x: u32,
    /// Vertical tile origin in upright output coordinates.
    pub tile_y: u32,
    /// Output tile width in pixels.
    pub tile_width: u32,
    /// Output tile height in pixels.
    pub tile_height: u32,
    /// Row stride of the P010 `Y` plane in bytes.
    pub y_stride_bytes: u32,
    /// Row stride of the P010 interleaved `CbCr` / `CrCb` plane in bytes.
    pub uv_stride_bytes: u32,
    /// Last valid byte index of `y_words` (inclusive clamp guard).
    pub y_max_byte: u32,
    /// Last valid byte index of `uv_words` (inclusive clamp guard).
    pub uv_max_byte: u32,
    /// [`P010LogTransfer`] discriminant (`1..=3`).
    pub transfer_kind: u32,
    /// Bitmask of `P010_FLAG_*` decode, rotation, `CrCb` swap, and reframe options.
    pub flags: u32,
    /// Horizontal upright crop window origin in pixels (`0.0` when identity).
    pub reframe_x0: f32,
    /// Vertical upright crop window origin in pixels (`0.0` when identity).
    pub reframe_y0: f32,
    /// Inverse zoom scale `1.0 / crop_zoom` (`1.0` when identity).
    pub reframe_inv_zoom: f32,
    /// Explicit 16-byte struct alignment padding (`0.0`).
    pub reframe_pad: f32,
}

const P010_DECODE_UNIFORMS_BYTES: usize = 64;

const _: () = {
    assert!(
        size_of::<P010DecodeUniforms>() == P010_DECODE_UNIFORMS_BYTES,
        "P010DecodeUniforms must be exactly 64 bytes"
    );
    assert!(
        size_of::<P010DecodeUniforms>()
            == size_of::<crate::shaders::shader_bindings::embedded::p010_decode::P010DecodeUniforms>(
            ),
        "P010DecodeUniforms size must match WGSL reflection"
    );
};

/// Semi-planar interleaved chroma pair ordering for `P010` decode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum P010ChromaOrder {
    /// Standard semi-planar `CbCr` (`P010` / `NV12` pair order).
    CbCr,
    /// Swapped semi-planar `CrCb` pair order.
    CrCb,
}

impl P010ChromaOrder {
    /// Maps a boolean `uv_swapped` flag into a strongly-typed [`Self`].
    #[must_use]
    pub const fn from_uv_swapped(uv_swapped: bool) -> Self {
        if uv_swapped { Self::CrCb } else { Self::CbCr }
    }

    /// Returns `true` when chroma pairs are stored as `CrCb`.
    #[must_use]
    pub const fn is_swapped(self) -> bool {
        matches!(self, Self::CrCb)
    }
}

/// Full-frame or tiled P010 decode dispatch descriptor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct P010DecodeParams {
    /// Full video frame dimensions `(width, height)`.
    pub full_dims: (u32, u32),
    /// Tile origin `(tile_x, tile_y)` in upright full-frame coordinates.
    pub tile_origin: (u32, u32),
    /// Tile dimensions `(tile_width, tile_height)` written to `out_pixels`.
    pub tile_dims: (u32, u32),
    /// Byte stride of the `Y` plane.
    pub y_stride_bytes: u32,
    /// Byte stride of the `UV` plane.
    pub uv_stride_bytes: u32,
    /// Total valid byte length of the `Y` plane.
    pub y_byte_len: usize,
    /// Total valid byte length of the `UV` plane.
    pub uv_byte_len: usize,
    /// Log transfer curve.
    pub transfer: P010LogTransfer,
    /// Use full-range `[0..1023]` instead of video-range `[64..940]/[64..960]`.
    pub full_range: bool,
    /// Enable bilinear 4:2:0 chroma upsampling (recommended for production).
    pub bilinear_chroma: bool,
    /// Clockwise quarter-turn rotation from sensor orientation into upright output space.
    pub rotation: P010Rotation,
    /// Apply Camera2 `HLG10` ITU-R BT.2100 OOTF calibration (`Y_s^0.2 * 2.4616`) in shader.
    pub camera_hlg10_ootf: bool,
    /// Interleaved semi-planar chroma pair ordering (`CbCr` vs `CrCb`).
    pub chroma_order: P010ChromaOrder,
    /// Subpixel upright crop & pan reframe applied bilinearly in `Linear Rec.2020`.
    pub reframe: VideoFrameReframe,
}

impl P010DecodeUniforms {
    /// Builds validated push constants for `params`.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "video frame dimensions (< 65536) fit losslessly in f32"
    )]
    pub fn from_params(params: P010DecodeParams) -> Self {
        let mut flags = (params.rotation as u32) << P010_ROTATION_FLAG_SHIFT;
        if params.full_range {
            flags |= P010_FLAG_FULL_RANGE;
        }
        if params.bilinear_chroma {
            flags |= P010_FLAG_BILINEAR_CHROMA;
        }
        if params.camera_hlg10_ootf {
            flags |= P010_FLAG_CAMERA_HLG10_OOTF;
        }
        if params.chroma_order.is_swapped() {
            flags |= P010_FLAG_SWAP_UV;
        }
        let (up_w, up_h) = params
            .rotation
            .upright_dimensions(params.full_dims.0, params.full_dims.1);
        let clean_reframe = params.reframe.sanitized();
        let (win_left, win_top, zoom_recip) = if up_w >= P010_MIN_REFRAME_DIM
            && up_h >= P010_MIN_REFRAME_DIM
            && !clean_reframe.is_identity()
        {
            flags |= P010_FLAG_REFRAME;
            let width_f = up_w as f32;
            let height_f = up_h as f32;
            let inv_zoom = P010_IDENTITY_INV_ZOOM / clean_reframe.crop_zoom;
            let left =
                P010_REFRAME_HALF * (width_f - width_f * inv_zoom) * (1.0 + clean_reframe.pan_x);
            let top =
                P010_REFRAME_HALF * (height_f - height_f * inv_zoom) * (1.0 + clean_reframe.pan_y);
            (left, top, inv_zoom)
        } else {
            (0.0, 0.0, P010_IDENTITY_INV_ZOOM)
        };
        Self {
            full_width: params.full_dims.0,
            full_height: params.full_dims.1,
            tile_x: params.tile_origin.0,
            tile_y: params.tile_origin.1,
            tile_width: params.tile_dims.0,
            tile_height: params.tile_dims.1,
            y_stride_bytes: params.y_stride_bytes,
            uv_stride_bytes: params.uv_stride_bytes,
            y_max_byte: u32::try_from(params.y_byte_len.saturating_sub(1)).unwrap_or(u32::MAX),
            uv_max_byte: u32::try_from(params.uv_byte_len.saturating_sub(1)).unwrap_or(u32::MAX),
            transfer_kind: params.transfer as u32,
            flags,
            reframe_x0: win_left,
            reframe_y0: win_top,
            reframe_inv_zoom: zoom_recip,
            reframe_pad: 0.0,
        }
    }
}

/// Copies an arbitrary little-endian byte plane (with optional trailing 2-byte `Cr` tail for
/// Android `Image.Plane` semi-planar `P010` `U` slices) directly into `dst_words` with zero heap
/// allocations.
pub fn copy_plane_bytes_into_u32_words(
    bytes: &[u8],
    trailing: Option<&[u8]>,
    dst_words: &mut [u32],
) {
    let tail = trailing.unwrap_or(&[]);
    let total_bytes = bytes.len().saturating_add(tail.len());
    let word_count = total_bytes.div_ceil(4).max(1).min(dst_words.len());
    let dst_bytes: &mut [u8] = bytemuck::cast_slice_mut(&mut dst_words[..word_count]);
    let head_len = bytes.len().min(dst_bytes.len());
    dst_bytes[..head_len].copy_from_slice(&bytes[..head_len]);
    let tail_len = tail.len().min(dst_bytes.len().saturating_sub(head_len));
    if tail_len > 0 {
        dst_bytes[head_len..head_len + tail_len].copy_from_slice(&tail[..tail_len]);
    }
    let filled = head_len + tail_len;
    if filled < dst_bytes.len() {
        dst_bytes[filled..].fill(0);
    }
}

/// Packs planar 10-bit `U`/`V` (`pixel_stride == 2`) rows into tightly interleaved semi-planar
/// `P010` `CbCr` pairs (`uv_stride = uv_w * 4`) directly inside `dst_words`.
pub fn copy_planar_uv10_into_u32_words(
    u_plane: &[u8],
    u_stride: usize,
    v_plane: &[u8],
    v_stride: usize,
    (uv_w, uv_h): (usize, usize),
    dst_words: &mut [u32],
) {
    let row_bytes = uv_w.saturating_mul(4);
    let total_bytes = row_bytes.saturating_mul(uv_h);
    let word_count = total_bytes.div_ceil(4).max(1).min(dst_words.len());
    let dst_bytes: &mut [u8] = bytemuck::cast_slice_mut(&mut dst_words[..word_count]);
    for row in 0..uv_h {
        let u_row = row * u_stride;
        let v_row = row * v_stride;
        let dst_row = row * row_bytes;
        for col in 0..uv_w {
            let src_off = col * 2;
            let dst_off = dst_row + col * 4;
            if dst_off + 4 <= dst_bytes.len()
                && u_row + src_off + 2 <= u_plane.len()
                && v_row + src_off + 2 <= v_plane.len()
            {
                dst_bytes[dst_off] = u_plane[u_row + src_off];
                dst_bytes[dst_off + 1] = u_plane[u_row + src_off + 1];
                dst_bytes[dst_off + 2] = v_plane[v_row + src_off];
                dst_bytes[dst_off + 3] = v_plane[v_row + src_off + 1];
            }
        }
    }
}

/// Packs an arbitrary byte plane into 4-byte-aligned little-endian `u32` words for GPU upload.
#[must_use]
pub fn pack_plane_bytes_to_u32_words(bytes: &[u8]) -> Vec<u32> {
    let word_count = bytes.len().div_ceil(4).max(1);
    let mut words = vec![0_u32; word_count];
    copy_plane_bytes_into_u32_words(bytes, None, &mut words);
    words
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::sync::Arc;

    use gpu_compute::{CommandStream, ComputeDevice, TypedBuffer};

    use super::*;
    use crate::{
        gpu_compute_kernels::{FilmicKernels, RgbaPixel},
        native_video_bridge::develop_session::{rgb10_to_ycbcr10_video, ycbcr10_video_to_rgb10},
        video_pipeline::{
            LogTransferKind, build_log_decode_lut, decode_log_rgb10_pixel_to_linear_rec2020,
        },
    };

    fn run_gpu_p010_decode(
        device: &Arc<dyn ComputeDevice>,
        kernels: &FilmicKernels,
        y_bytes: &[u8],
        uv_bytes: &[u8],
        params: P010DecodeParams,
    ) -> Vec<RgbaPixel> {
        let kernel = kernels.p010_decode.kernel().expect("compile p010_decode");
        let y_words = pack_plane_bytes_to_u32_words(y_bytes);
        let uv_words = pack_plane_bytes_to_u32_words(uv_bytes);
        let out_count = (params.tile_dims.0 as usize) * (params.tile_dims.1 as usize);
        let y_buf = TypedBuffer::<u32>::storage_from(device, &y_words).expect("upload y_words");
        let uv_buf = TypedBuffer::<u32>::storage_from(device, &uv_words).expect("upload uv_words");
        let out_buf = TypedBuffer::<RgbaPixel>::storage(device, out_count).expect("alloc out_buf");
        let uniforms = P010DecodeUniforms::from_params(params);
        let mut stream = CommandStream::recording(Arc::clone(device)).expect("record stream");
        stream
            .dispatch_with(
                kernel.as_ref(),
                kernel.grid(params.tile_dims.0, params.tile_dims.1),
                &[&y_buf, &uv_buf, &out_buf],
                bytemuck::bytes_of(&uniforms),
            )
            .expect("dispatch p010_decode");
        stream.submit_and_wait().expect("submit_and_wait");
        drop(stream);
        out_buf
            .with_slice(|pixels| pixels[..out_count].to_vec())
            .expect("read p010 output")
    }

    struct TestP010Fixture {
        width: u32,
        height: u32,
        y_stride: usize,
        uv_stride: usize,
        y_plane: Vec<u8>,
        uv_plane: Vec<u8>,
        src_rgb10: Vec<[u16; 3]>,
    }

    fn build_test_p010_fixture(width: u32, height: u32) -> TestP010Fixture {
        let y_stride = (width as usize) * 2 + 4;
        let uv_stride = ((width as usize) / 2) * 4 + 4;
        let mut y_plane = vec![0_u8; y_stride * (height as usize)];
        let mut uv_plane = vec![0_u8; uv_stride * ((height as usize) / 2)];
        let mut src_rgb10 = vec![[0_u16; 3]; (width * height) as usize];

        for py in 0..height {
            for px in 0..width {
                let block_x = px / 2;
                let block_y = py / 2;
                let red = if block_x < 4 {
                    240 + u16::try_from(block_x * 90).expect("fits")
                } else {
                    880
                };
                let green = 300 + u16::try_from(block_y * 80).expect("fits");
                let blue = if block_x < 4 {
                    760 - u16::try_from(block_x * 60).expect("fits")
                } else {
                    180
                };
                let rgb10 = [red.min(1023), green.min(1023), blue.min(1023)];
                src_rgb10[(py * width + px) as usize] = rgb10;
                let ycc = rgb10_to_ycbcr10_video(rgb10);
                let y_off = (py as usize) * y_stride + (px as usize) * 2;
                y_plane[y_off..y_off + 2].copy_from_slice(&(ycc[0] << 6).to_le_bytes());
                if (px & 1) == 0 && (py & 1) == 0 {
                    let uv_off = ((py / 2) as usize) * uv_stride + ((px / 2) as usize) * 4;
                    uv_plane[uv_off..uv_off + 2].copy_from_slice(&(ycc[1] << 6).to_le_bytes());
                    uv_plane[uv_off + 2..uv_off + 4].copy_from_slice(&(ycc[2] << 6).to_le_bytes());
                }
            }
        }
        TestP010Fixture {
            width,
            height,
            y_stride,
            uv_stride,
            y_plane,
            uv_plane,
            src_rgb10,
        }
    }

    fn cpu_continuous_p010_reference(ycc: [u16; 3], kind: LogTransferKind) -> [f32; 3] {
        let luma_norm = (f32::from(ycc[0]) - 64.0) / 876.0;
        let blue_diff = (f32::from(ycc[1]) - 512.0) / 896.0;
        let red_diff = (f32::from(ycc[2]) - 512.0) / 896.0;
        let rgb_log = [
            (luma_norm + 1.4746 * red_diff).clamp(0.0, 1.0),
            (luma_norm - 0.164_553 * blue_diff - 0.571_353 * red_diff).clamp(0.0, 1.0),
            (luma_norm + 1.8814 * blue_diff).clamp(0.0, 1.0),
        ];
        match kind {
            LogTransferKind::AcesCctAp1 => {
                let ap1 = rgb_log.map(cube_lut::aces_cct_decode);
                let mat = &yuv_log::AP1_TO_REC2020_MATRIX;
                [
                    mat[0][0] * ap1[0] + mat[0][1] * ap1[1] + mat[0][2] * ap1[2],
                    mat[1][0] * ap1[0] + mat[1][1] * ap1[1] + mat[1][2] * ap1[2],
                    mat[2][0] * ap1[0] + mat[2][1] * ap1[1] + mat[2][2] * ap1[2],
                ]
            }
            LogTransferKind::Hlg10Bt2020 => rgb_log.map(yuv_log::decode_hlg_bt2408),
            LogTransferKind::AppleLogBt2020 => rgb_log.map(yuv_log::decode_apple_log_channel),
        }
    }

    fn make_params(
        fixture: &TestP010Fixture,
        tile_origin: (u32, u32),
        tile_dims: (u32, u32),
        transfer: P010LogTransfer,
        bilinear_chroma: bool,
    ) -> P010DecodeParams {
        P010DecodeParams {
            full_dims: (fixture.width, fixture.height),
            tile_origin,
            tile_dims,
            y_stride_bytes: u32::try_from(fixture.y_stride).expect("fits"),
            uv_stride_bytes: u32::try_from(fixture.uv_stride).expect("fits"),
            y_byte_len: fixture.y_plane.len(),
            uv_byte_len: fixture.uv_plane.len(),
            transfer,
            full_range: false,
            bilinear_chroma,
            rotation: P010Rotation::Deg0,
            camera_hlg10_ootf: false,
            chroma_order: P010ChromaOrder::CbCr,
            reframe: VideoFrameReframe::IDENTITY,
        }
    }

    fn verify_transfer_parity(
        device: &Arc<dyn ComputeDevice>,
        kernels: &FilmicKernels,
        fixture: &TestP010Fixture,
        kind: LogTransferKind,
    ) {
        let lut = build_log_decode_lut(kind);
        let params = make_params(
            fixture,
            (0, 0),
            (fixture.width, fixture.height),
            P010LogTransfer::from(kind),
            false,
        );
        let gpu_nearest =
            run_gpu_p010_decode(device, kernels, &fixture.y_plane, &fixture.uv_plane, params);
        let mut max_continuous_rel_diff = 0.0_f32;
        let mut max_lut_rel_diff = 0.0_f32;
        for (idx, (&px_rgb10, &gpu_px)) in
            fixture.src_rgb10.iter().zip(gpu_nearest.iter()).enumerate()
        {
            let ycc = rgb10_to_ycbcr10_video(px_rgb10);
            let exact_cpu = cpu_continuous_p010_reference(ycc, kind);
            let roundtrip_rgb10 = ycbcr10_video_to_rgb10(ycc[0], ycc[1], ycc[2]);
            let cpu_lut = decode_log_rgb10_pixel_to_linear_rec2020(roundtrip_rgb10, kind, &lut);
            for ch in 0..3 {
                let exact_rel = (gpu_px[ch] - exact_cpu[ch]).abs() / exact_cpu[ch].abs().max(1.0);
                let lut_rel = (gpu_px[ch] - cpu_lut[ch]).abs() / cpu_lut[ch].abs().max(1.0);
                max_continuous_rel_diff = max_continuous_rel_diff.max(exact_rel);
                max_lut_rel_diff = max_lut_rel_diff.max(lut_rel);
            }
            assert!(
                (gpu_px[3] - 1.0).abs() < 1e-6,
                "alpha must be 1.0 at pixel {idx}"
            );
        }
        assert!(
            max_continuous_rel_diff < 1e-4,
            "GPU P010 decode {kind:?} diverged from exact continuous reference: max_rel_diff={max_continuous_rel_diff}"
        );
        assert!(
            max_lut_rel_diff < 1e-2,
            "GPU P010 decode {kind:?} exceeded 0.5-LSB quantization delta vs 10-bit LUT: max_rel_diff={max_lut_rel_diff}"
        );
    }

    #[test]
    fn gpu_p010_decode_matches_cpu_log_transfers_and_smooths_bilinear_chroma() {
        let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
            return;
        };
        let device = pipeline.device_arc();
        let kernels = pipeline.kernels();
        let fixture = build_test_p010_fixture(16, 12);

        for kind in [
            LogTransferKind::AcesCctAp1,
            LogTransferKind::Hlg10Bt2020,
            LogTransferKind::AppleLogBt2020,
        ] {
            verify_transfer_parity(&device, kernels, &fixture, kind);
        }

        let full_bilinear_params = make_params(
            &fixture,
            (0, 0),
            (fixture.width, fixture.height),
            P010LogTransfer::Hlg10Bt2020,
            true,
        );
        let full_bilinear = run_gpu_p010_decode(
            &device,
            kernels,
            &fixture.y_plane,
            &fixture.uv_plane,
            full_bilinear_params,
        );
        let left_even = full_bilinear[(2 * fixture.width + 6) as usize][0];
        let mid_odd = full_bilinear[(2 * fixture.width + 7) as usize][0];
        let right_even = full_bilinear[(2 * fixture.width + 8) as usize][0];
        assert!(
            mid_odd > left_even && mid_odd < right_even,
            "bilinear 4:2:0 chroma must interpolate smoothly across step edge: left={left_even} mid={mid_odd} right={right_even}"
        );

        let tile_params = P010DecodeParams {
            tile_origin: (4, 2),
            tile_dims: (8, 6),
            ..full_bilinear_params
        };
        let tile = run_gpu_p010_decode(
            &device,
            kernels,
            &fixture.y_plane,
            &fixture.uv_plane,
            tile_params,
        );
        for ty in 0..6_u32 {
            for tx in 0..8_u32 {
                let got = tile[(ty * 8 + tx) as usize];
                let want = full_bilinear[((ty + 2) * fixture.width + (tx + 4)) as usize];
                assert_eq!(
                    got.map(f32::to_bits),
                    want.map(f32::to_bits),
                    "tiled P010 decode mismatch at ({tx}, {ty})"
                );
            }
        }
    }
}
