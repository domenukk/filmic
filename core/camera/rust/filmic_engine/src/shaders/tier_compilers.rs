//! Build-reflected `ComputeDevice::compile_template` Tier-0 and Tier-1 shader compilers.
//!
//! Every kernel below is compiled with `ComputeDevice::compile_template`, which reflects the
//! bindings, `@workgroup_size`, and push-constant block from the shader itself and memoizes the
//! SPIR-V in `gpu_compute::vulkan::spirv_cache`. Never hand-write those values: a mismatched
//! workgroup size makes `grid()` under-dispatch and leaves image rows unprocessed.

use std::sync::Arc;

use super::{KernelResult, compile_prebaked_or_template, filmic_shaders, kernel_ids};

pub(crate) fn compile_tier0_passthrough(
    device: &dyn gpu_compute::ComputeDevice,
    buffer_mode: bool,
) -> gpu_compute::Result<Arc<dyn gpu_compute::ComputeKernel>> {
    compile_prebaked_or_template(
        device,
        kernel_ids::PASSTHROUGH,
        &filmic_shaders::passthrough::Params { buffer_mode }.template(),
    )
}

pub(crate) fn compile_tier0_rgb8_codec(
    device: &dyn gpu_compute::ComputeDevice,
) -> gpu_compute::Result<Arc<dyn gpu_compute::ComputeKernel>> {
    compile_prebaked_or_template(
        device,
        kernel_ids::RGB8_CODEC,
        &filmic_shaders::rgb8_codec::Params {}.template(),
    )
}

fn compile_film_grade_kernel(
    device: &dyn gpu_compute::ComputeDevice,
    id: gpu_compute::KernelId,
    is_preview: bool,
    buffer_mode: bool,
) -> KernelResult {
    let params = filmic_shaders::film_grade_image::Params::builder()
        .preview(is_preview)
        .buffer_mode(buffer_mode)
        .build();
    compile_prebaked_or_template(device, id, &params.template())
}

pub(crate) fn compile_tier1_film_grade_preview(
    device: &dyn gpu_compute::ComputeDevice,
    buffer_mode: bool,
) -> KernelResult {
    compile_film_grade_kernel(device, kernel_ids::FILM_GRADE_PREVIEW, true, buffer_mode)
}

pub(crate) fn compile_tier1_auto_ca(device: &dyn gpu_compute::ComputeDevice) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::AUTO_CA,
        &filmic_shaders::auto_ca::Params {}.template(),
    )
}

pub(crate) fn compile_tier1_bayer_calibrate(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::BAYER_CALIBRATE,
        &filmic_shaders::bayer_calibrate::Params {
            gain_map_enabled: false,
        }
        .template(),
    )
}

pub(crate) fn compile_tier1_bayer_calibrate_gain_map(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::BAYER_CALIBRATE_GAIN_MAP,
        &filmic_shaders::bayer_calibrate::Params {
            gain_map_enabled: true,
        }
        .template(),
    )
}

fn compile_bayer_prepare_hlrecon_stage(
    device: &dyn gpu_compute::ComputeDevice,
    id: gpu_compute::KernelId,
    pass_stage: i32,
    gain_map_enabled: bool,
) -> KernelResult {
    compile_prebaked_or_template(
        device,
        id,
        &filmic_shaders::bayer_prepare_and_hlrecon::Params {
            gain_map_enabled,
            pass_stage,
        }
        .template(),
    )
}

pub(crate) fn compile_tier1_bayer_prepare_hlrecon_p0(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_bayer_prepare_hlrecon_stage(device, kernel_ids::BAYER_PREPARE_HLRECON_P0, 0, false)
}

pub(crate) fn compile_tier1_bayer_prepare_hlrecon_p0_gm(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_bayer_prepare_hlrecon_stage(device, kernel_ids::BAYER_PREPARE_HLRECON_P0_GM, 0, true)
}

pub(crate) fn compile_tier1_bayer_prepare_hlrecon_p1(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_bayer_prepare_hlrecon_stage(device, kernel_ids::BAYER_PREPARE_HLRECON_P1, 1, false)
}

pub(crate) fn compile_tier1_bayer_prepare_hlrecon_p1_gm(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_bayer_prepare_hlrecon_stage(device, kernel_ids::BAYER_PREPARE_HLRECON_P1_GM, 1, true)
}

pub(crate) fn compile_tier1_bayer_prepare_hlrecon_p2(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_bayer_prepare_hlrecon_stage(device, kernel_ids::BAYER_PREPARE_HLRECON_P2, 2, false)
}

pub(crate) fn compile_tier1_bayer_prepare_hlrecon_p2_gm(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_bayer_prepare_hlrecon_stage(device, kernel_ids::BAYER_PREPARE_HLRECON_P2_GM, 2, true)
}

pub(crate) fn compile_tier1_bayer_denoise(device: &dyn gpu_compute::ComputeDevice) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::BAYER_DENOISE,
        &filmic_shaders::bayer_denoise::Params {}.template(),
    )
}

pub(crate) fn compile_tier1_demosaic(
    device: &dyn gpu_compute::ComputeDevice,
    buffer_mode: bool,
) -> gpu_compute::Result<Arc<dyn gpu_compute::ComputeKernel>> {
    compile_prebaked_or_template(
        device,
        kernel_ids::DEMOSAIC,
        &filmic_shaders::demosaic::Params {
            buffer_mode,
            scene_linear: false,
        }
        .template(),
    )
}

pub(crate) fn compile_tier1_demosaic_scene_linear(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::DEMOSAIC_SCENE_LINEAR,
        &filmic_shaders::demosaic::Params {
            buffer_mode: true,
            scene_linear: true,
        }
        .template(),
    )
}

pub(crate) fn compile_tier1_demosaic_rcd(device: &dyn gpu_compute::ComputeDevice) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::DEMOSAIC_RCD,
        &filmic_shaders::demosaic_rcd::Params { dual_lmmse: false }.template(),
    )
}

pub(crate) fn compile_tier1_demosaic_rcd_dual(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::DEMOSAIC_RCD_DUAL,
        &filmic_shaders::demosaic_rcd::Params { dual_lmmse: true }.template(),
    )
}

fn compile_capture_deconv_rl_stage(
    device: &dyn gpu_compute::ComputeDevice,
    id: gpu_compute::KernelId,
    pass_stage: i32,
) -> KernelResult {
    compile_prebaked_or_template(
        device,
        id,
        &filmic_shaders::capture_deconv_rl::Params { pass_stage }.template(),
    )
}

pub(crate) fn compile_tier1_capture_deconv_rl_p0(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_capture_deconv_rl_stage(device, kernel_ids::CAPTURE_DECONV_RL_P0, 0)
}

pub(crate) fn compile_tier1_capture_deconv_rl_p1(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_capture_deconv_rl_stage(device, kernel_ids::CAPTURE_DECONV_RL_P1, 1)
}

pub(crate) fn compile_tier1_capture_deconv_rl_p2(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_capture_deconv_rl_stage(device, kernel_ids::CAPTURE_DECONV_RL_P2, 2)
}

fn compile_denoise_vst_atrous_stage(
    device: &dyn gpu_compute::ComputeDevice,
    id: gpu_compute::KernelId,
    pass_mode: i32,
) -> KernelResult {
    compile_prebaked_or_template(
        device,
        id,
        &filmic_shaders::denoise_vst_atrous::Params { pass_mode }.template(),
    )
}

pub(crate) fn compile_tier1_denoise_vst_atrous_p0(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_denoise_vst_atrous_stage(device, kernel_ids::DENOISE_VST_ATROUS_P0, 0)
}

pub(crate) fn compile_tier1_denoise_vst_atrous_p1(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_denoise_vst_atrous_stage(device, kernel_ids::DENOISE_VST_ATROUS_P1, 1)
}

fn compile_multiscale_pyramid_stage(
    device: &dyn gpu_compute::ComputeDevice,
    id: gpu_compute::KernelId,
    pass_mode: i32,
) -> KernelResult {
    compile_prebaked_or_template(
        device,
        id,
        &filmic_shaders::multiscale_pyramid::Params { pass_mode }.template(),
    )
}

pub(crate) fn compile_tier1_multiscale_pyramid_p0(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_multiscale_pyramid_stage(device, kernel_ids::MULTISCALE_PYRAMID_P0, 0)
}

pub(crate) fn compile_tier1_multiscale_pyramid_p1(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_multiscale_pyramid_stage(device, kernel_ids::MULTISCALE_PYRAMID_P1, 1)
}

pub(crate) fn compile_tier1_multiscale_pyramid_p2(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_multiscale_pyramid_stage(device, kernel_ids::MULTISCALE_PYRAMID_P2, 2)
}

pub(crate) fn compile_tier1_multiscale_pyramid_p3(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_multiscale_pyramid_stage(device, kernel_ids::MULTISCALE_PYRAMID_P3, 3)
}

pub(crate) fn compile_tier1_guided_dehaze_stage(
    device: &dyn gpu_compute::ComputeDevice,
    pass_mode: i32,
) -> KernelResult {
    let id = match pass_mode {
        0 => kernel_ids::GUIDED_DEHAZE_P0,
        1 => kernel_ids::GUIDED_DEHAZE_P1,
        2 => kernel_ids::GUIDED_DEHAZE_P2,
        3 => kernel_ids::GUIDED_DEHAZE_P3,
        4 => kernel_ids::GUIDED_DEHAZE_P4,
        5 => kernel_ids::GUIDED_DEHAZE_P5,
        6 => kernel_ids::GUIDED_DEHAZE_P6,
        _ => kernel_ids::GUIDED_DEHAZE_P7,
    };
    compile_prebaked_or_template(
        device,
        id,
        &filmic_shaders::guided_dehaze::Params { pass_mode }.template(),
    )
}

pub(crate) fn compile_tier1_local_laplacian_stage(
    device: &dyn gpu_compute::ComputeDevice,
    pass_mode: i32,
) -> KernelResult {
    let id = match pass_mode {
        0 => kernel_ids::LOCAL_LAPLACIAN_P0,
        1 => kernel_ids::LOCAL_LAPLACIAN_P1,
        2 => kernel_ids::LOCAL_LAPLACIAN_P2,
        3 => kernel_ids::LOCAL_LAPLACIAN_P3,
        4 => kernel_ids::LOCAL_LAPLACIAN_P4,
        5 => kernel_ids::LOCAL_LAPLACIAN_P5,
        6 => kernel_ids::LOCAL_LAPLACIAN_P6,
        _ => kernel_ids::LOCAL_LAPLACIAN_P7,
    };
    compile_prebaked_or_template(
        device,
        id,
        &filmic_shaders::local_laplacian::Params { pass_mode }.template(),
    )
}

pub(crate) fn compile_tier1_blur(
    device: &dyn gpu_compute::ComputeDevice,
    buffer_mode: bool,
) -> gpu_compute::Result<Arc<dyn gpu_compute::ComputeKernel>> {
    if buffer_mode {
        return compile_tier1_blur_buffer(device);
    }
    compile_prebaked_or_template(
        device,
        kernel_ids::BLUR,
        &filmic_shaders::blur::Params {}.template(),
    )
}

pub(crate) fn compile_tier1_blur_buffer(device: &dyn gpu_compute::ComputeDevice) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::BLUR_BUFFER,
        &filmic_shaders::blur_buffer::Params {}.template(),
    )
}

pub(crate) fn compile_tier1_frame_transform(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::FRAME_TRANSFORM,
        &filmic_shaders::frame_transform::Params {}.template(),
    )
}

pub(crate) fn compile_tier1_preview_downsample_rgba(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::PREVIEW_DOWNSAMPLE,
        &filmic_shaders::preview_downsample::Params { rgb8_input: false }.template(),
    )
}

pub(crate) fn compile_tier1_preview_downsample_rgb8(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::PREVIEW_DOWNSAMPLE_RGB8,
        &filmic_shaders::preview_downsample::Params { rgb8_input: true }.template(),
    )
}

pub(crate) fn compile_tier1_scopes_accumulate(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::SCOPES_ACCUMULATE,
        &filmic_shaders::scopes_accumulate::Params {}.template(),
    )
}

pub(crate) fn compile_tier1_stage3_lens_warp(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::STAGE3_LENS_WARP,
        &filmic_shaders::stage3_lens_warp::Params {}.template(),
    )
}

pub(crate) fn compile_tier1_p010_decode(device: &dyn gpu_compute::ComputeDevice) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::P010_DECODE,
        &filmic_shaders::p010_decode::Params {}.template(),
    )
}

pub(crate) fn compile_tier1_luma_histogram(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::LUMA_HISTOGRAM,
        &filmic_shaders::luma_histogram::Params {}.template(),
    )
}

pub(crate) fn compile_tier1_advanced_color(
    device: &dyn gpu_compute::ComputeDevice,
    has_slices: bool,
) -> KernelResult {
    let (id, has_slices_i32) = if has_slices {
        (kernel_ids::ADVANCED_COLOR_WITH_SLICES, 1)
    } else {
        (kernel_ids::ADVANCED_COLOR_NO_SLICES, 0)
    };
    compile_prebaked_or_template(
        device,
        id,
        &filmic_shaders::advanced_color_apply::Params {
            has_slices: has_slices_i32,
        }
        .template(),
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn compile_tier1_local_masks_apply(
    device: &dyn gpu_compute::ComputeDevice,
) -> KernelResult {
    compile_prebaked_or_template(
        device,
        kernel_ids::LOCAL_MASKS_APPLY,
        &filmic_shaders::local_masks_apply::Params {}.template(),
    )
}

pub(crate) fn compile_tier1_film_grade_capture(
    device: &dyn gpu_compute::ComputeDevice,
    buffer_mode: bool,
) -> gpu_compute::Result<Arc<dyn gpu_compute::ComputeKernel>> {
    compile_film_grade_kernel(device, kernel_ids::FILM_GRADE_CAPTURE, false, buffer_mode)
}
