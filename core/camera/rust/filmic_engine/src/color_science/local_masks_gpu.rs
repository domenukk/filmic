//! `gpu-compute` WGSL dispatcher for `local_masks_apply.tmpl.wgsl` uploading packed `16 B`
//! `#[repr(C)]` [`ColorGuidedAffine`] grids directly to GPU storage buffers.

#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex, Weak};

use bytemuck::{Pod, Zeroable};
use gpu_compute::layout::ShaderType;
#[cfg(not(target_arch = "wasm32"))]
use gpu_compute::{CommandStream, ComputeDevice, ComputeKernel, Dispatch, TypedBuffer};

use super::{
    guided_filter::{ColorGuidedAffine, GuideGridDims},
    local_masks::{CompiledLayer, CompiledMask},
};

const CLARITY_ACTIVITY_EPS: f32 = 1.0e-4;

/// Minimum pixel count (`131,072` = `512×256`) where automatic GPU dispatch amortizes buffer
/// upload/readback over multi-core CPU `rayon`.
pub const LOCAL_MASKS_GPU_MIN_PIXELS: usize = 131_072;

#[cfg(not(target_arch = "wasm32"))]
const WG_SIZE: u32 = 16;

/// Mask-kind discriminant matching `local_masks_apply.tmpl.wgsl`.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuLocalMaskKind {
    /// 3-channel `OKLab` Color Guided Filter affine grid.
    GuidedColor = 0,
    /// Linear feather gradient.
    Linear = 1,
    /// Elliptical radial gradient.
    Radial = 2,
    /// Smooth luminance range mask.
    Luma = 3,
}

/// 128-byte (`8 × vec4`) `#[repr(C)]` uniform buffer matching `LocalMaskLayerGpuParams` in
/// `local_masks_apply.tmpl.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct LocalMaskLayerGpuParams {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Coarse guide grid width (`>= 1`).
    pub guide_width: u32,
    /// Coarse guide grid height (`>= 1`).
    pub guide_height: u32,
    /// Mask kind (`GpuLocalMaskKind as u32`).
    pub mask_kind: u32,
    /// `1` when inverted, else `0`.
    pub invert_flag: u32,
    /// `1` when pixels are in `Linear Rec.2020`, `0` for `Linear sRGB`.
    pub is_rec2020: u32,
    /// `1` when clarity requires sampling `base_luma_grid`.
    pub has_clarity: u32,
    /// `1.0 / (width - 1).max(1)`.
    pub inv_w: f32,
    /// `1.0 / (height - 1).max(1)`.
    pub inv_h: f32,
    /// Layer opacity in `[0, 1]`.
    pub opacity: f32,
    /// Auxiliary scalar (`inv_len_sq` for Linear, `inner_r` for Radial).
    pub aux_param: f32,
    /// Geometric parameter 0.
    pub geom0: f32,
    /// Geometric parameter 1.
    pub geom1: f32,
    /// Geometric parameter 2.
    pub geom2: f32,
    /// Geometric parameter 3.
    pub geom3: f32,
    /// Precomputed `2^exposure_ev`.
    pub exp_gain_at_one: f32,
    /// Red white-balance gain at weight `1.0`.
    pub wb_gain_r: f32,
    /// Green white-balance gain at weight `1.0`.
    pub wb_gain_g: f32,
    /// Blue white-balance gain at weight `1.0`.
    pub wb_gain_b: f32,
    /// Exposure shift in stops.
    pub exposure_ev: f32,
    /// Temperature shift.
    pub temp_shift: f32,
    /// Tint shift.
    pub tint_shift: f32,
    /// Local dehaze strength.
    pub dehaze: f32,
    /// Local shadow recovery.
    pub shadows: f32,
    /// Local highlight roll-off.
    pub highlights: f32,
    /// Local contrast.
    pub contrast: f32,
    /// Local halo-free clarity.
    pub clarity: f32,
    /// Local saturation shift.
    pub saturation: f32,
    /// Feather parameter (Linear mask) / alignment slot 0.
    pub pad0: f32,
    /// Alignment slot 1.
    pub pad1: f32,
    /// Alignment slot 2.
    pub pad2: f32,
}

const _: () = assert!(size_of::<LocalMaskLayerGpuParams>() == 128);

/// Borrowed GPU dispatch payload for one compiled local adjustment layer.
#[derive(Debug)]
pub struct GpuCompiledLayerSlice<'a> {
    /// Uniform parameters for this layer.
    pub params: LocalMaskLayerGpuParams,
    /// Packed `ColorGuidedAffine` slice (`&[ColorGuidedAffine::default()]` for analytic masks).
    pub guided_affine: &'a [ColorGuidedAffine],
}

/// Packs a [`CompiledLayer`] into its 128-byte uniform buffer and borrowed [`ColorGuidedAffine`] slice.
pub(super) fn pack_compiled_layer_for_gpu(
    compiled: &CompiledLayer,
    (width, height): (u32, u32),
    (inv_w, inv_h): (f32, f32),
    is_rec2020: bool,
    fallback_dims: GuideGridDims,
) -> GpuCompiledLayerSlice<'_> {
    let (kind, aux_param, geom0, geom1, geom2, geom3, pad0, guided_affine, guide_dims) =
        match &compiled.mask {
            CompiledMask::GuidedColor(gf) => (
                GpuLocalMaskKind::GuidedColor as u32,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                gf.as_gpu_affine_slice(),
                gf.dims,
            ),
            CompiledMask::Linear {
                ax,
                ay,
                abx,
                aby,
                inv_len_sq,
                feather,
            } => (
                GpuLocalMaskKind::Linear as u32,
                *inv_len_sq,
                *ax,
                *ay,
                *abx,
                *aby,
                *feather,
                &[][..],
                fallback_dims,
            ),
            CompiledMask::Radial {
                cx,
                cy,
                inv_rx,
                inv_ry,
                inner_r,
            } => (
                GpuLocalMaskKind::Radial as u32,
                *inner_r,
                *cx,
                *cy,
                *inv_rx,
                *inv_ry,
                0.0,
                &[][..],
                fallback_dims,
            ),
            CompiledMask::Luma { lo, hi, span } => (
                GpuLocalMaskKind::Luma as u32,
                0.0,
                *lo,
                *hi,
                *span,
                0.0,
                0.0,
                &[][..],
                fallback_dims,
            ),
        };
    let l = &compiled.layer;
    GpuCompiledLayerSlice {
        params: LocalMaskLayerGpuParams {
            width,
            height,
            guide_width: guide_dims.width,
            guide_height: guide_dims.height,
            mask_kind: kind,
            invert_flag: u32::from(l.invert),
            is_rec2020: u32::from(is_rec2020),
            has_clarity: u32::from(l.clarity.abs() > CLARITY_ACTIVITY_EPS),
            inv_w,
            inv_h,
            opacity: l.opacity,
            aux_param,
            geom0,
            geom1,
            geom2,
            geom3,
            exp_gain_at_one: compiled.exp_gain_at_one,
            wb_gain_r: compiled.wb_gains_at_one[0],
            wb_gain_g: compiled.wb_gains_at_one[1],
            wb_gain_b: compiled.wb_gains_at_one[2],
            exposure_ev: l.exposure_ev,
            temp_shift: l.temp_shift,
            tint_shift: l.tint_shift,
            dehaze: l.dehaze,
            shadows: l.shadows,
            highlights: l.highlights,
            contrast: l.contrast,
            clarity: l.clarity,
            saturation: l.saturation,
            pad0,
            pad1: 0.0,
            pad2: 0.0,
        },
        guided_affine,
    }
}

#[cfg(not(target_arch = "wasm32"))]
const MAX_RETAINED_SOFTWARE_SCRATCH_PIXELS: usize = 640 * 480;
#[cfg(not(target_arch = "wasm32"))]
const MAX_RETAINED_HARDWARE_SCRATCH_PIXELS: usize = 2048 * 2048;
#[cfg(not(target_arch = "wasm32"))]
const MAX_RETAINED_GUIDE_CELLS: usize = 512 * 512;
#[cfg(not(target_arch = "wasm32"))]
const MAX_RETAINED_LAYER_BUFS: usize = 8;

#[cfg(not(target_arch = "wasm32"))]
type CachedKernelEntry = (Weak<dyn ComputeDevice>, Arc<dyn ComputeKernel>);

#[cfg(not(target_arch = "wasm32"))]
static CACHED_KERNEL: Mutex<Option<CachedKernelEntry>> = Mutex::new(None);

#[cfg(not(target_arch = "wasm32"))]
fn same_cached_device(weak: &Weak<dyn ComputeDevice>, device: &Arc<dyn ComputeDevice>) -> bool {
    weak.upgrade()
        .is_some_and(|cached| Arc::ptr_eq(&cached, device))
}

#[cfg(not(target_arch = "wasm32"))]
fn cached_local_masks_kernel(device: &Arc<dyn ComputeDevice>) -> Option<Arc<dyn ComputeKernel>> {
    let mut guard = CACHED_KERNEL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((cached_dev, kernel)) = guard.as_ref()
        && same_cached_device(cached_dev, device)
    {
        return Some(Arc::clone(kernel));
    }
    let compiled = match crate::shaders::compile_tier1_local_masks_apply(device.as_ref()) {
        Ok(k) => k,
        Err(err) => {
            log::warn!("local_masks_apply SPIR-V/WGSL compile failed; falling back to CPU: {err}");
            return None;
        }
    };
    crate::shaders::mark_pipeline_cache_dirty();
    *guard = Some((Arc::downgrade(device), Arc::clone(&compiled)));
    Some(compiled)
}

#[cfg(not(target_arch = "wasm32"))]
struct LocalMasksGpuScratch {
    device: Weak<dyn ComputeDevice>,
    pixel_buf: Option<(usize, TypedBuffer<[f32; 4]>)>,
    base_buf: Option<(usize, TypedBuffer<f32>)>,
    layer_aff_bufs: Vec<(usize, TypedBuffer<ColorGuidedAffine>)>,
    layer_uni_bufs: Vec<TypedBuffer<LocalMaskLayerGpuParams>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl LocalMasksGpuScratch {
    fn trim_oversized(&mut self, max_retained_pixels: usize) {
        if self
            .pixel_buf
            .as_ref()
            .is_some_and(|(cap, _)| *cap > max_retained_pixels)
        {
            self.pixel_buf = None;
        }
        if self
            .base_buf
            .as_ref()
            .is_some_and(|(cap, _)| *cap > MAX_RETAINED_GUIDE_CELLS)
        {
            self.base_buf = None;
        }
        self.layer_aff_bufs.truncate(MAX_RETAINED_LAYER_BUFS);
        self.layer_uni_bufs.truncate(MAX_RETAINED_LAYER_BUFS);
        if self
            .layer_aff_bufs
            .iter()
            .any(|(cap, _)| *cap > MAX_RETAINED_GUIDE_CELLS)
        {
            self.layer_aff_bufs.clear();
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
static CACHED_SCRATCH: Mutex<Option<LocalMasksGpuScratch>> = Mutex::new(None);

#[cfg(not(target_arch = "wasm32"))]
fn ensure_local_masks_scratch<'a>(
    guard: &'a mut Option<LocalMasksGpuScratch>,
    device: &Arc<dyn ComputeDevice>,
    total: usize,
    base_len: usize,
    layers: &[GpuCompiledLayerSlice<'_>],
) -> Option<&'a mut LocalMasksGpuScratch> {
    if guard
        .as_ref()
        .is_none_or(|s| !same_cached_device(&s.device, device))
    {
        *guard = Some(LocalMasksGpuScratch {
            device: Arc::downgrade(device),
            pixel_buf: None,
            base_buf: None,
            layer_aff_bufs: Vec::new(),
            layer_uni_bufs: Vec::new(),
        });
    }
    let scratch = guard.as_mut()?;
    if scratch
        .pixel_buf
        .as_ref()
        .is_none_or(|(cap, _)| *cap < total)
    {
        let Ok(buf) = TypedBuffer::<[f32; 4]>::storage(device, total) else {
            log::warn!("local_masks_apply GPU pixel buffer allocation failed");
            return None;
        };
        scratch.pixel_buf = Some((total, buf));
    }
    if scratch
        .base_buf
        .as_ref()
        .is_none_or(|(cap, _)| *cap < base_len)
    {
        let Ok(buf) = TypedBuffer::<f32>::storage(device, base_len) else {
            log::warn!("local_masks_apply GPU base luma buffer allocation failed");
            return None;
        };
        scratch.base_buf = Some((base_len, buf));
    }
    for (idx, layer) in layers.iter().enumerate() {
        let need_aff = layer.guided_affine.len().max(1);
        if idx >= scratch.layer_aff_bufs.len() {
            let Ok(buf) = TypedBuffer::<ColorGuidedAffine>::storage(device, need_aff) else {
                log::warn!("local_masks_apply GPU ColorGuidedAffine buffer allocation failed");
                return None;
            };
            scratch.layer_aff_bufs.push((need_aff, buf));
        } else if scratch.layer_aff_bufs[idx].0 < need_aff {
            let Ok(buf) = TypedBuffer::<ColorGuidedAffine>::storage(device, need_aff) else {
                log::warn!("local_masks_apply GPU ColorGuidedAffine buffer resize failed");
                return None;
            };
            scratch.layer_aff_bufs[idx] = (need_aff, buf);
        }
        if idx >= scratch.layer_uni_bufs.len() {
            let Ok(buf) =
                TypedBuffer::<LocalMaskLayerGpuParams>::uniform_from(device, &[layer.params])
            else {
                log::warn!("local_masks_apply GPU uniform buffer allocation failed");
                return None;
            };
            scratch.layer_uni_bufs.push(buf);
        }
    }
    Some(scratch)
}

#[cfg(not(target_arch = "wasm32"))]
fn validate_gpu_guide_buffers(
    base_luma_grid: &[f32],
    layers: &[GpuCompiledLayerSlice<'_>],
) -> bool {
    for layer in layers {
        let guide_cells = (layer.params.guide_width.max(1) as usize)
            .saturating_mul(layer.params.guide_height.max(1) as usize);
        if (layer.params.has_clarity != 0 && base_luma_grid.len() < guide_cells)
            || (layer.params.mask_kind == GpuLocalMaskKind::GuidedColor as u32
                && layer.guided_affine.len() < guide_cells)
        {
            log::warn!(
                "local_masks_apply GPU guide buffer shorter than guide_width * guide_height"
            );
            return false;
        }
    }
    true
}

#[cfg(not(target_arch = "wasm32"))]
const MAX_LOCAL_MASK_STRIP_PIXELS: usize = 2 * 1024 * 1024;

#[cfg(not(target_arch = "wasm32"))]
#[expect(
    clippy::cast_precision_loss,
    reason = "bounded image row offset (< 65536) is exact in f32"
)]
fn row_offset_f32(row_y: u32) -> f32 {
    row_y as f32
}

#[cfg(not(target_arch = "wasm32"))]
fn upload_local_mask_affines(
    scratch: &LocalMasksGpuScratch,
    base_slice: &[f32],
    layers: &[GpuCompiledLayerSlice<'_>],
) -> bool {
    let Some((_, base_buf)) = scratch.base_buf.as_ref() else {
        return false;
    };
    if let Err(err) = base_buf.write_with(|dst| dst[..base_slice.len()].copy_from_slice(base_slice))
    {
        log::warn!("local_masks_apply GPU base luma upload failed: {err}");
        return false;
    }
    let dummy_affine = [ColorGuidedAffine::default()];
    for (idx, layer) in layers.iter().enumerate() {
        let aff_slice = if layer.guided_affine.is_empty() {
            &dummy_affine[..]
        } else {
            layer.guided_affine
        };
        let (_, aff_buf) = &scratch.layer_aff_bufs[idx];
        if let Err(err) =
            aff_buf.write_with(|dst| dst[..aff_slice.len()].copy_from_slice(aff_slice))
        {
            log::warn!("local_masks_apply GPU affine upload failed: {err}");
            return false;
        }
    }
    true
}

#[cfg(not(target_arch = "wasm32"))]
fn record_local_masks_band_dispatches(
    stream: &mut CommandStream,
    kernel: &dyn ComputeKernel,
    dispatch: Dispatch,
    scratch: &LocalMasksGpuScratch,
    layers: &[GpuCompiledLayerSlice<'_>],
    (row_y, band_h): (u32, u32),
) -> bool {
    let (Some((_, pixel_buf)), Some((_, base_buf))) =
        (scratch.pixel_buf.as_ref(), scratch.base_buf.as_ref())
    else {
        return false;
    };
    let y_off = row_offset_f32(row_y);
    for (idx, layer) in layers.iter().enumerate() {
        let (_, aff_buf) = &scratch.layer_aff_bufs[idx];
        let uni_buf = &scratch.layer_uni_bufs[idx];
        let mut band_params = layer.params;
        band_params.height = band_h;
        band_params.pad1 = y_off;
        if let Err(err) = uni_buf.write_with(|dst| dst[0] = band_params) {
            log::warn!("local_masks_apply GPU uniform upload failed: {err}");
            return false;
        }
        if idx > 0
            && let Err(err) = stream.barrier_compute()
        {
            log::warn!("local_masks_apply GPU compute barrier failed: {err}");
            return false;
        }
        if let Err(err) =
            stream.dispatch(kernel, dispatch, &[pixel_buf, aff_buf, base_buf, uni_buf])
        {
            log::warn!("local_masks_apply GPU dispatch failed: {err}");
            return false;
        }
    }
    true
}

#[cfg(not(target_arch = "wasm32"))]
fn execute_local_masks_gpu_with_scratch(
    scratch_slot: &mut Option<LocalMasksGpuScratch>,
    device: &Arc<dyn ComputeDevice>,
    kernel: &dyn ComputeKernel,
    plane: &mut [[f32; 3]],
    (width, height): (u32, u32),
    base_slice: &[f32],
    layers: &[GpuCompiledLayerSlice<'_>],
) -> bool {
    use rayon::prelude::*;

    let w_usize = width as usize;
    let max_band_rows = u32::try_from((MAX_LOCAL_MASK_STRIP_PIXELS / w_usize.max(1)).max(1))
        .unwrap_or(height)
        .min(height);
    let band_cap = w_usize.saturating_mul(max_band_rows as usize);
    let Some(scratch) =
        ensure_local_masks_scratch(scratch_slot, device, band_cap, base_slice.len(), layers)
    else {
        return false;
    };
    if !upload_local_mask_affines(scratch, base_slice, layers) {
        return false;
    }
    let wg_x = width.div_ceil(WG_SIZE).max(1);
    let mut row_y = 0_u32;
    while row_y < height {
        let band_h = (height - row_y).min(max_band_rows);
        let row_start = (row_y as usize) * w_usize;
        let band_len = (band_h as usize) * w_usize;
        let band_slice = &mut plane[row_start..row_start + band_len];
        let Some((_, pixel_buf)) = scratch.pixel_buf.as_ref() else {
            return false;
        };
        if let Err(err) = pixel_buf.write_with(|dst| {
            dst[..band_len]
                .par_iter_mut()
                .zip(band_slice.par_iter())
                .for_each(|(out_px, &[r, g, b])| *out_px = [r, g, b, 1.0]);
        }) {
            log::warn!("local_masks_apply GPU pixel upload failed: {err}");
            return false;
        }
        let Ok(mut stream) = CommandStream::recording(Arc::clone(device)) else {
            log::warn!("local_masks_apply GPU CommandStream init failed");
            return false;
        };
        let dispatch = Dispatch::xy(wg_x, band_h.div_ceil(WG_SIZE).max(1));
        if !record_local_masks_band_dispatches(
            &mut stream,
            kernel,
            dispatch,
            scratch,
            layers,
            (row_y, band_h),
        ) {
            return false;
        }
        if let Err(err) = stream.submit_and_wait() {
            log::warn!("local_masks_apply GPU submit_and_wait failed: {err}");
            return false;
        }
        if let Err(err) = pixel_buf.with_slice(|src| {
            band_slice
                .par_iter_mut()
                .zip(src[..band_len].par_iter())
                .for_each(|(dst, px)| *dst = [px[0], px[1], px[2]]);
        }) {
            log::warn!("local_masks_apply GPU readback failed: {err}");
            return false;
        }
        row_y += band_h;
    }
    true
}

/// Applies compiled local adjustment layers via the native compute pipeline using persistently
/// mapped buffers. Returns `true` when GPU evaluation completed cleanly, or `false` when no
/// native compute device is available or a guide buffer is undersized.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn try_apply_compiled_local_layers_gpu(
    plane: &mut [[f32; 3]],
    width: u32,
    height: u32,
    base_luma_grid: &[f32],
    layers: &[GpuCompiledLayerSlice<'_>],
) -> bool {
    let total = (width as usize).saturating_mul(height as usize);
    if total == 0
        || plane.len() < total
        || layers.is_empty()
        || !validate_gpu_guide_buffers(base_luma_grid, layers)
    {
        return false;
    }
    let Some((device, _backend)) = crate::pipeline::grading::shared_compute_device() else {
        return false;
    };
    if !crate::pipeline::grading::is_hardware_gpu_device(device.as_ref()) {
        return false;
    }
    run_compiled_local_layers_on_device(
        &device,
        plane,
        (width, height),
        base_luma_grid,
        layers,
        MAX_RETAINED_HARDWARE_SCRATCH_PIXELS,
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn try_apply_compiled_local_layers_any_vulkan(
    plane: &mut [[f32; 3]],
    width: u32,
    height: u32,
    base_luma_grid: &[f32],
    layers: &[GpuCompiledLayerSlice<'_>],
) -> bool {
    let total = (width as usize).saturating_mul(height as usize);
    if total == 0
        || plane.len() < total
        || layers.is_empty()
        || !validate_gpu_guide_buffers(base_luma_grid, layers)
    {
        return false;
    }
    let Some((device, _backend)) = crate::pipeline::grading::shared_compute_device() else {
        return false;
    };
    let max_retained = if crate::pipeline::grading::is_hardware_gpu_device(device.as_ref()) {
        MAX_RETAINED_HARDWARE_SCRATCH_PIXELS
    } else {
        MAX_RETAINED_SOFTWARE_SCRATCH_PIXELS
    };
    run_compiled_local_layers_on_device(
        &device,
        plane,
        (width, height),
        base_luma_grid,
        layers,
        max_retained,
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn run_compiled_local_layers_on_device(
    device: &Arc<dyn ComputeDevice>,
    plane: &mut [[f32; 3]],
    dims: (u32, u32),
    base_luma_grid: &[f32],
    layers: &[GpuCompiledLayerSlice<'_>],
    max_retained_pixels: usize,
) -> bool {
    let Some(kernel) = cached_local_masks_kernel(device) else {
        return false;
    };
    let base_slice = if base_luma_grid.is_empty() {
        &[0.0_f32][..]
    } else {
        base_luma_grid
    };
    let mut scratch_slot = CACHED_SCRATCH
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    let ok = execute_local_masks_gpu_with_scratch(
        &mut scratch_slot,
        device,
        kernel.as_ref(),
        plane,
        dims,
        base_slice,
        layers,
    );
    if let Some(mut scratch) = scratch_slot {
        scratch.trim_oversized(max_retained_pixels);
        let mut guard = CACHED_SCRATCH
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.is_none() {
            *guard = Some(scratch);
        }
    }
    ok
}

#[cfg(target_arch = "wasm32")]
pub(super) fn try_apply_compiled_local_layers_any_vulkan(
    _plane: &mut [[f32; 3]],
    _width: u32,
    _height: u32,
    _base_luma_grid: &[f32],
    _layers: &[GpuCompiledLayerSlice<'_>],
) -> bool {
    false
}

/// Always returns `false` on `wasm32` where synchronous GPU readback is unsupported.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn try_apply_compiled_local_layers_gpu(
    _plane: &mut [[f32; 3]],
    _width: u32,
    _height: u32,
    _base_luma_grid: &[f32],
    _layers: &[GpuCompiledLayerSlice<'_>],
) -> bool {
    false
}

const OVERLAY_TINT_RGB: [f32; 3] = [0.96, 0.42, 0.14];
const OVERLAY_MAX_ALPHA: f32 = 0.56;
const OVERLAY_RGB_CHANNELS: usize = 3;

/// Exact pre-grade mask alpha buffer (`1 byte/pixel`) captured before local EV/dehaze edits so
/// preview-only `Show Mask` overlays always match the untouched RAW/source mask 1:1.
#[derive(Debug, Clone)]
pub struct PregradeMaskOverlay {
    /// Source width in pixels.
    pub width: u32,
    /// Source height in pixels.
    pub height: u32,
    /// Per-pixel max overlay alpha (`0..=255` mapped to `[0.0, 1.0]`).
    pub alpha: Vec<u8>,
}

/// Blends a pre-captured [`PregradeMaskOverlay`] onto a graded `RGB8` preview buffer in parallel.
pub fn apply_pregrade_mask_overlay_to_rgb8_in_place(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    overlay: &PregradeMaskOverlay,
) {
    let total = (width as usize).saturating_mul(height as usize);
    if overlay.width != width
        || overlay.height != height
        || overlay.alpha.len() < total
        || rgb.len() < total.saturating_mul(OVERLAY_RGB_CHANNELS)
    {
        return;
    }
    let blend_pixel = |(px, &raw_a): (&mut [u8], &u8)| {
        if raw_a <= 2 {
            return;
        }
        let blend = (f32::from(raw_a) / 255.0) * OVERLAY_MAX_ALPHA;
        let inv = 1.0 - blend;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped [0, 255] blended sRGB channel fits cleanly in u8"
        )]
        {
            px[0] = (f32::from(px[0]) * inv + OVERLAY_TINT_RGB[0] * 255.0 * blend)
                .clamp(0.0, 255.0)
                .round() as u8;
            px[1] = (f32::from(px[1]) * inv + OVERLAY_TINT_RGB[1] * 255.0 * blend)
                .clamp(0.0, 255.0)
                .round() as u8;
            px[2] = (f32::from(px[2]) * inv + OVERLAY_TINT_RGB[2] * 255.0 * blend)
                .clamp(0.0, 255.0)
                .round() as u8;
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if total >= crate::cpu_reference::MIN_CPU_PARALLEL_PIXELS {
        use rayon::prelude::*;
        rgb[..total * OVERLAY_RGB_CHANNELS]
            .par_chunks_exact_mut(OVERLAY_RGB_CHANNELS)
            .zip(overlay.alpha[..total].par_iter())
            .for_each(blend_pixel);
        return;
    }
    rgb[..total * OVERLAY_RGB_CHANNELS]
        .as_chunks_mut::<OVERLAY_RGB_CHANNELS>()
        .0
        .iter_mut()
        .zip(overlay.alpha[..total].iter())
        .for_each(|(px, alpha)| blend_pixel((px.as_mut_slice(), alpha)));
}

pub(super) fn decode_rgb8_to_linear_plane_par(rgb: &[u8], total: usize) -> Vec<[f32; 3]> {
    let lut = crate::color_science::working_space::srgb_u8_to_linear_lut();
    let decode = |px: &[u8]| {
        [
            lut[usize::from(px[0])],
            lut[usize::from(px[1])],
            lut[usize::from(px[2])],
        ]
    };
    #[cfg(not(target_arch = "wasm32"))]
    if total >= crate::cpu_reference::MIN_CPU_PARALLEL_PIXELS {
        use rayon::prelude::*;
        return rgb[..total * OVERLAY_RGB_CHANNELS]
            .par_chunks_exact(OVERLAY_RGB_CHANNELS)
            .map(decode)
            .collect();
    }
    rgb[..total * OVERLAY_RGB_CHANNELS]
        .as_chunks::<OVERLAY_RGB_CHANNELS>()
        .0
        .iter()
        .map(|px| decode(px.as_slice()))
        .collect()
}

pub(super) fn encode_linear_plane_to_rgb8_par(plane: &[[f32; 3]], rgb: &mut [u8], total: usize) {
    use crate::cpu_reference::fast_transfer::fast_srgb_oetf_unit_f32;
    let encode = |(dst, px): (&mut [u8], &[f32; 3])| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped [0, 255] sRGB channel fits cleanly in u8"
        )]
        {
            dst[0] = (fast_srgb_oetf_unit_f32(px[0]).clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[1] = (fast_srgb_oetf_unit_f32(px[1]).clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[2] = (fast_srgb_oetf_unit_f32(px[2]).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if total >= crate::cpu_reference::MIN_CPU_PARALLEL_PIXELS {
        use rayon::prelude::*;
        rgb[..total * OVERLAY_RGB_CHANNELS]
            .par_chunks_exact_mut(OVERLAY_RGB_CHANNELS)
            .zip(plane[..total].par_iter())
            .for_each(encode);
        return;
    }
    rgb[..total * OVERLAY_RGB_CHANNELS]
        .as_chunks_mut::<OVERLAY_RGB_CHANNELS>()
        .0
        .iter_mut()
        .zip(plane[..total].iter())
        .for_each(|(dst, px)| encode((dst.as_mut_slice(), px)));
}

pub(super) fn compute_guide_lab_gradient(
    lab: &[super::local_masks::OklabColor],
    gw: usize,
    gh: usize,
) -> Vec<f32> {
    let mut grad = vec![0.0_f32; gw * gh];
    for_each_row_indexed_mut(&mut grad, gw, |(gy, g_row)| {
        let (ym, yp) = (gy.saturating_sub(1), (gy + 1).min(gh - 1));
        for (gx, cell_g) in g_row.iter_mut().enumerate() {
            let (xm, xp) = (gx.saturating_sub(1), (gx + 1).min(gw - 1));
            let (west, east) = (lab[gy * gw + xm], lab[gy * gw + xp]);
            let (north, south) = (lab[ym * gw + gx], lab[yp * gw + gx]);
            let (dlx, dly) = (east.l - west.l, south.l - north.l);
            let (dax, day) = (east.a - west.a, south.a - north.a);
            let (dbx, dby) = (east.b - west.b, south.b - north.b);
            *cell_g =
                (dlx * dlx + dly * dly + 2.5 * (dax * dax + day * day + dbx * dbx + dby * dby))
                    .sqrt();
        }
    });
    grad
}

const GEODESIC_TEXTURE_FLOOR: f32 = 0.024;
const GEODESIC_SWEEPS_GPU_HELPER: usize = 3;

pub(super) fn run_geodesic_sweeps(
    dist: &mut [f32],
    lab: &[super::local_masks::OklabColor],
    dims: GuideGridDims,
    step_cost: f32,
    edge_w: f32,
) {
    let gw = dims.width_usize();
    let gh = dims.height_usize();
    let total = gw * gh;
    let step_barrier =
        |from_lab: super::local_masks::OklabColor, to_lab: super::local_masks::OklabColor| -> f32 {
            let diff = from_lab.distance(to_lab);
            let excess = (diff - GEODESIC_TEXTURE_FLOOR).max(0.0);
            step_cost + edge_w * excess * (1.0 + 7.5 * excess)
        };
    let mut h_cost = vec![0.0_f32; total];
    let mut v_cost = vec![0.0_f32; total];
    for y in 0..gh {
        let row = y * gw;
        for x in 0..gw.saturating_sub(1) {
            h_cost[row + x] = step_barrier(lab[row + x], lab[row + x + 1]);
        }
        if y + 1 < gh {
            for x in 0..gw {
                v_cost[row + x] = step_barrier(lab[row + x], lab[row + gw + x]);
            }
        }
    }
    for _ in 0..GEODESIC_SWEEPS_GPU_HELPER {
        for y in 0..gh {
            let row = y * gw;
            for x in 0..gw {
                let idx = row + x;
                let mut best = dist[idx];
                if x > 0 {
                    best = best.min(dist[idx - 1] + h_cost[idx - 1]);
                }
                if y > 0 {
                    best = best.min(dist[idx - gw] + v_cost[idx - gw]);
                }
                dist[idx] = best;
            }
        }
        for y in (0..gh).rev() {
            let row = y * gw;
            for x in (0..gw).rev() {
                let idx = row + x;
                let mut best = dist[idx];
                if x + 1 < gw {
                    best = best.min(dist[idx + 1] + h_cost[idx]);
                }
                if y + 1 < gh {
                    best = best.min(dist[idx + gw] + v_cost[idx]);
                }
                dist[idx] = best;
            }
        }
    }
}

pub(super) fn for_each_row_indexed_mut<T, F>(slice: &mut [T], row_len: usize, f: F)
where
    T: Send,
    F: Fn((usize, &mut [T])) + Send + Sync,
{
    #[cfg(not(target_arch = "wasm32"))]
    if slice.len() >= crate::cpu_reference::MIN_CPU_PARALLEL_PIXELS {
        use rayon::prelude::*;
        slice.par_chunks_mut(row_len).enumerate().for_each(f);
        return;
    }
    slice.chunks_mut(row_len).enumerate().for_each(f);
}
