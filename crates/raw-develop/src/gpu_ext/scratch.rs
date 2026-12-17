//! Grow-on-demand reusable [`TypedBuffer`] scratch pool and submission helpers for
//! [`super::RawDevelopGpuExtPipeline`].

use std::sync::Arc;

use gpu_compute::{CommandStream, ComputeDevice, TypedBuffer, layout::ShaderType};

use crate::{
    burst_merge::BurstGpuUniforms, ca_defringe::CaDefringeUniforms,
    demosaic_neural::DemosaicNeuralUniforms, denoise_mosaic::MosaicDenoiseUniforms,
};

pub(super) type Vec4F = [f32; 4];
pub(super) type Vec2F = [f32; 2];

pub(super) const MIN_DUMMY_LEN: usize = 1;

#[derive(Default)]
pub(super) struct ExtGpuScratch {
    pub(super) dummy_f: Option<TypedBuffer<f32>>,
    pub(super) dummy_vec4: Option<TypedBuffer<Vec4F>>,
    pub(super) dummy_flow: Option<TypedBuffer<Vec2F>>,
    pub(super) cfa_in: Option<TypedBuffer<f32>>,
    pub(super) cfa_out: Option<TypedBuffer<f32>>,
    pub(super) sb_orig: Option<TypedBuffer<Vec4F>>,
    pub(super) sb_even: Option<TypedBuffer<Vec4F>>,
    pub(super) sb_odd: Option<TypedBuffer<Vec4F>>,
    pub(super) sb_accum: Option<TypedBuffer<Vec4F>>,
    pub(super) denoise_unis: Vec<TypedBuffer<MosaicDenoiseUniforms>>,
    pub(super) neural_weights: Option<TypedBuffer<f32>>,
    pub(super) neural_feat0: Option<TypedBuffer<Vec4F>>,
    pub(super) neural_feat1: Option<TypedBuffer<Vec4F>>,
    pub(super) rgba_in: Option<TypedBuffer<Vec4F>>,
    pub(super) rgba_out: Option<TypedBuffer<Vec4F>>,
    pub(super) neural_uni: Option<TypedBuffer<DemosaicNeuralUniforms>>,
    pub(super) defringe_down: Vec<TypedBuffer<Vec4F>>,
    pub(super) defringe_up: Vec<TypedBuffer<Vec4F>>,
    pub(super) defringe_unis: Vec<TypedBuffer<CaDefringeUniforms>>,
    pub(super) flow_ref_l0: Option<TypedBuffer<f32>>,
    pub(super) flow_tgt_l0: Option<TypedBuffer<f32>>,
    pub(super) flow_out: Option<TypedBuffer<Vec2F>>,
    pub(super) flow_uni: Option<TypedBuffer<BurstGpuUniforms>>,
    pub(super) burst_ref: Option<TypedBuffer<f32>>,
    pub(super) burst_warped: Option<TypedBuffer<Vec4F>>,
    pub(super) burst_wsum: Option<TypedBuffer<f32>>,
    pub(super) burst_wtot: Option<TypedBuffer<f32>>,
    pub(super) burst_out: Option<TypedBuffer<f32>>,
    pub(super) burst_tgts: Vec<TypedBuffer<f32>>,
    pub(super) burst_ref_l0s: Vec<TypedBuffer<f32>>,
    pub(super) burst_tgt_l0s: Vec<TypedBuffer<f32>>,
    pub(super) burst_flows: Vec<TypedBuffer<Vec2F>>,
    pub(super) burst_unis: Vec<TypedBuffer<BurstGpuUniforms>>,
    pub(super) burst_hdr_ref_uni: Option<TypedBuffer<BurstGpuUniforms>>,
    pub(super) burst_norm_uni: Option<TypedBuffer<BurstGpuUniforms>>,
}

pub(super) fn ensure_storage<T: ShaderType + Send + Sync + 'static>(
    slot: &mut Option<TypedBuffer<T>>,
    device: &Arc<dyn ComputeDevice>,
    min_len: usize,
) -> gpu_compute::Result<TypedBuffer<T>> {
    let needed = min_len.max(MIN_DUMMY_LEN);
    if let Some(buf) = slot.as_ref()
        && buf.len() >= needed
    {
        return Ok(buf.clone());
    }
    let buf = TypedBuffer::<T>::storage(device, needed)?;
    *slot = Some(buf.clone());
    Ok(buf)
}

pub(super) fn ensure_storage_vec<T: ShaderType + Send + Sync + 'static>(
    slots: &mut Vec<TypedBuffer<T>>,
    index: usize,
    device: &Arc<dyn ComputeDevice>,
    min_len: usize,
) -> gpu_compute::Result<TypedBuffer<T>> {
    let needed = min_len.max(MIN_DUMMY_LEN);
    if index < slots.len() {
        if slots[index].len() < needed {
            slots[index] = TypedBuffer::<T>::storage(device, needed)?;
        }
        return Ok(slots[index].clone());
    }
    while slots.len() < index {
        slots.push(TypedBuffer::<T>::storage(device, MIN_DUMMY_LEN)?);
    }
    let buf = TypedBuffer::<T>::storage(device, needed)?;
    slots.push(buf.clone());
    Ok(buf)
}

pub(super) fn ensure_uniform<T: ShaderType + Send + Sync + 'static>(
    slot: &mut Option<TypedBuffer<T>>,
    device: &Arc<dyn ComputeDevice>,
    value: &T,
) -> gpu_compute::Result<TypedBuffer<T>> {
    if let Some(buf) = slot.as_ref() {
        buf.write(std::slice::from_ref(value))?;
        return Ok(buf.clone());
    }
    let buf = TypedBuffer::<T>::uniform_from(device, std::slice::from_ref(value))?;
    *slot = Some(buf.clone());
    Ok(buf)
}

pub(super) fn ensure_uniform_vec<T: ShaderType + Send + Sync + 'static>(
    slots: &mut Vec<TypedBuffer<T>>,
    index: usize,
    device: &Arc<dyn ComputeDevice>,
    value: &T,
) -> gpu_compute::Result<TypedBuffer<T>> {
    if index < slots.len() {
        slots[index].write(std::slice::from_ref(value))?;
        return Ok(slots[index].clone());
    }
    while slots.len() < index {
        slots.push(TypedBuffer::<T>::uniform_from(
            device,
            std::slice::from_ref(value),
        )?);
    }
    let buf = TypedBuffer::<T>::uniform_from(device, std::slice::from_ref(value))?;
    slots.push(buf.clone());
    Ok(buf)
}

pub(super) fn raw_err_to_device(err: &crate::RawDevelopError) -> gpu_compute::DeviceError {
    gpu_compute::DeviceError::Unsupported(err.to_string())
}

pub(super) fn bad_arg(msg: &'static str) -> gpu_compute::DeviceError {
    gpu_compute::DeviceError::Unsupported(msg.to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn finish_stream(mut stream: CommandStream) -> gpu_compute::Result<()> {
    stream.submit_and_wait()
}

#[cfg(target_arch = "wasm32")]
pub(super) fn finish_stream(_stream: CommandStream) -> gpu_compute::Result<()> {
    Err(bad_arg(
        "synchronous GPU readback is unavailable on wasm32; use an async CommandStream",
    ))
}
