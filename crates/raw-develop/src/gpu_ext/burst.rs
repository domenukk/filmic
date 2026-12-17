//! Single-submission GPU burst tile-flow correlation (`PASS_MODE = 0`), same-color Catmull-Rom
//! CFA warp (`PASS_MODE = 1`), Poisson-Gaussian Wiener + HDR accumulation (`PASS_MODE = 2`),
//! final normalization (`PASS_MODE = 3`), and shared [`VarianceTracker`] noise propagation.

use std::sync::{Arc, PoisonError};

use dng_io::{DngNoiseModel, RawCfaLayout};
use gpu_compute::{CommandStream, ComputeDevice, TypedBuffer};

use super::{
    RawDevelopGpuExtPipeline,
    scratch::{
        ExtGpuScratch, MIN_DUMMY_LEN, Vec2F, Vec4F, bad_arg, ensure_storage, ensure_storage_vec,
        ensure_uniform, ensure_uniform_vec, finish_stream, raw_err_to_device,
    },
};
use crate::{
    alignment::{
        BurstAlignmentWarp, CfaLumaPyramid, PlanarHomography, TileFlowField,
        estimate_ransac_homography, is_homography_near_identity,
    },
    burst_merge::{
        BurstAccumSpec, BurstExposureSchedule, BurstFrameRole, BurstGpuFrameSpec, BurstGpuUniforms,
        BurstGpuWarpMode, BurstHighlightSafeguard, BurstMergeMode, DEFAULT_BURST_NOISE_ISO,
        GPU_VARIANCE_SAMPLE_BLOCKS, LinearBurstFrame, MergedLinearBurst, VarianceTracker,
        clip_reliability_from_rmax_scalar, color_channel_index, eval_pixel_weight_scalar,
        plan_burst_exposure_schedule, pyramid_exposure_params, sample_bayer_catmull_point,
        sample_xtrans_catmull_same_color,
    },
    constants::{
        BAYER_BURST_SUPERBLOCK_DIM, TILE_FLOW_COMPACT_QUAD_DIM, TILE_FLOW_QUAD_DIM,
        WIENER_GHOST_QUAD_POINT_WEIGHT, XTRANS_BURST_SUPERBLOCK_DIM, usize_to_f32,
    },
};

const TILE_FLOW_COMPACT_THRESHOLD_DIM: usize = 32;
const EXPOSURE_SCALE_FLOOR: f32 = 1.0e-12;
const WARP_BORDER_HALF_PX: f32 = 0.5;
const XTRANS_PERIOD: usize = 6;

#[derive(Clone, Copy)]
struct TileFlowGrid {
    w0_u32: u32,
    h0_u32: u32,
    gc: usize,
    gr: usize,
    gc_u32: u32,
    gr_u32: u32,
    tdim: usize,
    sb: usize,
}

struct PreparedGpuMember {
    frame_idx: usize,
    spec: BurstAccumSpec,
    homography: PlanarHomography,
    flow_grid: Option<TileFlowGrid>,
    ref_l0: Vec<f32>,
    tgt_l0: Vec<f32>,
    uniforms: BurstGpuUniforms,
}

struct UploadedGpuMember {
    tgt_buf: TypedBuffer<f32>,
    ref_l0_buf: TypedBuffer<f32>,
    tgt_l0_buf: TypedBuffer<f32>,
    flow_buf: TypedBuffer<Vec2F>,
    ubo: TypedBuffer<BurstGpuUniforms>,
}

struct BurstSharedBufs {
    ref_buf: TypedBuffer<f32>,
    warped_buf: TypedBuffer<Vec4F>,
    wsum_buf: TypedBuffer<f32>,
    wtot_buf: TypedBuffer<f32>,
    out_buf: TypedBuffer<f32>,
    dummy_f: TypedBuffer<f32>,
    dummy_flow: TypedBuffer<Vec2F>,
    hdr_ref_ubo: Option<TypedBuffer<BurstGpuUniforms>>,
    norm_ubo: TypedBuffer<BurstGpuUniforms>,
}

impl RawDevelopGpuExtPipeline {
    /// Computes dense subpixel tile optical flow directly on GPU (`burst_align_merge`
    /// `PASS_MODE = 0`) using reusable GPU scratch buffers.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on invalid pyramids or GPU dispatch failure.
    pub fn refine_tile_flow_gpu(
        &self,
        ref_pyr: &CfaLumaPyramid,
        tgt_pyr: &CfaLumaPyramid,
        global_h: &PlanarHomography,
        cfa: RawCfaLayout,
    ) -> gpu_compute::Result<TileFlowField> {
        let sb = ref_pyr.superblock_dim.max(1);
        let Some(grid) = compute_tile_flow_grid(ref_pyr, tgt_pyr) else {
            return Ok(TileFlowField::zero_for_superblock(
                ref_pyr.cfa_width,
                ref_pyr.cfa_height,
                sb,
            ));
        };
        let (rl0, tl0) = (&ref_pyr.levels[0], &tgt_pyr.levels[0]);
        let flow_len = grid.gc * grid.gr;
        let stub_warp =
            make_tile_flow_stub_warp(ref_pyr.cfa_width, ref_pyr.cfa_height, *global_h, &grid);
        let uni = BurstGpuUniforms::try_from_spec(&BurstGpuFrameSpec {
            dims: (ref_pyr.cfa_width, ref_pyr.cfa_height),
            cfa,
            warp: &stub_warp,
            warp_mode: BurstGpuWarpMode::ResampleHomographyAndFlow,
            l0_dims: (grid.w0_u32, grid.h0_u32),
            gain: 1.0,
            mode: BurstMergeMode::EqualEvDenoise,
            role: BurstFrameRole::AlignedMember,
            safeguard: BurstHighlightSafeguard::Standard,
            ref_wb: [1.0; 3],
            frm_wb: [1.0; 3],
            ref_noise: None,
            frm_noise: None,
        })
        .map_err(|e| raw_err_to_device(&e))?;

        let mut scratch = self.scratch.lock().unwrap_or_else(PoisonError::into_inner);
        let dummy_f = ensure_storage(&mut scratch.dummy_f, &self.device, MIN_DUMMY_LEN)?;
        let raw_flow_tmp = ensure_storage(&mut scratch.burst_warped, &self.device, flow_len)?;
        let ref_l0 = ensure_storage(&mut scratch.flow_ref_l0, &self.device, rl0.luma.len())?;
        ref_l0.write(&rl0.luma)?;
        let tgt_l0 = ensure_storage(&mut scratch.flow_tgt_l0, &self.device, tl0.luma.len())?;
        tgt_l0.write(&tl0.luma)?;
        let flow_buf = ensure_storage(&mut scratch.flow_out, &self.device, flow_len)?;
        let ubo = ensure_uniform(&mut scratch.flow_uni, &self.device, &uni)?;

        let flow_bindings: [&dyn gpu_compute::Binding; 10] = [
            &dummy_f,
            &dummy_f,
            &ref_l0,
            &tgt_l0,
            &flow_buf,
            &raw_flow_tmp,
            &dummy_f,
            &dummy_f,
            &dummy_f,
            &ubo,
        ];
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        stream.dispatch(
            self.burst[0].as_ref(),
            self.burst[0].grid(grid.gc_u32, grid.gr_u32),
            &flow_bindings,
        )?;
        stream.barrier_compute()?;
        stream.dispatch(
            self.burst[4].as_ref(),
            self.burst[4].grid(grid.gc_u32, grid.gr_u32),
            &flow_bindings,
        )?;
        finish_stream(stream)?;
        let mut pairs = vec![[0.0_f32, 0.0_f32]; flow_len];
        flow_buf.read_into(&mut pairs)?;
        Ok(TileFlowField {
            cfa_width: ref_pyr.cfa_width,
            cfa_height: ref_pyr.cfa_height,
            tile_quad_dim: grid.tdim,
            superblock_dim: grid.sb,
            grid_cols: grid.gc,
            grid_rows: grid.gr,
            residual_dx_cfa: pairs.iter().map(|p| p[0]).collect(),
            residual_dy_cfa: pairs.iter().map(|p| p[1]).collect(),
        })
    }

    /// Executes full GPU multi-frame Bayer (`2×2`) or Fujifilm X-Trans (`6×6`) burst alignment
    /// (coarse homography + GPU `PASS_MODE = 0` dense tile flow), same-color Catmull-Rom CFA warp
    /// (`PASS_MODE = 1`), Wiener ghost-rejected + HDR accumulation (`PASS_MODE = 2`), and
    /// normalization (`PASS_MODE = 3`) in a **single batched `CommandStream`** using reusable
    /// `TypedBuffer` scratch and variance-weighted noise propagation.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on invalid burst dimensions or GPU dispatch failure.
    pub fn merge_cfa_burst_gpu(
        &self,
        frames: &[LinearBurstFrame<'_>],
        width: u32,
        height: u32,
        cfa: RawCfaLayout,
    ) -> gpu_compute::Result<MergedLinearBurst> {
        let count = (width as usize)
            .checked_mul(height as usize)
            .filter(|&n| n > 0 && !frames.is_empty() && frames.iter().all(|f| f.cfa_f32.len() >= n))
            .ok_or_else(|| bad_arg("invalid GPU burst frames or dimensions"))?;
        if frames.len() == 1 {
            return Ok(MergedLinearBurst {
                cfa_f32: frames[0].cfa_f32[..count].to_vec(),
                reference_index: 0,
                is_hdr_bracket: false,
                merged_noise: frames[0].noise_model,
            });
        }
        let exposures: Vec<_> = frames.iter().map(|f| f.exposure).collect();
        let schedule = plan_burst_exposure_schedule(&exposures);
        let mode = BurstMergeMode::from_is_hdr(schedule.is_hdr_bracket);
        let ref_frame = &frames[schedule.reference_index];
        let prepared = prepare_gpu_burst_members(
            frames,
            &schedule,
            (width, height),
            count,
            cfa,
            mode,
            ref_frame,
        )?;

        let mut scratch = self.scratch.lock().unwrap_or_else(PoisonError::into_inner);
        let shared = prepare_burst_shared_buffers(
            &mut scratch,
            &self.device,
            (width, height, count),
            cfa,
            mode,
            &schedule,
            ref_frame,
        )?;
        let uploaded =
            upload_gpu_burst_members(&mut scratch, &self.device, frames, count, &prepared)?;
        self.record_and_submit_burst_stream((width, height), &shared, &prepared, &uploaded)?;

        let mut merged_cfa = vec![0.0_f32; count];
        shared.out_buf.read_into(&mut merged_cfa)?;
        let merged_noise = resolve_gpu_burst_variance_noise(
            frames,
            &schedule,
            (width, height),
            cfa,
            mode,
            &prepared,
            &uploaded,
        )?;
        Ok(MergedLinearBurst {
            cfa_f32: merged_cfa,
            reference_index: schedule.reference_index,
            is_hdr_bracket: schedule.is_hdr_bracket,
            merged_noise,
        })
    }

    fn record_and_submit_burst_stream(
        &self,
        (width, height): (u32, u32),
        shared: &BurstSharedBufs,
        prepared: &[PreparedGpuMember],
        uploaded: &[UploadedGpuMember],
    ) -> gpu_compute::Result<()> {
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let mut need_barrier = false;
        if let Some(ref_ubo) = shared.hdr_ref_ubo.as_ref() {
            let ref_bindings: [&dyn gpu_compute::Binding; 10] = [
                &shared.ref_buf,
                &shared.ref_buf,
                &shared.dummy_f,
                &shared.dummy_f,
                &shared.dummy_flow,
                &shared.warped_buf,
                &shared.wsum_buf,
                &shared.wtot_buf,
                &shared.out_buf,
                ref_ubo,
            ];
            stream.dispatch(
                self.burst[1].as_ref(),
                self.burst[1].grid(width, height),
                &ref_bindings,
            )?;
            stream.barrier_compute()?;
            stream.dispatch(
                self.burst[2].as_ref(),
                self.burst[2].grid(width, height),
                &ref_bindings,
            )?;
            need_barrier = true;
        }
        for (prep, up) in prepared.iter().zip(uploaded) {
            if need_barrier {
                stream.barrier_compute()?;
            }
            let bindings: [&dyn gpu_compute::Binding; 10] = [
                &shared.ref_buf,
                &up.tgt_buf,
                &up.ref_l0_buf,
                &up.tgt_l0_buf,
                &up.flow_buf,
                &shared.warped_buf,
                &shared.wsum_buf,
                &shared.wtot_buf,
                &shared.out_buf,
                &up.ubo,
            ];
            if let Some(grid) = prep.flow_grid {
                stream.dispatch(
                    self.burst[0].as_ref(),
                    self.burst[0].grid(grid.gc_u32, grid.gr_u32),
                    &bindings,
                )?;
                stream.barrier_compute()?;
                stream.dispatch(
                    self.burst[4].as_ref(),
                    self.burst[4].grid(grid.gc_u32, grid.gr_u32),
                    &bindings,
                )?;
                stream.barrier_compute()?;
            }
            stream.dispatch(
                self.burst[1].as_ref(),
                self.burst[1].grid(width, height),
                &bindings,
            )?;
            stream.barrier_compute()?;
            stream.dispatch(
                self.burst[2].as_ref(),
                self.burst[2].grid(width, height),
                &bindings,
            )?;
            need_barrier = true;
        }
        if need_barrier {
            stream.barrier_compute()?;
        }
        stream.dispatch(
            self.burst[3].as_ref(),
            self.burst[3].grid(width, height),
            &[
                &shared.ref_buf,
                &shared.ref_buf,
                &shared.dummy_f,
                &shared.dummy_f,
                &shared.dummy_flow,
                &shared.warped_buf,
                &shared.wsum_buf,
                &shared.wtot_buf,
                &shared.out_buf,
                &shared.norm_ubo,
            ],
        )?;
        finish_stream(stream)
    }
}

fn prepare_burst_shared_buffers(
    scratch: &mut ExtGpuScratch,
    device: &Arc<dyn ComputeDevice>,
    (width, height, count): (u32, u32, usize),
    cfa: RawCfaLayout,
    mode: BurstMergeMode,
    schedule: &BurstExposureSchedule,
    ref_frame: &LinearBurstFrame<'_>,
) -> gpu_compute::Result<BurstSharedBufs> {
    let ref_slice = &ref_frame.cfa_f32[..count];
    let ref_buf = ensure_storage(&mut scratch.burst_ref, device, count)?;
    ref_buf.write(ref_slice)?;
    let warped_buf = ensure_storage(&mut scratch.burst_warped, device, count)?;
    let wsum_buf = ensure_storage(&mut scratch.burst_wsum, device, count)?;
    let wtot_buf = ensure_storage(&mut scratch.burst_wtot, device, count)?;
    if mode.is_hdr() {
        wsum_buf.fill_range(0..count, 0.0)?;
        wtot_buf.fill_range(0..count, 0.0)?;
    } else {
        wsum_buf.write(ref_slice)?;
        wtot_buf.fill_range(0..count, 1.0)?;
    }
    let out_buf = ensure_storage(&mut scratch.burst_out, device, count)?;
    let dummy_f = ensure_storage(&mut scratch.dummy_f, device, MIN_DUMMY_LEN)?;
    let dummy_flow = ensure_storage(&mut scratch.dummy_flow, device, MIN_DUMMY_LEN)?;
    dummy_flow.write(&[[0.0_f32, 0.0_f32]])?;

    let id_warp = BurstAlignmentWarp::identity(width, height);
    let hdr_ref_ubo = if mode.is_hdr() {
        let uni = BurstGpuUniforms::try_from_spec(&BurstGpuFrameSpec {
            dims: (width, height),
            cfa,
            warp: &id_warp,
            warp_mode: BurstGpuWarpMode::IdentityCopy,
            l0_dims: (1, 1),
            gain: 1.0,
            mode,
            role: BurstFrameRole::Reference,
            safeguard: BurstHighlightSafeguard::from_is_darkest(
                schedule.reference_index == schedule.darkest_index,
            ),
            ref_wb: ref_frame.wb_gains_rgb,
            frm_wb: ref_frame.wb_gains_rgb,
            ref_noise: ref_frame.noise_model,
            frm_noise: ref_frame.noise_model,
        })
        .map_err(|e| raw_err_to_device(&e))?;
        Some(ensure_uniform(
            &mut scratch.burst_hdr_ref_uni,
            device,
            &uni,
        )?)
    } else {
        None
    };
    let norm_uni = BurstGpuUniforms::try_from_spec(&BurstGpuFrameSpec {
        dims: (width, height),
        cfa,
        warp: &id_warp,
        warp_mode: BurstGpuWarpMode::IdentityCopy,
        l0_dims: (1, 1),
        gain: 1.0,
        mode,
        role: BurstFrameRole::AlignedMember,
        safeguard: BurstHighlightSafeguard::Standard,
        ref_wb: ref_frame.wb_gains_rgb,
        frm_wb: ref_frame.wb_gains_rgb,
        ref_noise: ref_frame.noise_model,
        frm_noise: ref_frame.noise_model,
    })
    .map_err(|e| raw_err_to_device(&e))?;
    let norm_ubo = ensure_uniform(&mut scratch.burst_norm_uni, device, &norm_uni)?;
    Ok(BurstSharedBufs {
        ref_buf,
        warped_buf,
        wsum_buf,
        wtot_buf,
        out_buf,
        dummy_f,
        dummy_flow,
        hdr_ref_ubo,
        norm_ubo,
    })
}

fn compute_tile_flow_grid(
    ref_pyr: &CfaLumaPyramid,
    tgt_pyr: &CfaLumaPyramid,
) -> Option<TileFlowGrid> {
    if ref_pyr.levels.is_empty() || tgt_pyr.levels.is_empty() {
        return None;
    }
    let (rl0, tl0) = (&ref_pyr.levels[0], &tgt_pyr.levels[0]);
    let (w0, h0) = (rl0.width, rl0.height);
    let tdim = if w0.min(h0) < TILE_FLOW_COMPACT_THRESHOLD_DIM {
        TILE_FLOW_COMPACT_QUAD_DIM
    } else {
        TILE_FLOW_QUAD_DIM
    };
    if w0 < tdim || h0 < tdim || tl0.width != w0 || tl0.height != h0 {
        return None;
    }
    let half = tdim / 2;
    let stride = half.max(1);
    let (gc, gr) = (((w0 - tdim) / stride) + 1, ((h0 - tdim) / stride) + 1);
    Some(TileFlowGrid {
        w0_u32: u32::try_from(w0).ok()?,
        h0_u32: u32::try_from(h0).ok()?,
        gc,
        gr,
        gc_u32: u32::try_from(gc).ok()?,
        gr_u32: u32::try_from(gr).ok()?,
        tdim,
        sb: ref_pyr.superblock_dim.max(1),
    })
}

fn make_tile_flow_stub_warp(
    cfa_width: u32,
    cfa_height: u32,
    homography: PlanarHomography,
    grid: &TileFlowGrid,
) -> BurstAlignmentWarp {
    BurstAlignmentWarp {
        homography,
        tile_flow: TileFlowField {
            cfa_width,
            cfa_height,
            tile_quad_dim: grid.tdim,
            superblock_dim: grid.sb,
            grid_cols: grid.gc,
            grid_rows: grid.gr,
            residual_dx_cfa: Vec::new(),
            residual_dy_cfa: Vec::new(),
        },
    }
}

fn build_pyramid_for_cfa(
    cfa_f32: &[f32],
    (width, height): (u32, u32),
    cfa: RawCfaLayout,
    gain: f32,
    cap: f32,
) -> Option<CfaLumaPyramid> {
    match cfa {
        RawCfaLayout::Bayer(_) => {
            CfaLumaPyramid::from_linear_cfa_with_exposure_scale(cfa_f32, width, height, gain, cap)
        }
        RawCfaLayout::XTrans(xt) => CfaLumaPyramid::from_linear_xtrans_cfa_with_exposure_scale(
            cfa_f32, width, height, xt, gain, cap,
        ),
    }
}

fn prepare_one_gpu_member(
    (idx, frame, ref_frame): (usize, &LinearBurstFrame<'_>, &LinearBurstFrame<'_>),
    (width, height, count): (u32, u32, usize),
    cfa: RawCfaLayout,
    spec: BurstAccumSpec,
    cached_ref_pyr: Option<&CfaLumaPyramid>,
) -> gpu_compute::Result<PreparedGpuMember> {
    let ref_slice = &ref_frame.cfa_f32[..count];
    let (norm, scaled_cap) = pyramid_exposure_params(spec.gain, spec.mode.is_hdr());
    let reuse_cached = !spec.mode.is_hdr() || spec.gain >= 1.0;
    let owned_rp = if reuse_cached && cached_ref_pyr.is_some() {
        None
    } else {
        build_pyramid_for_cfa(ref_slice, (width, height), cfa, norm, scaled_cap)
    };
    let rp_opt = if reuse_cached {
        cached_ref_pyr.or(owned_rp.as_ref())
    } else {
        owned_rp.as_ref()
    };
    let tp_opt = build_pyramid_for_cfa(
        &frame.cfa_f32[..count],
        (width, height),
        cfa,
        spec.gain * norm,
        scaled_cap,
    );
    let (homography, flow_grid, ref_l0, tgt_l0) = match (rp_opt, tp_opt) {
        (Some(rp), Some(tp)) => {
            let h = estimate_ransac_homography(rp, &tp);
            let grid = compute_tile_flow_grid(rp, &tp);
            let (rl0, tl0) = if grid.is_some() {
                (rp.levels[0].luma.clone(), tp.levels[0].luma.clone())
            } else {
                (vec![0.0_f32], vec![0.0_f32])
            };
            (h, grid, rl0, tl0)
        }
        _ => (
            PlanarHomography::IDENTITY,
            None,
            vec![0.0_f32],
            vec![0.0_f32],
        ),
    };
    let stub_warp = match flow_grid {
        Some(ref grid) => make_tile_flow_stub_warp(width, height, homography, grid),
        None => BurstAlignmentWarp {
            homography,
            tile_flow: TileFlowField::zero_for_superblock(
                width,
                height,
                match cfa {
                    RawCfaLayout::Bayer(_) => BAYER_BURST_SUPERBLOCK_DIM,
                    RawCfaLayout::XTrans(_) => XTRANS_BURST_SUPERBLOCK_DIM,
                },
            ),
        },
    };
    let warp_mode =
        if flow_grid.is_some() || !is_homography_near_identity(&homography.h, width, height) {
            BurstGpuWarpMode::ResampleHomographyAndFlow
        } else {
            BurstGpuWarpMode::IdentityCopy
        };
    let l0_dims = flow_grid.map_or((1, 1), |g| (g.w0_u32, g.h0_u32));
    let uniforms = BurstGpuUniforms::try_from_spec(&BurstGpuFrameSpec {
        dims: (width, height),
        cfa,
        warp: &stub_warp,
        warp_mode,
        l0_dims,
        gain: spec.gain,
        mode: spec.mode,
        role: spec.role,
        safeguard: spec.safeguard,
        ref_wb: ref_frame.wb_gains_rgb,
        frm_wb: frame.wb_gains_rgb,
        ref_noise: ref_frame.noise_model,
        frm_noise: frame.noise_model,
    })
    .map_err(|e| raw_err_to_device(&e))?;
    Ok(PreparedGpuMember {
        frame_idx: idx,
        spec,
        homography,
        flow_grid,
        ref_l0,
        tgt_l0,
        uniforms,
    })
}

fn prepare_gpu_burst_members(
    frames: &[LinearBurstFrame<'_>],
    schedule: &BurstExposureSchedule,
    (width, height): (u32, u32),
    count: usize,
    cfa: RawCfaLayout,
    mode: BurstMergeMode,
    ref_frame: &LinearBurstFrame<'_>,
) -> gpu_compute::Result<Vec<PreparedGpuMember>> {
    let ref_slice = &ref_frame.cfa_f32[..count];
    let (base_norm, base_cap) = pyramid_exposure_params(1.0, mode.is_hdr());
    let cached_ref_pyr =
        build_pyramid_for_cfa(ref_slice, (width, height), cfa, base_norm, base_cap);
    let ref_scale = schedule.scales[schedule.reference_index];
    let mut prepared = Vec::with_capacity(frames.len().saturating_sub(1));
    for (idx, frame) in frames.iter().enumerate() {
        if idx == schedule.reference_index {
            continue;
        }
        let spec = BurstAccumSpec {
            gain: ref_scale / schedule.scales[idx].max(EXPOSURE_SCALE_FLOOR),
            mode,
            role: BurstFrameRole::AlignedMember,
            safeguard: BurstHighlightSafeguard::from_is_darkest(idx == schedule.darkest_index),
        };
        prepared.push(prepare_one_gpu_member(
            (idx, frame, ref_frame),
            (width, height, count),
            cfa,
            spec,
            cached_ref_pyr.as_ref(),
        )?);
    }
    Ok(prepared)
}

fn upload_gpu_burst_members(
    scratch: &mut ExtGpuScratch,
    device: &Arc<dyn ComputeDevice>,
    frames: &[LinearBurstFrame<'_>],
    count: usize,
    prepared: &[PreparedGpuMember],
) -> gpu_compute::Result<Vec<UploadedGpuMember>> {
    let mut uploaded = Vec::with_capacity(prepared.len());
    for (slot, prep) in prepared.iter().enumerate() {
        let tgt_buf = ensure_storage_vec(&mut scratch.burst_tgts, slot, device, count)?;
        tgt_buf.write(&frames[prep.frame_idx].cfa_f32[..count])?;
        let ref_l0_buf =
            ensure_storage_vec(&mut scratch.burst_ref_l0s, slot, device, prep.ref_l0.len())?;
        ref_l0_buf.write(&prep.ref_l0)?;
        let tgt_l0_buf =
            ensure_storage_vec(&mut scratch.burst_tgt_l0s, slot, device, prep.tgt_l0.len())?;
        tgt_l0_buf.write(&prep.tgt_l0)?;
        let flow_len = prep.flow_grid.map_or(MIN_DUMMY_LEN, |g| g.gc * g.gr);
        let flow_buf = ensure_storage_vec(&mut scratch.burst_flows, slot, device, flow_len)?;
        if prep.flow_grid.is_none() {
            flow_buf.write(&[[0.0_f32, 0.0_f32]])?;
        }
        let ubo = ensure_uniform_vec(&mut scratch.burst_unis, slot, device, &prep.uniforms)?;
        uploaded.push(UploadedGpuMember {
            tgt_buf,
            ref_l0_buf,
            tgt_l0_buf,
            flow_buf,
            ubo,
        });
    }
    Ok(uploaded)
}

#[inline]
fn channel_for_layout(cfa: RawCfaLayout, x: usize, y: usize) -> usize {
    match cfa {
        RawCfaLayout::Bayer(b) => color_channel_index(b.cell()[((y & 1) << 1) | (x & 1)]),
        RawCfaLayout::XTrans(xt) => {
            let xm = match x % XTRANS_PERIOD {
                0 => 0_u32,
                1 => 1,
                2 => 2,
                3 => 3,
                4 => 4,
                _ => 5,
            };
            let ym = match y % XTRANS_PERIOD {
                0 => 0_u32,
                1 => 1,
                2 => 2,
                3 => 3,
                4 => 4,
                _ => 5,
            };
            color_channel_index(xt.color_at(ym, xm))
        }
    }
}

const INV_NINE: f32 = 1.0 / 9.0;
const QUAD_INV_AREA: f32 = 0.25;
const XTRANS_DIFF_RADIUS: isize = 3;

fn sample_cfa_same_color_point(
    src: &[f32],
    (w, h): (usize, usize),
    cfa: RawCfaLayout,
    (px, py): (usize, usize),
    (wx, wy): (f32, f32),
) -> (f32, f32) {
    match cfa {
        RawCfaLayout::Bayer(_) => {
            sample_bayer_catmull_point(src, (w, h), (px & 1, py & 1), (wx, wy))
        }
        RawCfaLayout::XTrans(xt) => {
            let ch = channel_for_layout(cfa, px, py);
            sample_xtrans_catmull_same_color(src, (w, h), xt, ch, wx, wy)
        }
    }
}

fn sample_warped_cfa_at(
    src: &[f32],
    (w, h): (usize, usize),
    cfa: RawCfaLayout,
    warp: &BurstAlignmentWarp,
    (px, py): (usize, usize),
) -> Option<(f32, f32)> {
    let (bw, bh) = (
        usize_to_f32(w) - WARP_BORDER_HALF_PX,
        usize_to_f32(h) - WARP_BORDER_HALF_PX,
    );
    let (wx, wy) = warp.warp_cfa(usize_to_f32(px), usize_to_f32(py));
    if wx < -WARP_BORDER_HALF_PX || wx > bw || wy < -WARP_BORDER_HALF_PX || wy > bh {
        return None;
    }
    Some(sample_cfa_same_color_point(
        src,
        (w, h),
        cfa,
        (px, py),
        (wx, wy),
    ))
}

fn ref_block_reliability(
    ref_slice: &[f32],
    (w, h): (usize, usize),
    cfa: RawCfaLayout,
    (px, py): (usize, usize),
    ref_wb: &[f32; 3],
) -> f32 {
    let blk = match cfa {
        RawCfaLayout::Bayer(_) => BAYER_BURST_SUPERBLOCK_DIM,
        RawCfaLayout::XTrans(_) => XTRANS_BURST_SUPERBLOCK_DIM,
    };
    if w < blk || h < blk {
        return 1.0;
    }
    let (bx, by) = (
        ((px / blk) * blk).min(w - blk),
        ((py / blk) * blk).min(h - blk),
    );
    let mut r_max = 0.0_f32;
    for dy in 0..blk {
        for dx in 0..blk {
            let (sx, sy) = (bx + dx, by + dy);
            let ch = channel_for_layout(cfa, sx, sy);
            r_max = r_max.max(ref_slice[sy * w + sx] / ref_wb[ch]);
        }
    }
    clip_reliability_from_rmax_scalar(r_max)
}

fn warped_block_reliability_and_mse(
    src: &[f32],
    ref_slice: &[f32],
    (w, h): (usize, usize),
    cfa: RawCfaLayout,
    warp: &BurstAlignmentWarp,
    (px, py): (usize, usize),
    (eff_gain, frm_wb): (f32, &[f32; 3]),
) -> (f32, f32) {
    let blk = match cfa {
        RawCfaLayout::Bayer(_) => BAYER_BURST_SUPERBLOCK_DIM,
        RawCfaLayout::XTrans(_) => XTRANS_BURST_SUPERBLOCK_DIM,
    };
    if w < blk || h < blk {
        let (a_val, hi_tap) =
            sample_warped_cfa_at(src, (w, h), cfa, warp, (px, py)).unwrap_or((0.0, 0.0));
        let d = a_val * eff_gain - ref_slice[py * w + px];
        let ch = channel_for_layout(cfa, px, py);
        return (
            clip_reliability_from_rmax_scalar(hi_tap / frm_wb[ch]),
            d * d,
        );
    }
    let (bx, by) = (
        ((px / blk) * blk).min(w - blk),
        ((py / blk) * blk).min(h - blk),
    );
    let (mut r_max, mut bmse) = (0.0_f32, 0.0_f32);
    for dy in 0..blk {
        for dx in 0..blk {
            let (sx, sy) = (bx + dx, by + dy);
            let (a_val, hi_tap) =
                sample_warped_cfa_at(src, (w, h), cfa, warp, (sx, sy)).unwrap_or((0.0, 0.0));
            let ch = channel_for_layout(cfa, sx, sy);
            r_max = r_max.max(hi_tap / frm_wb[ch]);
            let d = a_val * eff_gain - ref_slice[sy * w + sx];
            bmse += d * d;
        }
    }
    let inv_area = if blk == BAYER_BURST_SUPERBLOCK_DIM {
        QUAD_INV_AREA
    } else {
        INV_NINE
    };
    (clip_reliability_from_rmax_scalar(r_max), bmse * inv_area)
}

fn sparse_same_color_diff_sq(
    src: &[f32],
    ref_slice: &[f32],
    (w, h): (usize, usize),
    cfa: RawCfaLayout,
    warp: &BurstAlignmentWarp,
    (px, py): (usize, usize),
    (eff_gain, block_mse): (f32, f32),
) -> f32 {
    let mean = match cfa {
        RawCfaLayout::Bayer(_) => {
            let clamp_p = |c: usize, st: isize, lim: usize| {
                if lim <= 2 {
                    return c.min(lim.saturating_sub(1));
                }
                let p = c & 1;
                c.checked_add_signed(2 * st)
                    .map_or(p, |v| v.min(((lim - 1 - p) & !1) + p))
            };
            let mut sum = 0.0_f32;
            for dv in -1_isize..=1 {
                let ny = clamp_p(py, dv, h);
                for du in -1_isize..=1 {
                    let nx = clamp_p(px, du, w);
                    let a_val =
                        sample_warped_cfa_at(src, (w, h), cfa, warp, (nx, ny)).map_or(0.0, |p| p.0);
                    sum += a_val * eff_gain - ref_slice[ny * w + nx];
                }
            }
            sum * INV_NINE
        }
        RawCfaLayout::XTrans(_) => {
            let ch = channel_for_layout(cfa, px, py);
            let (mut sum, mut cnt) = (0.0_f32, 0.0_f32);
            for dy in -XTRANS_DIFF_RADIUS..=XTRANS_DIFF_RADIUS {
                let ny = py.saturating_add_signed(dy).min(h - 1);
                for dx in -XTRANS_DIFF_RADIUS..=XTRANS_DIFF_RADIUS {
                    let nx = px.saturating_add_signed(dx).min(w - 1);
                    if channel_for_layout(cfa, nx, ny) == ch {
                        let a_val = sample_warped_cfa_at(src, (w, h), cfa, warp, (nx, ny))
                            .map_or(0.0, |p| p.0);
                        sum += a_val * eff_gain - ref_slice[ny * w + nx];
                        cnt += 1.0;
                    }
                }
            }
            sum / cnt.max(1.0)
        }
    };
    (mean * mean).max(WIENER_GHOST_QUAD_POINT_WEIGHT * block_mse)
}

fn read_gpu_member_warp(
    (width, height): (u32, u32),
    cfa: RawCfaLayout,
    prep: &PreparedGpuMember,
    up: &UploadedGpuMember,
) -> gpu_compute::Result<BurstAlignmentWarp> {
    let tile_flow = if let Some(grid) = prep.flow_grid {
        let flow_len = grid.gc * grid.gr;
        let mut pairs = vec![[0.0_f32, 0.0_f32]; flow_len];
        up.flow_buf.read_into(&mut pairs)?;
        TileFlowField {
            cfa_width: width,
            cfa_height: height,
            tile_quad_dim: grid.tdim,
            superblock_dim: grid.sb,
            grid_cols: grid.gc,
            grid_rows: grid.gr,
            residual_dx_cfa: pairs.iter().map(|p| p[0]).collect(),
            residual_dy_cfa: pairs.iter().map(|p| p[1]).collect(),
        }
    } else {
        TileFlowField::zero_for_superblock(
            width,
            height,
            match cfa {
                RawCfaLayout::Bayer(_) => BAYER_BURST_SUPERBLOCK_DIM,
                RawCfaLayout::XTrans(_) => XTRANS_BURST_SUPERBLOCK_DIM,
            },
        )
    };
    Ok(BurstAlignmentWarp {
        homography: prep.homography,
        tile_flow,
    })
}

fn record_gpu_member_variance(
    vtrack: &mut VarianceTracker,
    (ref_slice, src): (&[f32], &[f32]),
    (w, h): (usize, usize),
    cfa: RawCfaLayout,
    warp: &BurstAlignmentWarp,
    (ref_wb, frm_wb, rnm, fnm): (&[f32; 3], &[f32; 3], DngNoiseModel, DngNoiseModel),
    (spec, frm_noise): (BurstAccumSpec, Option<DngNoiseModel>),
) {
    let eff_gain = spec.effective_gain();
    vtrack.record_frame((w, h), eff_gain, frm_noise, |px, py| {
        let Some((a_val, _)) = sample_warped_cfa_at(src, (w, h), cfa, warp, (px, py)) else {
            return 0.0;
        };
        let r_val = ref_slice[py * w + px];
        let ch = channel_for_layout(cfa, px, py);
        let (hi, block_mse) = warped_block_reliability_and_mse(
            src,
            ref_slice,
            (w, h),
            cfa,
            warp,
            (px, py),
            (eff_gain, frm_wb),
        );
        let hr = if spec.mode.is_hdr() {
            ref_block_reliability(ref_slice, (w, h), cfa, (px, py), ref_wb)
        } else {
            1.0
        };
        let dsq = if spec.mode.is_hdr() && hr <= 0.0 {
            0.0
        } else {
            sparse_same_color_diff_sq(
                src,
                ref_slice,
                (w, h),
                cfa,
                warp,
                (px, py),
                (eff_gain, block_mse),
            )
        };
        eval_pixel_weight_scalar(
            a_val,
            r_val,
            dsq,
            (hi, hr),
            (
                rnm.noise_a_rgb[ch],
                rnm.noise_b_rgb[ch],
                fnm.noise_a_rgb[ch],
                fnm.noise_b_rgb[ch],
            ),
            spec,
        )
    });
}

fn resolve_gpu_burst_variance_noise(
    frames: &[LinearBurstFrame<'_>],
    schedule: &BurstExposureSchedule,
    (width, height): (u32, u32),
    cfa: RawCfaLayout,
    mode: BurstMergeMode,
    prepared: &[PreparedGpuMember],
    uploaded: &[UploadedGpuMember],
) -> gpu_compute::Result<Option<DngNoiseModel>> {
    let ref_frame = &frames[schedule.reference_index];
    if ref_frame.noise_model.is_none() {
        return Ok(None);
    }
    let (w, h) = (width as usize, height as usize);
    let count = w * h;
    let ref_slice = &ref_frame.cfa_f32[..count];
    let rnm = ref_frame
        .noise_model
        .unwrap_or_else(|| DngNoiseModel::from_iso(DEFAULT_BURST_NOISE_ISO));
    let ref_wb = ref_frame.wb_gains_rgb.map(|g| g.max(1.0));
    let mut vtrack = VarianceTracker::new(
        (w, h),
        cfa,
        mode,
        ref_frame.noise_model,
        GPU_VARIANCE_SAMPLE_BLOCKS,
    );
    if mode.is_hdr() {
        let ref_spec = BurstAccumSpec {
            gain: 1.0,
            mode,
            role: BurstFrameRole::Reference,
            safeguard: BurstHighlightSafeguard::from_is_darkest(
                schedule.reference_index == schedule.darkest_index,
            ),
        };
        vtrack.record_frame((w, h), 1.0, ref_frame.noise_model, |px, py| {
            let v = ref_slice[py * w + px];
            let ch = channel_for_layout(cfa, px, py);
            let hi = ref_block_reliability(ref_slice, (w, h), cfa, (px, py), &ref_wb);
            eval_pixel_weight_scalar(
                v,
                v,
                0.0,
                (hi, hi),
                (
                    rnm.noise_a_rgb[ch],
                    rnm.noise_b_rgb[ch],
                    rnm.noise_a_rgb[ch],
                    rnm.noise_b_rgb[ch],
                ),
                ref_spec,
            )
        });
    }
    for (prep, up) in prepared.iter().zip(uploaded) {
        let frame = &frames[prep.frame_idx];
        let fnm = frame
            .noise_model
            .unwrap_or_else(|| DngNoiseModel::from_iso(DEFAULT_BURST_NOISE_ISO));
        let frm_wb = frame.wb_gains_rgb.map(|g| g.max(1.0));
        let warp = read_gpu_member_warp((width, height), cfa, prep, up)?;
        record_gpu_member_variance(
            &mut vtrack,
            (ref_slice, &frame.cfa_f32[..count]),
            (w, h),
            cfa,
            &warp,
            (&ref_wb, &frm_wb, rnm, fnm),
            (prep.spec, frame.noise_model),
        );
    }
    Ok(vtrack.resolve((w, h), None, ref_frame.noise_model))
}
