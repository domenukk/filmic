//! Cross-platform `gpu-compute` + `wgsl-tmpl` compute kernel suite and execution pipeline for `filmic_engine`.
//!
//! Compiles and executes all Filmic compute shaders (`bayer_calibrate`, `bayer_denoise`, `demosaic`,
//! `passthrough`, `blur`, `blur_buffer`, `frame_transform`, `film_grade_image`, `p010_decode`)
//! against any [`gpu_compute::ComputeDevice`] (`FilmicKernels` / `FilmicComputePipeline`, including
//! native Vulkan and `wgpu` on `wasm32-unknown-unknown`).

pub mod film_sim_uniforms;
pub mod p010_decode;
pub mod push_constants;
mod push_constants_unpack;
pub mod stage3_lens_warp;

use std::sync::Arc;

use gpu_compute::{ComputeDevice, ComputeKernel, KernelId, Result};

pub use self::{p010_decode::*, push_constants::*, stage3_lens_warp::*};
#[cfg(test)]
use crate::recipe::FilmRecipe;
pub(crate) use crate::shaders::shader_bindings::embedded;
use crate::shaders::{
    LazyComputeKernel, LazyKernelCompiler, compile_tier0_passthrough, compile_tier0_rgb8_codec,
    compile_tier1_auto_ca, compile_tier1_bayer_calibrate, compile_tier1_bayer_calibrate_gain_map,
    compile_tier1_bayer_denoise, compile_tier1_bayer_prepare_hlrecon_p0,
    compile_tier1_bayer_prepare_hlrecon_p0_gm, compile_tier1_bayer_prepare_hlrecon_p1,
    compile_tier1_bayer_prepare_hlrecon_p1_gm, compile_tier1_bayer_prepare_hlrecon_p2,
    compile_tier1_bayer_prepare_hlrecon_p2_gm, compile_tier1_blur, compile_tier1_blur_buffer,
    compile_tier1_capture_deconv_rl_p0, compile_tier1_capture_deconv_rl_p1,
    compile_tier1_capture_deconv_rl_p2, compile_tier1_demosaic, compile_tier1_demosaic_rcd,
    compile_tier1_demosaic_rcd_dual, compile_tier1_demosaic_scene_linear,
    compile_tier1_denoise_vst_atrous_p0, compile_tier1_denoise_vst_atrous_p1,
    compile_tier1_film_grade_capture, compile_tier1_film_grade_preview,
    compile_tier1_frame_transform, compile_tier1_luma_histogram,
    compile_tier1_multiscale_pyramid_p0, compile_tier1_multiscale_pyramid_p1,
    compile_tier1_multiscale_pyramid_p2, compile_tier1_multiscale_pyramid_p3,
    compile_tier1_p010_decode, compile_tier1_preview_downsample_rgb8,
    compile_tier1_preview_downsample_rgba, compile_tier1_scopes_accumulate,
    compile_tier1_stage3_lens_warp, kernel_ids,
};
pub use crate::{
    gpu_bayer_calibrate::*,
    gpu_compute_pipeline::*,
    gpu_conversions::*,
    gpu_frame_transform::*,
    shaders::{dialect_for_device, expand_shader_for_dialect},
    tiling::*,
};

/// Spatial halo radius (`2` pixels) of the 5×5 Malvar-He-Cutler demosaic kernel.
pub const DEMOSAIC_HALO_RADIUS: u32 = 2;

/// Spatial halo radius (`4` pixels) of the NLM / bilateral denoise kernel apron.
pub const DENOISE_HALO_RADIUS: u32 = 4;

/// Spatial halo radius (`4` pixels) of the separable Gaussian halation blur kernel (H + V).
pub const BLUR_HALO_RADIUS: u32 = 4;

/// Spatial halo radius (`3` pixels) of the film grade local tonemapping / clarity / CAS kernel.
pub const GRADE_HALO_RADIUS: u32 = 3;

/// Total cumulative spatial halo radius (`13` pixels) required for seamless tiled development.
pub const TOTAL_PIPELINE_HALO_RADIUS: u32 =
    DEMOSAIC_HALO_RADIUS + DENOISE_HALO_RADIUS + BLUR_HALO_RADIUS + GRADE_HALO_RADIUS;

/// Cache key identifying a specialized `film_grade_image` pipeline variant.
#[derive(Hash, Eq, PartialEq, Clone, Copy, Debug)]
pub struct PipelineKey {
    pub log_mode: i32,
    pub lut_enabled: bool,
    pub tonemap_mode: i32,
    pub is_raw: i32,
}

/// Storage binding layout mode for Filmic compute kernels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KernelBindingMode {
    /// Hardware `Image2D` / `Image3D` + `Sampler` bindings (`BUFFER_MODE = false`).
    ImageTexture,
    /// Cross-platform storage buffer bindings (`BUFFER_MODE = true`).
    StorageBuffer,
}

impl KernelBindingMode {
    /// Returns `true` when shaders should bind storage buffers (`BUFFER_MODE = true`).
    #[must_use]
    pub const fn is_buffer_mode(self) -> bool {
        matches!(self, Self::StorageBuffer)
    }

    /// Returns the strongly-typed [`KernelId`] tag for specialized `film_grade_image` compilation in this mode.
    #[must_use]
    pub const fn specialized_film_grade_kernel_id(self) -> KernelId {
        match self {
            Self::ImageTexture => kernel_ids::FILM_GRADE_SPECIALIZED,
            Self::StorageBuffer => kernel_ids::FILM_GRADE_SPECIALIZED_BUFFER,
        }
    }
}

/// Strongly-typed identifier for each Tier-1 lazy compute kernel slot on [`FilmicKernels`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tier1KernelSlot {
    AutoCa,
    BayerCalibrate,
    BayerCalibrateGainMap,
    BayerPrepareHlreconP0,
    BayerPrepareHlreconP0GainMap,
    BayerPrepareHlreconP1,
    BayerPrepareHlreconP1GainMap,
    BayerPrepareHlreconP2,
    BayerPrepareHlreconP2GainMap,
    BayerDenoise,
    Demosaic,
    DemosaicSceneLinear,
    DemosaicRcd,
    DemosaicRcdDual,
    CaptureDeconvRlP0,
    CaptureDeconvRlP1,
    CaptureDeconvRlP2,
    DenoiseVstAtrousP0,
    DenoiseVstAtrousP1,
    MultiscalePyramidP0,
    MultiscalePyramidP1,
    MultiscalePyramidP2,
    MultiscalePyramidP3,
    Blur,
    BlurBuffer,
    FrameTransform,
    PreviewDownsample,
    PreviewDownsampleRgb8,
    ScopesAccumulate,
    Stage3LensWarp,
    P010Decode,
    LumaHistogram,
    FilmGradeCapture,
    FilmGradePreview,
}

impl Tier1KernelSlot {
    /// Total number of Tier-1 lazy compute kernel slots.
    pub const COUNT: usize = 34;

    /// Exhaustive list of all Tier-1 kernel slots in initialization order.
    pub const ALL: [Self; Self::COUNT] = [
        Self::AutoCa,
        Self::BayerCalibrate,
        Self::BayerCalibrateGainMap,
        Self::BayerPrepareHlreconP0,
        Self::BayerPrepareHlreconP0GainMap,
        Self::BayerPrepareHlreconP1,
        Self::BayerPrepareHlreconP1GainMap,
        Self::BayerPrepareHlreconP2,
        Self::BayerPrepareHlreconP2GainMap,
        Self::BayerDenoise,
        Self::Demosaic,
        Self::DemosaicSceneLinear,
        Self::DemosaicRcd,
        Self::DemosaicRcdDual,
        Self::CaptureDeconvRlP0,
        Self::CaptureDeconvRlP1,
        Self::CaptureDeconvRlP2,
        Self::DenoiseVstAtrousP0,
        Self::DenoiseVstAtrousP1,
        Self::MultiscalePyramidP0,
        Self::MultiscalePyramidP1,
        Self::MultiscalePyramidP2,
        Self::MultiscalePyramidP3,
        Self::Blur,
        Self::BlurBuffer,
        Self::FrameTransform,
        Self::PreviewDownsample,
        Self::PreviewDownsampleRgb8,
        Self::ScopesAccumulate,
        Self::Stage3LensWarp,
        Self::P010Decode,
        Self::LumaHistogram,
        Self::FilmGradeCapture,
        Self::FilmGradePreview,
    ];

    const fn spec_raw_and_demosaic(self) -> Option<(KernelId, LazyKernelCompiler)> {
        use LazyKernelCompiler::{ByBufferMode, Fixed};
        match self {
            Self::AutoCa => Some((kernel_ids::AUTO_CA, Fixed(compile_tier1_auto_ca))),
            Self::BayerCalibrate => Some((
                kernel_ids::BAYER_CALIBRATE,
                Fixed(compile_tier1_bayer_calibrate),
            )),
            Self::BayerCalibrateGainMap => Some((
                kernel_ids::BAYER_CALIBRATE_GAIN_MAP,
                Fixed(compile_tier1_bayer_calibrate_gain_map),
            )),
            Self::BayerPrepareHlreconP0 => Some((
                kernel_ids::BAYER_PREPARE_HLRECON_P0,
                Fixed(compile_tier1_bayer_prepare_hlrecon_p0),
            )),
            Self::BayerPrepareHlreconP0GainMap => Some((
                kernel_ids::BAYER_PREPARE_HLRECON_P0_GM,
                Fixed(compile_tier1_bayer_prepare_hlrecon_p0_gm),
            )),
            Self::BayerPrepareHlreconP1 => Some((
                kernel_ids::BAYER_PREPARE_HLRECON_P1,
                Fixed(compile_tier1_bayer_prepare_hlrecon_p1),
            )),
            Self::BayerPrepareHlreconP1GainMap => Some((
                kernel_ids::BAYER_PREPARE_HLRECON_P1_GM,
                Fixed(compile_tier1_bayer_prepare_hlrecon_p1_gm),
            )),
            Self::BayerPrepareHlreconP2 => Some((
                kernel_ids::BAYER_PREPARE_HLRECON_P2,
                Fixed(compile_tier1_bayer_prepare_hlrecon_p2),
            )),
            Self::BayerPrepareHlreconP2GainMap => Some((
                kernel_ids::BAYER_PREPARE_HLRECON_P2_GM,
                Fixed(compile_tier1_bayer_prepare_hlrecon_p2_gm),
            )),
            Self::BayerDenoise => Some((
                kernel_ids::BAYER_DENOISE,
                Fixed(compile_tier1_bayer_denoise),
            )),
            Self::Demosaic => Some((kernel_ids::DEMOSAIC, ByBufferMode(compile_tier1_demosaic))),
            Self::DemosaicSceneLinear => Some((
                kernel_ids::DEMOSAIC_SCENE_LINEAR,
                Fixed(compile_tier1_demosaic_scene_linear),
            )),
            Self::DemosaicRcd => {
                Some((kernel_ids::DEMOSAIC_RCD, Fixed(compile_tier1_demosaic_rcd)))
            }
            Self::DemosaicRcdDual => Some((
                kernel_ids::DEMOSAIC_RCD_DUAL,
                Fixed(compile_tier1_demosaic_rcd_dual),
            )),
            _ => None,
        }
    }

    const fn spec(self) -> (KernelId, LazyKernelCompiler) {
        use LazyKernelCompiler::{ByBufferMode, Fixed};
        if let Some(pair) = self.spec_raw_and_demosaic() {
            return pair;
        }
        match self {
            Self::CaptureDeconvRlP0 => (
                kernel_ids::CAPTURE_DECONV_RL_P0,
                Fixed(compile_tier1_capture_deconv_rl_p0),
            ),
            Self::CaptureDeconvRlP1 => (
                kernel_ids::CAPTURE_DECONV_RL_P1,
                Fixed(compile_tier1_capture_deconv_rl_p1),
            ),
            Self::CaptureDeconvRlP2 => (
                kernel_ids::CAPTURE_DECONV_RL_P2,
                Fixed(compile_tier1_capture_deconv_rl_p2),
            ),
            Self::DenoiseVstAtrousP0 => (
                kernel_ids::DENOISE_VST_ATROUS_P0,
                Fixed(compile_tier1_denoise_vst_atrous_p0),
            ),
            Self::DenoiseVstAtrousP1 => (
                kernel_ids::DENOISE_VST_ATROUS_P1,
                Fixed(compile_tier1_denoise_vst_atrous_p1),
            ),
            Self::MultiscalePyramidP0 => (
                kernel_ids::MULTISCALE_PYRAMID_P0,
                Fixed(compile_tier1_multiscale_pyramid_p0),
            ),
            Self::MultiscalePyramidP1 => (
                kernel_ids::MULTISCALE_PYRAMID_P1,
                Fixed(compile_tier1_multiscale_pyramid_p1),
            ),
            Self::MultiscalePyramidP2 => (
                kernel_ids::MULTISCALE_PYRAMID_P2,
                Fixed(compile_tier1_multiscale_pyramid_p2),
            ),
            Self::MultiscalePyramidP3 => (
                kernel_ids::MULTISCALE_PYRAMID_P3,
                Fixed(compile_tier1_multiscale_pyramid_p3),
            ),
            Self::Blur => (kernel_ids::BLUR, ByBufferMode(compile_tier1_blur)),
            Self::BlurBuffer => (kernel_ids::BLUR_BUFFER, Fixed(compile_tier1_blur_buffer)),
            Self::FrameTransform => (
                kernel_ids::FRAME_TRANSFORM,
                Fixed(compile_tier1_frame_transform),
            ),
            Self::PreviewDownsample => (
                kernel_ids::PREVIEW_DOWNSAMPLE,
                Fixed(compile_tier1_preview_downsample_rgba),
            ),
            Self::PreviewDownsampleRgb8 => (
                kernel_ids::PREVIEW_DOWNSAMPLE_RGB8,
                Fixed(compile_tier1_preview_downsample_rgb8),
            ),
            Self::ScopesAccumulate => (
                kernel_ids::SCOPES_ACCUMULATE,
                Fixed(compile_tier1_scopes_accumulate),
            ),
            Self::Stage3LensWarp => (
                kernel_ids::STAGE3_LENS_WARP,
                Fixed(compile_tier1_stage3_lens_warp),
            ),
            Self::P010Decode => (kernel_ids::P010_DECODE, Fixed(compile_tier1_p010_decode)),
            Self::LumaHistogram => (
                kernel_ids::LUMA_HISTOGRAM,
                Fixed(compile_tier1_luma_histogram),
            ),
            Self::FilmGradePreview => (
                kernel_ids::FILM_GRADE_PREVIEW,
                ByBufferMode(compile_tier1_film_grade_preview),
            ),
            _ => (
                kernel_ids::FILM_GRADE_CAPTURE,
                ByBufferMode(compile_tier1_film_grade_capture),
            ),
        }
    }
}

/// Tiered `gpu-compute` kernels for the Filmic image processing pipeline.
#[derive(Debug, Clone)]
pub struct FilmicKernels {
    /// Pre-demosaic Green-anchored radial polynomial lateral CA correction (`auto_ca.tmpl.wgsl`).
    pub auto_ca: LazyComputeKernel,
    /// Fused DNG black/white-level, WB, highlight reconstruction, and Camera-to-sRGB Bayer calibration (`bayer_calibrate.tmpl.wgsl`).
    pub bayer_calibrate: LazyComputeKernel,
    /// Fused Bayer calibration with 4-plane `OpcodeList2` `GainMap` lens-shading (`bayer_calibrate.tmpl.wgsl`, `GAIN_MAP_ENABLED = true`).
    pub bayer_calibrate_gain_map: LazyComputeKernel,
    /// Scene-linear 4-phase prepare + hot-pixel filter + coarse clip mask (`bayer_prepare_and_hlrecon.tmpl.wgsl`, `PASS_STAGE = 0`).
    pub bayer_prepare_hlrecon_p0: LazyComputeKernel,
    /// Scene-linear 4-phase prepare + `GainMap` (`bayer_prepare_and_hlrecon.tmpl.wgsl`, `PASS_STAGE = 0, GAIN_MAP_ENABLED = true`).
    pub bayer_prepare_hlrecon_p0_gm: LazyComputeKernel,
    /// 3-cell dilated boundary halo chrominance fixed-point reduction (`bayer_prepare_and_hlrecon.tmpl.wgsl`, `PASS_STAGE = 1`).
    pub bayer_prepare_hlrecon_p1: LazyComputeKernel,
    /// 3-cell dilated boundary halo chrominance reduction with `GainMap` (`bayer_prepare_and_hlrecon.tmpl.wgsl`, `PASS_STAGE = 1, GAIN_MAP_ENABLED = true`).
    pub bayer_prepare_hlrecon_p1_gm: LazyComputeKernel,
    /// Cube-root `3x3` CFA Opposed Highlight Reconstruction apply pass (`bayer_prepare_and_hlrecon.tmpl.wgsl`, `PASS_STAGE = 2`).
    pub bayer_prepare_hlrecon_p2: LazyComputeKernel,
    /// Cube-root `3x3` CFA Opposed Highlight Reconstruction apply pass with `GainMap` (`PASS_STAGE = 2, GAIN_MAP_ENABLED = true`).
    pub bayer_prepare_hlrecon_p2_gm: LazyComputeKernel,
    /// Bilateral 5×5 (9×9 span) same-phase Bayer denoiser (`bayer_denoise.tmpl.wgsl`).
    pub bayer_denoise: LazyComputeKernel,
    /// Malvar-He-Cutler 5×5 gradient-corrected demosaicing (`demosaic.tmpl.wgsl`).
    pub demosaic: LazyComputeKernel,
    /// Unbounded scene-linear `f32` Malvar-He-Cutler 5×5 demosaicing (`demosaic.tmpl.wgsl`, `SCENE_LINEAR = true`).
    pub demosaic_scene_linear: LazyComputeKernel,
    /// Workgroup-tiled Ratio Corrected Demosaicing (`demosaic_rcd.tmpl.wgsl`, `DUAL_LMMSE = false`).
    pub demosaic_rcd: LazyComputeKernel,
    /// High-ISO Dual `RCD + Wiener LMMSE` + `3x3` Scharr detail blend (`demosaic_rcd.tmpl.wgsl`, `DUAL_LMMSE = true`).
    pub demosaic_rcd_dual: LazyComputeKernel,
    /// Clip-safe RL capture deconvolution Pass 0 (`capture_deconv_rl.tmpl.wgsl`, `PASS_STAGE = 0`).
    pub capture_deconv_rl_p0: LazyComputeKernel,
    /// Clip-safe RL capture deconvolution Pass 1 (`capture_deconv_rl.tmpl.wgsl`, `PASS_STAGE = 1`).
    pub capture_deconv_rl_p1: LazyComputeKernel,
    /// Clip-safe RL capture deconvolution Pass 2 (`capture_deconv_rl.tmpl.wgsl`, `PASS_STAGE = 2`).
    pub capture_deconv_rl_p2: LazyComputeKernel,
    /// Generalized Anscombe forward VST -> orthonormal `Y0U0V0` (`denoise_vst_atrous.tmpl.wgsl`, `PASS_MODE = 0`).
    pub denoise_vst_atrous_p0: LazyComputeKernel,
    /// Dyadic $B_3$-spline Edge-Avoiding À-Trous wavelet band shrinkage + fused Makitalo-Foi inverse VST (`denoise_vst_atrous.tmpl.wgsl`, `PASS_MODE = 1`).
    pub denoise_vst_atrous_p1: LazyComputeKernel,
    /// 5-octave pyramid `L0` log2-luma & red-transmission extraction + `B3` smooth (`multiscale_pyramid.tmpl.wgsl`, `PASS_MODE = 0`).
    pub multiscale_pyramid_p0: LazyComputeKernel,
    /// 5-octave pyramid `B3`-spline `2x` `REDUCE` pass (`multiscale_pyramid.tmpl.wgsl`, `PASS_MODE = 1`).
    pub multiscale_pyramid_p1: LazyComputeKernel,
    /// 5-octave pyramid Burt-Adelson progressive `EXPAND` & EIGF/halation/Laplacian accumulate (`PASS_MODE = 2`).
    pub multiscale_pyramid_p2: LazyComputeKernel,
    /// 5-octave pyramid linear-light EIGF + Wiener Clarity + 3-bounce Halation apply (`PASS_MODE = 3`).
    pub multiscale_pyramid_p3: LazyComputeKernel,
    /// Linear float buffer to storage image/buffer passthrough (`passthrough.tmpl.wgsl`, Tier 0).
    pub passthrough: Arc<dyn ComputeKernel>,
    /// Packed 24-bit `RGB8` (`u32` words) <-> `RGBA32F` GPU storage buffer codec (`rgb8_codec.tmpl.wgsl`, Tier 0).
    pub rgb8_codec: Arc<dyn ComputeKernel>,
    /// Separable 5-tap Gaussian blur for storage textures (`blur.tmpl.wgsl`).
    pub blur: LazyComputeKernel,
    /// Separable 5-tap Gaussian blur for float4 storage buffers (`blur_buffer.tmpl.wgsl`).
    pub blur_buffer: LazyComputeKernel,
    /// Cross-platform YUV420/BGRA/RGB crop-scale, Log encoding, and video grading (`frame_transform.tmpl.wgsl`).
    pub frame_transform: LazyComputeKernel,
    /// Fused crop, dihedral TIFF orientation, and area-box downsample from `RGBA32F` into packed `RGB8` (`preview_downsample.tmpl.wgsl`, `RGB8_INPUT = false`).
    pub preview_downsample: LazyComputeKernel,
    /// Fused crop, dihedral TIFF orientation, and area-box downsample from packed `RGB8` into packed `RGB8` (`preview_downsample.tmpl.wgsl`, `RGB8_INPUT = true`).
    pub preview_downsample_rgb8: LazyComputeKernel,
    /// Atomic 2D `OKab` vectorscope (`64×64`) & 2D RGB parade (`3×64×64`) accumulator (`scopes_accumulate.tmpl.wgsl`).
    pub scopes_accumulate: LazyComputeKernel,
    /// Fused Stage-3 DNG `FixVignetteRadial`, `WarpRectilinear`/`WarpFisheye`, matrix, crop, and TIFF orientation (`stage3_lens_warp.tmpl.wgsl`).
    pub stage3_lens_warp: LazyComputeKernel,
    /// GPU 10-bit `P010` bilinear 4:2:0 chroma + `ACEScct`/`HLG10`/`AppleLog` decode to `Linear Rec.2020` (`p010_decode.tmpl.wgsl`).
    pub p010_decode: LazyComputeKernel,
    /// Workgroup-privatized 256-bin Rec.709 display luma histogram over `RGBA32F` (`luma_histogram.tmpl.wgsl`).
    pub luma_histogram: LazyComputeKernel,
    /// Unspecialized `film_grade_image.tmpl.wgsl` capture variant (lazy Tier-1 slot; production uses specialized variants).
    pub film_grade_capture: LazyComputeKernel,
    /// Unspecialized `film_grade_image.tmpl.wgsl` preview variant (lazy Tier-1 slot; production uses specialized variants).
    pub film_grade_preview: LazyComputeKernel,
}

impl FilmicKernels {
    /// Number of Tier-0 shaders compiled synchronously on startup (`passthrough` + `rgb8_codec`).
    pub const TIER0_SHADER_COUNT: usize = 2;

    /// Number of Tier-1 lazy compute kernel slots.
    pub const TIER1_SHADER_COUNT: usize = Tier1KernelSlot::COUNT;

    /// Compiles all Filmic compute kernels against `device`.
    ///
    /// # Errors
    ///
    /// Returns a [`gpu_compute::DeviceError`] if shader expansion or pipeline compilation fails.
    pub fn compile(device: &dyn ComputeDevice) -> Result<Self> {
        Self::compile_with_mode(device, KernelBindingMode::ImageTexture)
    }

    /// Compiles all Filmic compute kernels in storage-buffer mode (`BUFFER_MODE = true`).
    ///
    /// # Errors
    ///
    /// Returns a [`gpu_compute::DeviceError`] if shader expansion or pipeline compilation fails.
    pub fn compile_buffer_mode(device: &dyn ComputeDevice) -> Result<Self> {
        Self::compile_with_mode(device, KernelBindingMode::StorageBuffer)
    }

    /// Compiles only Tier-0 utility shaders (`passthrough` and `rgb8_codec`, `2` tiny shaders)
    /// synchronously and defers all Tier-1 capture/effect shaders to [`LazyComputeKernel`] `OnceLock` slots.
    ///
    /// # Errors
    ///
    /// Returns a [`gpu_compute::DeviceError`] if Tier-0 shader compilation fails.
    pub fn compile_tiered(device: &Arc<dyn ComputeDevice>, buffer_mode: bool) -> Result<Self> {
        let passthrough = compile_tier0_passthrough(device.as_ref(), buffer_mode)?;
        let rgb8_codec = compile_tier0_rgb8_codec(device.as_ref())?;
        let lazy = |slot: Tier1KernelSlot| {
            let (id, compiler) = slot.spec();
            LazyComputeKernel::new_lazy(id, Arc::clone(device), buffer_mode, compiler)
        };
        Ok(Self {
            auto_ca: lazy(Tier1KernelSlot::AutoCa),
            bayer_calibrate: lazy(Tier1KernelSlot::BayerCalibrate),
            bayer_calibrate_gain_map: lazy(Tier1KernelSlot::BayerCalibrateGainMap),
            bayer_prepare_hlrecon_p0: lazy(Tier1KernelSlot::BayerPrepareHlreconP0),
            bayer_prepare_hlrecon_p0_gm: lazy(Tier1KernelSlot::BayerPrepareHlreconP0GainMap),
            bayer_prepare_hlrecon_p1: lazy(Tier1KernelSlot::BayerPrepareHlreconP1),
            bayer_prepare_hlrecon_p1_gm: lazy(Tier1KernelSlot::BayerPrepareHlreconP1GainMap),
            bayer_prepare_hlrecon_p2: lazy(Tier1KernelSlot::BayerPrepareHlreconP2),
            bayer_prepare_hlrecon_p2_gm: lazy(Tier1KernelSlot::BayerPrepareHlreconP2GainMap),
            bayer_denoise: lazy(Tier1KernelSlot::BayerDenoise),
            demosaic: lazy(Tier1KernelSlot::Demosaic),
            demosaic_scene_linear: lazy(Tier1KernelSlot::DemosaicSceneLinear),
            demosaic_rcd: lazy(Tier1KernelSlot::DemosaicRcd),
            demosaic_rcd_dual: lazy(Tier1KernelSlot::DemosaicRcdDual),
            capture_deconv_rl_p0: lazy(Tier1KernelSlot::CaptureDeconvRlP0),
            capture_deconv_rl_p1: lazy(Tier1KernelSlot::CaptureDeconvRlP1),
            capture_deconv_rl_p2: lazy(Tier1KernelSlot::CaptureDeconvRlP2),
            denoise_vst_atrous_p0: lazy(Tier1KernelSlot::DenoiseVstAtrousP0),
            denoise_vst_atrous_p1: lazy(Tier1KernelSlot::DenoiseVstAtrousP1),
            multiscale_pyramid_p0: lazy(Tier1KernelSlot::MultiscalePyramidP0),
            multiscale_pyramid_p1: lazy(Tier1KernelSlot::MultiscalePyramidP1),
            multiscale_pyramid_p2: lazy(Tier1KernelSlot::MultiscalePyramidP2),
            multiscale_pyramid_p3: lazy(Tier1KernelSlot::MultiscalePyramidP3),
            passthrough,
            rgb8_codec,
            blur: lazy(Tier1KernelSlot::Blur),
            blur_buffer: lazy(Tier1KernelSlot::BlurBuffer),
            frame_transform: lazy(Tier1KernelSlot::FrameTransform),
            preview_downsample: lazy(Tier1KernelSlot::PreviewDownsample),
            preview_downsample_rgb8: lazy(Tier1KernelSlot::PreviewDownsampleRgb8),
            scopes_accumulate: lazy(Tier1KernelSlot::ScopesAccumulate),
            stage3_lens_warp: lazy(Tier1KernelSlot::Stage3LensWarp),
            p010_decode: lazy(Tier1KernelSlot::P010Decode),
            luma_histogram: lazy(Tier1KernelSlot::LumaHistogram),
            film_grade_capture: lazy(Tier1KernelSlot::FilmGradeCapture),
            film_grade_preview: lazy(Tier1KernelSlot::FilmGradePreview),
        })
    }

    /// Returns a reference to the [`LazyComputeKernel`] for `slot`.
    #[must_use]
    pub const fn tier1_kernel(&self, slot: Tier1KernelSlot) -> &LazyComputeKernel {
        match slot {
            Tier1KernelSlot::AutoCa => &self.auto_ca,
            Tier1KernelSlot::BayerCalibrate => &self.bayer_calibrate,
            Tier1KernelSlot::BayerCalibrateGainMap => &self.bayer_calibrate_gain_map,
            Tier1KernelSlot::BayerPrepareHlreconP0 => &self.bayer_prepare_hlrecon_p0,
            Tier1KernelSlot::BayerPrepareHlreconP0GainMap => &self.bayer_prepare_hlrecon_p0_gm,
            Tier1KernelSlot::BayerPrepareHlreconP1 => &self.bayer_prepare_hlrecon_p1,
            Tier1KernelSlot::BayerPrepareHlreconP1GainMap => &self.bayer_prepare_hlrecon_p1_gm,
            Tier1KernelSlot::BayerPrepareHlreconP2 => &self.bayer_prepare_hlrecon_p2,
            Tier1KernelSlot::BayerPrepareHlreconP2GainMap => &self.bayer_prepare_hlrecon_p2_gm,
            Tier1KernelSlot::BayerDenoise => &self.bayer_denoise,
            Tier1KernelSlot::Demosaic => &self.demosaic,
            Tier1KernelSlot::DemosaicSceneLinear => &self.demosaic_scene_linear,
            Tier1KernelSlot::DemosaicRcd => &self.demosaic_rcd,
            Tier1KernelSlot::DemosaicRcdDual => &self.demosaic_rcd_dual,
            Tier1KernelSlot::CaptureDeconvRlP0 => &self.capture_deconv_rl_p0,
            Tier1KernelSlot::CaptureDeconvRlP1 => &self.capture_deconv_rl_p1,
            Tier1KernelSlot::CaptureDeconvRlP2 => &self.capture_deconv_rl_p2,
            Tier1KernelSlot::DenoiseVstAtrousP0 => &self.denoise_vst_atrous_p0,
            Tier1KernelSlot::DenoiseVstAtrousP1 => &self.denoise_vst_atrous_p1,
            Tier1KernelSlot::MultiscalePyramidP0 => &self.multiscale_pyramid_p0,
            Tier1KernelSlot::MultiscalePyramidP1 => &self.multiscale_pyramid_p1,
            Tier1KernelSlot::MultiscalePyramidP2 => &self.multiscale_pyramid_p2,
            Tier1KernelSlot::MultiscalePyramidP3 => &self.multiscale_pyramid_p3,
            Tier1KernelSlot::Blur => &self.blur,
            Tier1KernelSlot::BlurBuffer => &self.blur_buffer,
            Tier1KernelSlot::FrameTransform => &self.frame_transform,
            Tier1KernelSlot::PreviewDownsample => &self.preview_downsample,
            Tier1KernelSlot::PreviewDownsampleRgb8 => &self.preview_downsample_rgb8,
            Tier1KernelSlot::ScopesAccumulate => &self.scopes_accumulate,
            Tier1KernelSlot::Stage3LensWarp => &self.stage3_lens_warp,
            Tier1KernelSlot::P010Decode => &self.p010_decode,
            Tier1KernelSlot::LumaHistogram => &self.luma_histogram,
            Tier1KernelSlot::FilmGradeCapture => &self.film_grade_capture,
            Tier1KernelSlot::FilmGradePreview => &self.film_grade_preview,
        }
    }

    /// Returns all Tier-1 [`LazyComputeKernel`] slots in initialization order.
    #[must_use]
    pub const fn tier1_kernels(&self) -> [&LazyComputeKernel; Self::TIER1_SHADER_COUNT] {
        [
            self.tier1_kernel(Tier1KernelSlot::AutoCa),
            self.tier1_kernel(Tier1KernelSlot::BayerCalibrate),
            self.tier1_kernel(Tier1KernelSlot::BayerCalibrateGainMap),
            self.tier1_kernel(Tier1KernelSlot::BayerPrepareHlreconP0),
            self.tier1_kernel(Tier1KernelSlot::BayerPrepareHlreconP0GainMap),
            self.tier1_kernel(Tier1KernelSlot::BayerPrepareHlreconP1),
            self.tier1_kernel(Tier1KernelSlot::BayerPrepareHlreconP1GainMap),
            self.tier1_kernel(Tier1KernelSlot::BayerPrepareHlreconP2),
            self.tier1_kernel(Tier1KernelSlot::BayerPrepareHlreconP2GainMap),
            self.tier1_kernel(Tier1KernelSlot::BayerDenoise),
            self.tier1_kernel(Tier1KernelSlot::Demosaic),
            self.tier1_kernel(Tier1KernelSlot::DemosaicSceneLinear),
            self.tier1_kernel(Tier1KernelSlot::DemosaicRcd),
            self.tier1_kernel(Tier1KernelSlot::DemosaicRcdDual),
            self.tier1_kernel(Tier1KernelSlot::CaptureDeconvRlP0),
            self.tier1_kernel(Tier1KernelSlot::CaptureDeconvRlP1),
            self.tier1_kernel(Tier1KernelSlot::CaptureDeconvRlP2),
            self.tier1_kernel(Tier1KernelSlot::DenoiseVstAtrousP0),
            self.tier1_kernel(Tier1KernelSlot::DenoiseVstAtrousP1),
            self.tier1_kernel(Tier1KernelSlot::MultiscalePyramidP0),
            self.tier1_kernel(Tier1KernelSlot::MultiscalePyramidP1),
            self.tier1_kernel(Tier1KernelSlot::MultiscalePyramidP2),
            self.tier1_kernel(Tier1KernelSlot::MultiscalePyramidP3),
            self.tier1_kernel(Tier1KernelSlot::Blur),
            self.tier1_kernel(Tier1KernelSlot::BlurBuffer),
            self.tier1_kernel(Tier1KernelSlot::FrameTransform),
            self.tier1_kernel(Tier1KernelSlot::PreviewDownsample),
            self.tier1_kernel(Tier1KernelSlot::PreviewDownsampleRgb8),
            self.tier1_kernel(Tier1KernelSlot::ScopesAccumulate),
            self.tier1_kernel(Tier1KernelSlot::Stage3LensWarp),
            self.tier1_kernel(Tier1KernelSlot::P010Decode),
            self.tier1_kernel(Tier1KernelSlot::LumaHistogram),
            self.tier1_kernel(Tier1KernelSlot::FilmGradeCapture),
            self.tier1_kernel(Tier1KernelSlot::FilmGradePreview),
        ]
    }

    /// Returns the number of Tier-1 lazy kernel slots currently initialized.
    #[must_use]
    pub fn tier1_initialized_shader_count(&self) -> usize {
        self.tier1_kernels()
            .into_iter()
            .filter(|kernel| kernel.is_initialized())
            .count()
    }

    /// Warms up all Tier-1 capture/effect kernels synchronously.
    pub fn warmup_tier1(&self) {
        for kernel in self.tier1_kernels() {
            kernel.warmup();
        }
    }

    /// Spawns a background `rayon` task to warm up all Tier-1 capture/effect kernels.
    pub fn spawn_tier1_warmup(&self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let kernels = self.clone();
            rayon::spawn(move || {
                kernels.warmup_tier1();
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.warmup_tier1();
        }
    }

    fn compile_with_mode(device: &dyn ComputeDevice, mode: KernelBindingMode) -> Result<Self> {
        let buffer_mode = mode.is_buffer_mode();
        let passthrough = compile_tier0_passthrough(device, buffer_mode)?;
        let rgb8_codec = compile_tier0_rgb8_codec(device)?;
        let eager = |slot: Tier1KernelSlot| -> Result<LazyComputeKernel> {
            let (id, compiler) = slot.spec();
            Ok(LazyComputeKernel::new_eager(
                id,
                compiler.compile(device, buffer_mode)?,
            ))
        };
        let blur_buffer_k = compile_tier1_blur_buffer(device)?;
        let blur_k = if buffer_mode {
            Arc::clone(&blur_buffer_k)
        } else {
            compile_tier1_blur(device, buffer_mode)?
        };
        Ok(Self {
            auto_ca: eager(Tier1KernelSlot::AutoCa)?,
            bayer_calibrate: eager(Tier1KernelSlot::BayerCalibrate)?,
            bayer_calibrate_gain_map: eager(Tier1KernelSlot::BayerCalibrateGainMap)?,
            bayer_prepare_hlrecon_p0: eager(Tier1KernelSlot::BayerPrepareHlreconP0)?,
            bayer_prepare_hlrecon_p0_gm: eager(Tier1KernelSlot::BayerPrepareHlreconP0GainMap)?,
            bayer_prepare_hlrecon_p1: eager(Tier1KernelSlot::BayerPrepareHlreconP1)?,
            bayer_prepare_hlrecon_p1_gm: eager(Tier1KernelSlot::BayerPrepareHlreconP1GainMap)?,
            bayer_prepare_hlrecon_p2: eager(Tier1KernelSlot::BayerPrepareHlreconP2)?,
            bayer_prepare_hlrecon_p2_gm: eager(Tier1KernelSlot::BayerPrepareHlreconP2GainMap)?,
            bayer_denoise: eager(Tier1KernelSlot::BayerDenoise)?,
            demosaic: eager(Tier1KernelSlot::Demosaic)?,
            demosaic_scene_linear: eager(Tier1KernelSlot::DemosaicSceneLinear)?,
            demosaic_rcd: eager(Tier1KernelSlot::DemosaicRcd)?,
            demosaic_rcd_dual: eager(Tier1KernelSlot::DemosaicRcdDual)?,
            capture_deconv_rl_p0: eager(Tier1KernelSlot::CaptureDeconvRlP0)?,
            capture_deconv_rl_p1: eager(Tier1KernelSlot::CaptureDeconvRlP1)?,
            capture_deconv_rl_p2: eager(Tier1KernelSlot::CaptureDeconvRlP2)?,
            denoise_vst_atrous_p0: eager(Tier1KernelSlot::DenoiseVstAtrousP0)?,
            denoise_vst_atrous_p1: eager(Tier1KernelSlot::DenoiseVstAtrousP1)?,
            multiscale_pyramid_p0: eager(Tier1KernelSlot::MultiscalePyramidP0)?,
            multiscale_pyramid_p1: eager(Tier1KernelSlot::MultiscalePyramidP1)?,
            multiscale_pyramid_p2: eager(Tier1KernelSlot::MultiscalePyramidP2)?,
            multiscale_pyramid_p3: eager(Tier1KernelSlot::MultiscalePyramidP3)?,
            passthrough,
            rgb8_codec,
            blur: LazyComputeKernel::new_eager(kernel_ids::BLUR, blur_k),
            blur_buffer: LazyComputeKernel::new_eager(kernel_ids::BLUR_BUFFER, blur_buffer_k),
            frame_transform: eager(Tier1KernelSlot::FrameTransform)?,
            preview_downsample: eager(Tier1KernelSlot::PreviewDownsample)?,
            preview_downsample_rgb8: eager(Tier1KernelSlot::PreviewDownsampleRgb8)?,
            scopes_accumulate: eager(Tier1KernelSlot::ScopesAccumulate)?,
            stage3_lens_warp: eager(Tier1KernelSlot::Stage3LensWarp)?,
            p010_decode: eager(Tier1KernelSlot::P010Decode)?,
            luma_histogram: eager(Tier1KernelSlot::LumaHistogram)?,
            film_grade_capture: eager(Tier1KernelSlot::FilmGradeCapture)?,
            film_grade_preview: eager(Tier1KernelSlot::FilmGradePreview)?,
        })
    }

    /// Compiles a dead-branch-eliminated (`SPECIALIZED = true`) `film_grade_image` kernel for `device`.
    ///
    /// # Errors
    ///
    /// Returns a [`gpu_compute::DeviceError`] if shader compilation fails.
    pub fn compile_specialized_film_grade(
        device: &dyn ComputeDevice,
        is_preview: bool,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
    ) -> Result<Arc<dyn ComputeKernel>> {
        Self::compile_specialized_film_grade_with_mode(
            device,
            is_preview,
            PipelineKey {
                log_mode,
                lut_enabled,
                tonemap_mode,
                is_raw,
            },
            KernelBindingMode::ImageTexture,
        )
    }

    /// Compiles a dead-branch-eliminated (`SPECIALIZED = true`) `film_grade_image` kernel in
    /// `BUFFER_MODE = true` for `ComputeDevice` execution.
    ///
    /// # Errors
    ///
    /// Returns a [`gpu_compute::DeviceError`] if shader compilation fails.
    pub fn compile_specialized_film_grade_buffer_mode(
        device: &dyn ComputeDevice,
        is_preview: bool,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
    ) -> Result<Arc<dyn ComputeKernel>> {
        Self::compile_specialized_film_grade_with_mode(
            device,
            is_preview,
            PipelineKey {
                log_mode,
                lut_enabled,
                tonemap_mode,
                is_raw,
            },
            KernelBindingMode::StorageBuffer,
        )
    }

    fn compile_specialized_film_grade_with_mode(
        device: &dyn ComputeDevice,
        is_preview: bool,
        key: PipelineKey,
        mode: KernelBindingMode,
    ) -> Result<Arc<dyn ComputeKernel>> {
        let params = crate::shaders::specialized_film_grade_params(
            is_preview,
            key.log_mode,
            i32::from(key.lut_enabled),
            key.tonemap_mode,
            key.is_raw,
            mode.is_buffer_mode(),
        );
        crate::shaders::compile_prebaked_or_template(
            device,
            mode.specialized_film_grade_kernel_id(),
            &params.template(),
        )
    }
}

#[cfg(test)]
pub(crate) mod tests;
