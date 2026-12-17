//! Standalone GPU dispatchers for 3-pass `bayer_prepare_and_hlrecon.tmpl.wgsl` (including
//! strip-tiled execution for `> 128 MiB` `cfa_f32` frames such as `50 MP` `8160×6144`),
//! workgroup-tiled `demosaic_rcd.tmpl.wgsl`, `auto_ca.tmpl.wgsl`, and 4-iteration clip-safe
//! `capture_deconv_rl.tmpl.wgsl`.

use std::sync::Arc;

use gpu_compute::{CommandStream, ComputeKernel, DeviceError, Result, TypedBuffer};

use super::{
    FilmicComputePipeline, arena::CheckedOutArenaSlot, scene_linear::rgba_f32_to_rgb_f32_unbounded,
};
use crate::{
    constants::{
        CAPTURE_DECONV_RL_ITERATIONS, HLRECON_APPLY_STRIP_HALO_ROWS, HLRECON_MASK_CELL_SIZE,
        HLRECON_STRIP_HALO_ROWS, HLRECON_STRIP_ROW_ALIGN, RGB_CHANNELS,
    },
    gpu_compute_kernels::{OPAQUE_ALPHA, RgbaPixel},
    pipeline::{
        cfa::BayerCfa,
        raw::{
            AutoCaUniforms, BayerPrepareHlreconConfig, BayerPrepareHlreconUniforms,
            CaptureDeconvConfig, CaptureDeconvUniforms, DemosaicRcdConfig, DemosaicRcdUniforms,
            LateralCaPolynomial,
        },
    },
    tiling::requires_tiling,
};

const CHROMA_STATS_WORDS: usize = 6;
const BITS_PER_U16: u32 = 16;
const F32_BYTES: u64 = 4;

fn pack_u16_rows_for_gpu(samples: &[u16], dst: &mut [u32], width: usize, height: usize) {
    let row_stride_u32 = width.div_ceil(2);
    for y in 0..height {
        let src_row = &samples[y * width..(y + 1) * width];
        let dst_row = &mut dst[y * row_stride_u32..(y + 1) * row_stride_u32];
        let (pairs, rem) = src_row.as_chunks::<2>();
        for (dst_w, &[s0, s1]) in dst_row.iter_mut().zip(pairs.iter()) {
            *dst_w = u32::from(s0) | (u32::from(s1) << BITS_PER_U16);
        }
        if let Some(&last) = rem.first() {
            dst_row[pairs.len()] = u32::from(last);
        }
    }
}

pub(super) struct CaptureDeconvGpuScratch<'a> {
    pub(super) y_obs: CheckedOutArenaSlot<'a, f32>,
    pub(super) mask: CheckedOutArenaSlot<'a, f32>,
    pub(super) y_src: CheckedOutArenaSlot<'a, f32>,
    pub(super) y_dst: CheckedOutArenaSlot<'a, f32>,
    pub(super) uniform_buf: TypedBuffer<CaptureDeconvUniforms>,
    pub(super) run_rl_passes: bool,
}

impl CaptureDeconvGpuScratch<'_> {
    fn release(self, on_error: bool) {
        let Self {
            y_obs,
            mask,
            y_src,
            y_dst,
            uniform_buf,
            ..
        } = self;
        drop(uniform_buf);
        if on_error {
            y_dst.discard_on_error();
            y_src.discard_on_error();
            mask.discard_on_error();
            y_obs.discard_on_error();
        } else {
            drop((y_dst, y_src, mask, y_obs));
        }
    }
}

struct UntiledPrepareBufs<'a> {
    input: &'a TypedBuffer<u32>,
    prepared: &'a TypedBuffer<f32>,
    clip_mask: &'a TypedBuffer<u32>,
    chroma_stats: &'a TypedBuffer<i32>,
    output: &'a TypedBuffer<f32>,
    uniform: &'a TypedBuffer<BayerPrepareHlreconUniforms>,
    gain: &'a TypedBuffer<f32>,
}

struct PrepareStripGpuScratch {
    in_buf: TypedBuffer<u32>,
    prepared_buf: TypedBuffer<f32>,
    clip_mask_buf: TypedBuffer<u32>,
    chroma_stats_buf: TypedBuffer<i32>,
    out_buf: TypedBuffer<f32>,
    uniform_buf: TypedBuffer<BayerPrepareHlreconUniforms>,
    gain_buf: TypedBuffer<f32>,
    zero_mask: Vec<u32>,
    mask_w: usize,
    interior_step: usize,
}

impl FilmicComputePipeline {
    fn resolve_prepare_hlrecon_kernels(
        &self,
        has_gm: bool,
    ) -> Result<(&dyn ComputeKernel, &dyn ComputeKernel, &dyn ComputeKernel)> {
        if has_gm {
            Ok((
                self.kernels.bayer_prepare_hlrecon_p0_gm.kernel()?.as_ref(),
                self.kernels.bayer_prepare_hlrecon_p1_gm.kernel()?.as_ref(),
                self.kernels.bayer_prepare_hlrecon_p2_gm.kernel()?.as_ref(),
            ))
        } else {
            Ok((
                self.kernels.bayer_prepare_hlrecon_p0.kernel()?.as_ref(),
                self.kernels.bayer_prepare_hlrecon_p1.kernel()?.as_ref(),
                self.kernels.bayer_prepare_hlrecon_p2.kernel()?.as_ref(),
            ))
        }
    }

    fn allocate_prepare_strip_scratch(
        &self,
        (w, h): (usize, usize),
        base_uniforms: BayerPrepareHlreconUniforms,
        gm_slice: &[f32],
        max_binding_bytes: u64,
    ) -> Result<PrepareStripGpuScratch> {
        let max_strip_px =
            usize::try_from((max_binding_bytes / F32_BYTES).max(1)).unwrap_or(usize::MAX);
        let raw_strip_rows = max_strip_px / w.max(1);
        let min_viable_rows = 2 * HLRECON_STRIP_HALO_ROWS + HLRECON_STRIP_ROW_ALIGN;
        let eff_max_rows = raw_strip_rows.max(min_viable_rows);
        let raw_step = eff_max_rows.saturating_sub(2 * HLRECON_STRIP_HALO_ROWS);
        let interior_step = ((raw_step / HLRECON_STRIP_ROW_ALIGN) * HLRECON_STRIP_ROW_ALIGN)
            .max(HLRECON_STRIP_ROW_ALIGN);
        let max_pad_h = interior_step
            .saturating_add(2 * HLRECON_STRIP_HALO_ROWS)
            .min(h)
            .max(1);

        let alloc_px = w
            .checked_mul(max_pad_h)
            .ok_or_else(|| DeviceError::Backend {
                message: format!("Strip pixel count overflow for {w}x{max_pad_h}"),
            })?;
        let packed_words =
            max_pad_h
                .checked_mul(w.div_ceil(2))
                .ok_or_else(|| DeviceError::Backend {
                    message: format!("Strip packed u32 overflow for {w}x{max_pad_h}"),
                })?;
        let mask_w = w.div_ceil(HLRECON_MASK_CELL_SIZE);
        let max_strip_mask_h = max_pad_h.div_ceil(HLRECON_MASK_CELL_SIZE);
        let max_mask_cells =
            mask_w
                .checked_mul(max_strip_mask_h)
                .ok_or_else(|| DeviceError::Backend {
                    message: format!("Strip clip mask overflow for {mask_w}x{max_strip_mask_h}"),
                })?;
        let zero_mask = vec![0_u32; max_mask_cells];
        Ok(PrepareStripGpuScratch {
            in_buf: TypedBuffer::<u32>::storage(&self.device, packed_words)?,
            prepared_buf: TypedBuffer::<f32>::storage(&self.device, alloc_px)?,
            clip_mask_buf: TypedBuffer::<u32>::storage_from(&self.device, &zero_mask)?,
            chroma_stats_buf: TypedBuffer::<i32>::storage_from(
                &self.device,
                &[0_i32; CHROMA_STATS_WORDS],
            )?,
            out_buf: TypedBuffer::<f32>::storage(&self.device, alloc_px)?,
            uniform_buf: TypedBuffer::<BayerPrepareHlreconUniforms>::uniform_from(
                &self.device,
                &[base_uniforms],
            )?,
            gain_buf: TypedBuffer::<f32>::storage_from(&self.device, gm_slice)?,
            zero_mask,
            mask_w,
            interior_step,
        })
    }

    fn run_prepare_hlrecon_strip_sweep1(
        &self,
        (stream, started_any): (&mut CommandStream, &mut bool),
        (w, h, pixel_count): (usize, usize, usize),
        samples: &[u16],
        base_uniforms: BayerPrepareHlreconUniforms,
        (k0, k1, run_hlrecon): (&dyn ComputeKernel, &dyn ComputeKernel, bool),
        sc: &PrepareStripGpuScratch,
    ) -> Result<(Vec<f32>, Vec<u32>, usize)> {
        let w_u32 = base_uniforms.dims_and_cfa[0];
        let mw_u32 = base_uniforms.dims_and_cfa[2];
        let row_stride_u32 = w.div_ceil(2);
        let full_mask_h = h.div_ceil(HLRECON_MASK_CELL_SIZE);
        let mut full_prep = vec![0.0_f32; pixel_count];
        let mut full_mask = if run_hlrecon {
            vec![0_u32; sc.mask_w * full_mask_h]
        } else {
            Vec::new()
        };
        let mut int_y0 = 0_usize;
        while int_y0 < h {
            if *started_any {
                crate::workload_priority::yield_to_live_preview_if_active();
                stream.begin()?;
            }
            *started_any = true;
            let int_y1 = (int_y0 + sc.interior_step).min(h);
            let pad_y0 = int_y0.saturating_sub(HLRECON_STRIP_HALO_ROWS);
            let pad_y1 = (int_y1 + HLRECON_STRIP_HALO_ROWS).min(h);
            let pad_h = pad_y1 - pad_y0;
            let strip_mask_h = pad_h.div_ceil(HLRECON_MASK_CELL_SIZE);
            let red_y0 = (int_y0 - pad_y0) / HLRECON_MASK_CELL_SIZE;
            let red_y1 = (int_y1 - pad_y0).div_ceil(HLRECON_MASK_CELL_SIZE);
            let packed_len = pad_h * row_stride_u32;
            sc.in_buf.with_mut_slice(|dst| {
                pack_u16_rows_for_gpu(
                    &samples[pad_y0 * w..pad_y1 * w],
                    &mut dst[..packed_len],
                    w,
                    pad_h,
                );
            })?;
            sc.clip_mask_buf
                .write(&sc.zero_mask[..sc.mask_w * strip_mask_h])?;
            let strip_u = base_uniforms.for_strip(
                u32::try_from(pad_y0).unwrap_or(0),
                u32::try_from(pad_h).unwrap_or(1),
                u32::try_from(strip_mask_h).unwrap_or(1),
                (
                    u32::try_from(red_y0).unwrap_or(0),
                    u32::try_from(red_y1).unwrap_or(0),
                ),
            );
            sc.uniform_buf.write(&[strip_u])?;
            let (ph_u32, smh_u32) = (strip_u.dims_and_cfa[1], strip_u.mask_and_flags[0]);
            stream.dispatch(
                k0,
                k0.grid(w_u32, ph_u32),
                &[
                    &sc.in_buf,
                    &sc.prepared_buf,
                    &sc.clip_mask_buf,
                    &sc.chroma_stats_buf,
                    &sc.out_buf,
                    &sc.uniform_buf,
                    &sc.gain_buf,
                ],
            )?;
            if run_hlrecon {
                stream.barrier_compute()?;
                stream.dispatch(
                    k1,
                    k1.grid(mw_u32, smh_u32),
                    &[
                        &sc.in_buf,
                        &sc.prepared_buf,
                        &sc.clip_mask_buf,
                        &sc.chroma_stats_buf,
                        &sc.out_buf,
                        &sc.uniform_buf,
                        &sc.gain_buf,
                    ],
                )?;
            }
            self.submit_stream_sync(stream)?;
            let local_y0 = int_y0 - pad_y0;
            let int_rows = int_y1 - int_y0;
            sc.prepared_buf.with_slice(|src| {
                let s0 = local_y0 * w;
                full_prep[int_y0 * w..int_y1 * w].copy_from_slice(&src[s0..s0 + int_rows * w]);
            })?;
            if run_hlrecon {
                let dst_my0 = int_y0 / HLRECON_MASK_CELL_SIZE;
                let copy_mrows = (red_y1 - red_y0).min(full_mask_h.saturating_sub(dst_my0));
                sc.clip_mask_buf.with_slice(|src| {
                    let s0 = red_y0 * sc.mask_w;
                    let len = copy_mrows * sc.mask_w;
                    full_mask[dst_my0 * sc.mask_w..dst_my0 * sc.mask_w + len]
                        .copy_from_slice(&src[s0..s0 + len]);
                })?;
            }
            int_y0 = int_y1;
        }
        Ok((full_prep, full_mask, full_mask_h))
    }

    fn run_prepare_hlrecon_strip_sweep2_in_place(
        &self,
        (stream, started_any): (&mut CommandStream, &mut bool),
        (w, h): (usize, usize),
        full_prep: &mut [f32],
        base_uniforms: BayerPrepareHlreconUniforms,
        k2: &dyn ComputeKernel,
        sc: &PrepareStripGpuScratch,
    ) -> Result<()> {
        let w_u32 = base_uniforms.dims_and_cfa[0];
        let mut prev_tail = Vec::<f32>::new();
        let mut prev_tail_y0 = 0_usize;
        let mut int_y0 = 0_usize;
        while int_y0 < h {
            if *started_any {
                crate::workload_priority::yield_to_live_preview_if_active();
                stream.begin()?;
            }
            *started_any = true;
            let int_y1 = (int_y0 + sc.interior_step).min(h);
            let pad_y0 = int_y0.saturating_sub(HLRECON_APPLY_STRIP_HALO_ROWS);
            let pad_y1 = (int_y1 + HLRECON_APPLY_STRIP_HALO_ROWS).min(h);
            let pad_h = pad_y1 - pad_y0;
            let strip_mask_h = pad_h.div_ceil(HLRECON_MASK_CELL_SIZE);
            let top_halo_rows = int_y0 - pad_y0;
            sc.prepared_buf.with_mut_slice(|dst| {
                if top_halo_rows > 0 {
                    let tail_off = (pad_y0 - prev_tail_y0) * w;
                    dst[..top_halo_rows * w]
                        .copy_from_slice(&prev_tail[tail_off..tail_off + top_halo_rows * w]);
                }
                let rem_rows = pad_y1 - int_y0;
                dst[top_halo_rows * w..(top_halo_rows + rem_rows) * w]
                    .copy_from_slice(&full_prep[int_y0 * w..pad_y1 * w]);
            })?;
            let next_tail_y0 = int_y1.saturating_sub(HLRECON_APPLY_STRIP_HALO_ROWS);
            prev_tail.clear();
            prev_tail.extend_from_slice(&full_prep[next_tail_y0 * w..int_y1 * w]);
            prev_tail_y0 = next_tail_y0;

            let strip_u = base_uniforms.for_strip(
                u32::try_from(pad_y0).unwrap_or(0),
                u32::try_from(pad_h).unwrap_or(1),
                u32::try_from(strip_mask_h).unwrap_or(1),
                (0, 0),
            );
            sc.uniform_buf.write(&[strip_u])?;
            let ph_u32 = strip_u.dims_and_cfa[1];
            stream.dispatch(
                k2,
                k2.grid(w_u32, ph_u32),
                &[
                    &sc.in_buf,
                    &sc.prepared_buf,
                    &sc.clip_mask_buf,
                    &sc.chroma_stats_buf,
                    &sc.out_buf,
                    &sc.uniform_buf,
                    &sc.gain_buf,
                ],
            )?;
            self.submit_stream_sync(stream)?;
            let int_rows = int_y1 - int_y0;
            sc.out_buf.with_slice(|src| {
                let s0 = top_halo_rows * w;
                full_prep[int_y0 * w..int_y1 * w].copy_from_slice(&src[s0..s0 + int_rows * w]);
            })?;
            int_y0 = int_y1;
        }
        Ok(())
    }

    fn prepare_and_hlrecon_bayer_strip_tiled(
        &self,
        cfg: &BayerPrepareHlreconConfig<'_>,
        samples: &[u16],
        base_uniforms: BayerPrepareHlreconUniforms,
        packed_gm: Option<&dng_io::PackedDngGainMap>,
        max_binding_bytes: u64,
    ) -> Result<Vec<f32>> {
        let (w, h) = (cfg.width, cfg.height);
        let pixel_count = w.checked_mul(h).ok_or_else(|| DeviceError::Backend {
            message: format!("Pixel count overflow for {w}x{h}"),
        })?;
        let has_gm = packed_gm.is_some_and(|gm| !gm.planes.is_empty());
        let gm_slice: &[f32] = match packed_gm {
            Some(gm) if !gm.planes.is_empty() => &gm.planes,
            _ => &[1.0_f32],
        };
        let (k0, k1, k2) = self.resolve_prepare_hlrecon_kernels(has_gm)?;
        let sc = self.allocate_prepare_strip_scratch(
            (w, h),
            base_uniforms,
            gm_slice,
            max_binding_bytes,
        )?;
        // Ephemeral CommandStream reused across strips and dropped before pyramid escalation so
        // temporary strip buffers never poison `self.command_streams` or bloat peak VRAM.
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let mut started_any = false;

        let sweep1 = self.run_prepare_hlrecon_strip_sweep1(
            (&mut stream, &mut started_any),
            (w, h, pixel_count),
            samples,
            base_uniforms,
            (k0, k1, cfg.highlight_recon),
            &sc,
        );
        let (mut full_prep, full_mask, full_mask_h) = match sweep1 {
            Ok(res) => res,
            Err(err) => {
                drop((stream, sc));
                return Err(err);
            }
        };
        if !cfg.highlight_recon || !full_mask.iter().any(|&v| v != 0) {
            drop((stream, sc));
            return Ok(full_prep);
        }
        let wide =
            raw_develop::mask_u32_has_wide_clipped_cluster(&full_mask, (sc.mask_w, full_mask_h));
        drop(full_mask);
        if wide {
            drop((stream, sc));
            let pyr_cfg = raw_develop::HlreconPyramidConfig::bayer(w, h, cfg.cfa, cfg.wb_gains_rgb);
            return self.reconstruct_highlights_pyramid_with_gain_map_and_limit(
                &pyr_cfg,
                &full_prep,
                packed_gm,
                max_binding_bytes,
            );
        }
        let sweep2 = self.run_prepare_hlrecon_strip_sweep2_in_place(
            (&mut stream, &mut started_any),
            (w, h),
            &mut full_prep,
            base_uniforms,
            k2,
            &sc,
        );
        drop((stream, sc));
        sweep2?;
        Ok(full_prep)
    }

    /// Executes the 3-kernel `bayer_prepare_and_hlrecon.tmpl.wgsl` pipeline (`raw_prepare_and_mask`
    /// -> `hlrecon_opposed_reduce` -> `hlrecon_opposed_apply`) on `self.device`, automatically
    /// switching to strip-tiled execution when `width * height * 4` exceeds the storage binding
    /// limit (e.g. `50 MP` `8160×6144` = `200.5 MB > 128 MiB`).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid, `GainMap` packing fails, or GPU
    /// allocation/dispatch fails.
    pub fn prepare_and_hlrecon_bayer(
        &self,
        cfg: &BayerPrepareHlreconConfig<'_>,
        samples: &[u16],
    ) -> Result<Vec<f32>> {
        self.prepare_and_hlrecon_bayer_with_limit(
            cfg,
            samples,
            self.effective_max_storage_binding_bytes(),
        )
    }

    fn dispatch_untiled_hlrecon_stage(
        &self,
        stream: &mut CommandStream,
        (w, h, cfa): (usize, usize, BayerCfa),
        uniforms: &BayerPrepareHlreconUniforms,
        packed_gm: Option<&dng_io::PackedDngGainMap>,
        (k1, k2, wide): (&dyn ComputeKernel, &dyn ComputeKernel, bool),
        bufs: &UntiledPrepareBufs<'_>,
    ) -> Result<Vec<f32>> {
        let pixel_count = w.saturating_mul(h);
        if wide {
            let wb = [
                uniforms.channel_wb[0],
                uniforms.channel_wb[1],
                uniforms.channel_wb[2],
            ];
            let pyr_cfg = raw_develop::HlreconPyramidConfig::bayer(w, h, cfa, wb);
            let pyr_kernels =
                super::hlrecon_pyramid_gpu::get_or_compile_hlpyr_kernels(&self.device)?;
            stream.begin()?;
            let scratch = raw_develop::RawDevelopGpuPipeline::record_hlrecon_pyramid_passes(
                &self.device,
                &pyr_kernels,
                stream,
                &pyr_cfg,
                (bufs.prepared, bufs.output, bufs.gain),
                packed_gm,
                0,
            )?;
            self.submit_stream_sync(stream)?;
            drop(scratch);
            return bufs.output.with_slice(|s| s[..pixel_count].to_vec());
        }
        let (w_u32, h_u32) = (uniforms.dims_and_cfa[0], uniforms.dims_and_cfa[1]);
        let (mc, mr) = (uniforms.dims_and_cfa[2], uniforms.mask_and_flags[0]);
        stream.begin()?;
        stream.dispatch(
            k1,
            k1.grid(mc, mr),
            &[
                bufs.input,
                bufs.prepared,
                bufs.clip_mask,
                bufs.chroma_stats,
                bufs.output,
                bufs.uniform,
                bufs.gain,
            ],
        )?;
        stream.barrier_compute()?;
        stream.dispatch(
            k2,
            k2.grid(w_u32, h_u32),
            &[
                bufs.input,
                bufs.prepared,
                bufs.clip_mask,
                bufs.chroma_stats,
                bufs.output,
                bufs.uniform,
                bufs.gain,
            ],
        )?;
        self.submit_stream_sync(stream)?;
        bufs.output.with_slice(|s| s[..pixel_count].to_vec())
    }

    fn prepare_and_hlrecon_bayer_untiled_with_noise(
        &self,
        (w, h, pixel_count): (usize, usize, usize),
        samples: &[u16],
        uniforms: BayerPrepareHlreconUniforms,
        cfa: BayerCfa,
        packed_gm: Option<&dng_io::PackedDngGainMap>,
    ) -> Result<Vec<f32>> {
        let packed_words = h
            .checked_mul(w.div_ceil(2))
            .ok_or_else(|| DeviceError::Backend {
                message: format!("Packed u32 word count overflow for {w}x{h}"),
            })?;
        let (mask_w, mask_h) = (
            w.div_ceil(HLRECON_MASK_CELL_SIZE),
            h.div_ceil(HLRECON_MASK_CELL_SIZE),
        );
        let mask_cells = mask_w
            .checked_mul(mask_h)
            .ok_or_else(|| DeviceError::Backend {
                message: format!("Clip mask cell count overflow for {mask_w}x{mask_h}"),
            })?;
        let has_gm = packed_gm.is_some_and(|gm| !gm.planes.is_empty());
        let gm_slice: &[f32] = match packed_gm {
            Some(gm) if !gm.planes.is_empty() => &gm.planes,
            _ => &[1.0_f32],
        };

        let in_buf = TypedBuffer::<u32>::storage_with(&self.device, packed_words, |dst| {
            pack_u16_rows_for_gpu(samples, dst, w, h);
        })?;
        let prepared_buf = self.arena_checkout_f32(pixel_count)?;
        let clip_mask_buf =
            TypedBuffer::<u32>::storage_from(&self.device, &vec![0_u32; mask_cells])?;
        let chroma_stats_buf =
            TypedBuffer::<i32>::storage_from(&self.device, &[0_i32; CHROMA_STATS_WORDS])?;
        let out_buf = self.arena_checkout_f32(pixel_count)?;
        let uniform_buf =
            TypedBuffer::<BayerPrepareHlreconUniforms>::uniform_from(&self.device, &[uniforms])?;
        let gain_buf = TypedBuffer::<f32>::storage_from(&self.device, gm_slice)?;

        let (k0, k1, k2) = self.resolve_prepare_hlrecon_kernels(has_gm)?;

        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let (w_u32, h_u32) = (uniforms.dims_and_cfa[0], uniforms.dims_and_cfa[1]);
        let exec_res = (|| -> Result<Vec<f32>> {
            stream.dispatch(
                k0,
                k0.grid(w_u32, h_u32),
                &[
                    &in_buf,
                    &*prepared_buf,
                    &clip_mask_buf,
                    &chroma_stats_buf,
                    &*out_buf,
                    &uniform_buf,
                    &gain_buf,
                ],
            )?;
            self.submit_stream_sync(&mut stream)?;
            if uniforms.mask_and_flags[3] == 0 {
                return prepared_buf.with_slice(|s| s[..pixel_count].to_vec());
            }
            let (any_clipped, wide) = clip_mask_buf.with_slice(|m| {
                let any = m.iter().any(|&v| v != 0);
                let is_wide =
                    any && raw_develop::mask_u32_has_wide_clipped_cluster(m, (mask_w, mask_h));
                (any, is_wide)
            })?;
            if !any_clipped {
                return prepared_buf.with_slice(|s| s[..pixel_count].to_vec());
            }
            self.dispatch_untiled_hlrecon_stage(
                &mut stream,
                (w, h, cfa),
                &uniforms,
                packed_gm,
                (k1, k2, wide),
                &UntiledPrepareBufs {
                    input: &in_buf,
                    prepared: &prepared_buf,
                    clip_mask: &clip_mask_buf,
                    chroma_stats: &chroma_stats_buf,
                    output: &out_buf,
                    uniform: &uniform_buf,
                    gain: &gain_buf,
                },
            )
        })();
        drop(stream);
        if exec_res.is_err() {
            out_buf.discard_on_error();
            prepared_buf.discard_on_error();
        } else {
            drop((out_buf, prepared_buf));
        }
        self.trim_scratch_buffers();
        exec_res
    }

    /// Variant of [`Self::prepare_and_hlrecon_bayer`] with an explicit per-binding byte ceiling.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid, `GainMap` packing fails, or GPU
    /// allocation/dispatch fails.
    pub fn prepare_and_hlrecon_bayer_with_limit(
        &self,
        cfg: &BayerPrepareHlreconConfig<'_>,
        samples: &[u16],
        max_binding_bytes: u64,
    ) -> Result<Vec<f32>> {
        self.prepare_and_hlrecon_bayer_with_noise_and_limit(cfg, samples, None, max_binding_bytes)
    }

    /// Variant of [`Self::prepare_and_hlrecon_bayer`] with optional explicit `(noise_a, noise_b)`
    /// Poisson-Gaussian sensor noise parameters (preserved across both untiled and `50 MP`
    /// strip-tiled dispatches) and an explicit per-binding byte ceiling.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid, `GainMap` packing fails, or GPU
    /// allocation/dispatch fails.
    pub fn prepare_and_hlrecon_bayer_with_noise_and_limit(
        &self,
        cfg: &BayerPrepareHlreconConfig<'_>,
        samples: &[u16],
        noise_ab: Option<(f32, f32)>,
        max_binding_bytes: u64,
    ) -> Result<Vec<f32>> {
        self.prepare_and_hlrecon_bayer_with_noise_dpc_and_limit(
            cfg,
            samples,
            noise_ab,
            1.0,
            max_binding_bytes,
        )
    }

    /// Variant of [`Self::prepare_and_hlrecon_bayer_with_noise_and_limit`] adding an explicit
    /// Pass-0 defective-pixel threshold multiplier `dpc_scale` (`1.0` at default recipe).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid, `GainMap` packing fails, or GPU
    /// allocation/dispatch fails.
    pub fn prepare_and_hlrecon_bayer_with_noise_dpc_and_limit(
        &self,
        cfg: &BayerPrepareHlreconConfig<'_>,
        samples: &[u16],
        noise_ab: Option<(f32, f32)>,
        dpc_scale: f32,
        max_binding_bytes: u64,
    ) -> Result<Vec<f32>> {
        let (w, h) = (cfg.width, cfg.height);
        if w == 0 || h == 0 || samples.len() < w.saturating_mul(h) {
            return Err(DeviceError::Backend {
                message: format!("Invalid Bayer dimensions or sample length: {w}x{h}"),
            });
        }
        let (mut uniforms, packed_gm) = match noise_ab {
            Some(ab) => cfg.to_gpu_uniforms_with_noise_and_dpc(ab, dpc_scale),
            None => cfg.to_gpu_uniforms_and_gain_map().map(|(mut u, gm)| {
                if dpc_scale.is_finite() && dpc_scale > 0.0 {
                    u.noise_params[2] = dpc_scale;
                }
                (u, gm)
            }),
        }
        .ok_or_else(|| DeviceError::Backend {
            message: format!("Failed to build GPU BayerPrepareHlreconUniforms for {w}x{h}"),
        })?;
        if !(uniforms.noise_params[2].is_finite() && uniforms.noise_params[2] > 0.0) {
            uniforms.noise_params[2] = 1.0;
        }

        let pixel_count = w.checked_mul(h).ok_or_else(|| DeviceError::Backend {
            message: format!("Pixel count overflow for {w}x{h}"),
        })?;
        let cfa_f32_bytes = (pixel_count as u64).saturating_mul(F32_BYTES);
        let l0_bytes = if cfg.highlight_recon {
            raw_develop::HlreconPyramidConfig::bayer(w, h, cfg.cfa, cfg.wb_gains_rgb)
                .l0_binding_bytes()
                .unwrap_or(u64::MAX)
        } else {
            0
        };
        if cfa_f32_bytes > max_binding_bytes || l0_bytes > max_binding_bytes {
            return self.prepare_and_hlrecon_bayer_strip_tiled(
                cfg,
                samples,
                uniforms,
                packed_gm.as_ref(),
                max_binding_bytes,
            );
        }
        self.prepare_and_hlrecon_bayer_untiled_with_noise(
            (w, h, pixel_count),
            samples,
            uniforms,
            cfg.cfa,
            packed_gm.as_ref(),
        )
    }

    pub(super) fn allocate_capture_deconv_scratch(
        &self,
        pixel_count: usize,
        (width, height): (u32, u32),
        cfg: &CaptureDeconvConfig,
        rec2020_transform: Option<(&[[f32; 3]; 3], f32)>,
    ) -> Result<CaptureDeconvGpuScratch<'_>> {
        let run_rl_passes = cfg.is_active();
        let buf_len = if run_rl_passes { pixel_count } else { 1 };
        let uniforms = cfg.to_gpu_uniforms(width, height, rec2020_transform);
        Ok(CaptureDeconvGpuScratch {
            y_obs: self.arena_checkout_f32(buf_len)?,
            mask: self.arena_checkout_f32(buf_len)?,
            y_src: self.arena_checkout_f32(buf_len)?,
            y_dst: self.arena_checkout_f32(buf_len)?,
            uniform_buf: TypedBuffer::<CaptureDeconvUniforms>::uniform_from(
                &self.device,
                &[uniforms],
            )?,
            run_rl_passes,
        })
    }

    pub(super) fn record_capture_deconv_rl_aliased(
        &self,
        stream: &mut CommandStream,
        (width, height): (u32, u32),
        (in_rgba, out_rgba): (&TypedBuffer<RgbaPixel>, &TypedBuffer<RgbaPixel>),
        (y_obs, mask, y_src, y_dst): (
            &TypedBuffer<f32>,
            &TypedBuffer<f32>,
            &TypedBuffer<f32>,
            &TypedBuffer<f32>,
        ),
        uniform_buf: &TypedBuffer<CaptureDeconvUniforms>,
        run_rl_passes: bool,
    ) -> Result<()> {
        let k2 = self.kernels.capture_deconv_rl_p2.kernel()?;
        if run_rl_passes {
            let k0 = self.kernels.capture_deconv_rl_p0.kernel()?;
            let k1 = self.kernels.capture_deconv_rl_p1.kernel()?;
            stream.dispatch(
                k0.as_ref(),
                k0.grid(width, height),
                &[in_rgba, y_obs, mask, y_src, y_dst, out_rgba, uniform_buf],
            )?;
            for iter in 0..CAPTURE_DECONV_RL_ITERATIONS {
                stream.barrier_compute()?;
                let (cur_y, nxt_y) = if iter % 2 == 0 {
                    (y_src, y_dst)
                } else {
                    (y_dst, y_src)
                };
                stream.dispatch(
                    k1.as_ref(),
                    k1.grid(width, height),
                    &[in_rgba, y_obs, mask, cur_y, nxt_y, out_rgba, uniform_buf],
                )?;
            }
            stream.barrier_compute()?;
        }
        stream.dispatch(
            k2.as_ref(),
            k2.grid(width, height),
            &[in_rgba, y_obs, mask, y_src, y_dst, out_rgba, uniform_buf],
        )
    }

    pub(super) fn record_capture_deconv_rl(
        &self,
        stream: &mut CommandStream,
        dims: (u32, u32),
        in_rgba: &TypedBuffer<RgbaPixel>,
        out_rgba: &TypedBuffer<RgbaPixel>,
        work: &CaptureDeconvGpuScratch<'_>,
    ) -> Result<()> {
        self.record_capture_deconv_rl_aliased(
            stream,
            dims,
            (in_rgba, out_rgba),
            (&work.y_obs, &work.mask, &work.y_src, &work.y_dst),
            &work.uniform_buf,
            work.run_rl_passes,
        )
    }

    /// Executes workgroup-tiled `demosaic_rcd.tmpl.wgsl` (`RCD` or High-ISO Dual `RCD + Wiener LMMSE`)
    /// on `self.device`, automatically tiling when `width * height * 16` exceeds the binding limit.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/slice length are invalid or GPU dispatch fails.
    pub fn demosaic_rcd_f32_with_config(
        &self,
        cfa_f32: &[f32],
        cfg: &DemosaicRcdConfig,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        self.demosaic_rcd_f32_with_limit(cfa_f32, cfg, self.effective_max_storage_binding_bytes())
    }

    /// Variant of [`Self::demosaic_rcd_f32_with_config`] with an explicit per-binding byte ceiling.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/slice length are invalid or GPU dispatch fails.
    pub fn demosaic_rcd_f32_with_limit(
        &self,
        cfa_f32: &[f32],
        cfg: &DemosaicRcdConfig,
        max_binding_bytes: u64,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        let pixel_count = Self::validate_cfa_input_len(cfa_f32, cfg.width, cfg.height)?;
        if requires_tiling(cfg.width, cfg.height, max_binding_bytes) {
            return self.demosaic_rcd_f32_tiled(&cfa_f32[..pixel_count], cfg, max_binding_bytes);
        }
        let in_buf = self.arena_checkout_f32(pixel_count)?;
        let out_rgba = self.arena_checkout_rgba(pixel_count)?;
        let exec_res = (|| -> Result<Vec<[f32; RGB_CHANNELS]>> {
            in_buf.with_mut_slice(|dst| {
                dst[..pixel_count].copy_from_slice(&cfa_f32[..pixel_count]);
            })?;
            let uniform_buf = TypedBuffer::<DemosaicRcdUniforms>::uniform_from(
                &self.device,
                &[cfg.to_gpu_uniforms()],
            )?;
            let kernel = if cfg.dual_lmmse {
                self.kernels.demosaic_rcd_dual.kernel()?
            } else {
                self.kernels.demosaic_rcd.kernel()?
            };
            let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
            stream.dispatch(
                kernel.as_ref(),
                kernel.grid(cfg.width, cfg.height),
                &[&*in_buf, &*out_rgba, &uniform_buf],
            )?;
            self.submit_stream_sync(&mut stream)?;
            drop(stream);
            out_rgba.with_slice(|pixels| rgba_f32_to_rgb_f32_unbounded(&pixels[..pixel_count]))
        })();
        if exec_res.is_err() {
            out_rgba.discard_on_error();
            in_buf.discard_on_error();
        } else {
            drop((out_rgba, in_buf));
        }
        self.trim_scratch_buffers();
        exec_res
    }

    /// Executes 4-iteration clip-safe, `mCoV` noise-gated multiplicative Richardson-Lucy optical
    /// PSF deconvolution (`capture_deconv_rl.tmpl.wgsl`) on a linear camera RGB plane on `self.device`,
    /// automatically tiling when `width * height * 16` exceeds the binding limit.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/slice length are invalid or GPU dispatch fails.
    pub fn capture_deconv_rl_f32(
        &self,
        cam_rgb: &[[f32; RGB_CHANNELS]],
        width: u32,
        height: u32,
        cfg: &CaptureDeconvConfig,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        self.capture_deconv_rl_f32_with_limit(
            cam_rgb,
            width,
            height,
            cfg,
            self.effective_max_storage_binding_bytes(),
        )
    }

    /// Variant of [`Self::capture_deconv_rl_f32`] with an explicit per-binding byte ceiling.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/slice length are invalid or GPU dispatch fails.
    pub fn capture_deconv_rl_f32_with_limit(
        &self,
        cam_rgb: &[[f32; RGB_CHANNELS]],
        width: u32,
        height: u32,
        cfg: &CaptureDeconvConfig,
        max_binding_bytes: u64,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        Self::ensure_positive_dimensions(width, height)?;
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        if cam_rgb.len() < pixel_count {
            return Err(DeviceError::Backend {
                message: format!(
                    "Camera RGB plane too short: {} pixels for {width}x{height} (need {pixel_count})",
                    cam_rgb.len()
                ),
            });
        }
        if !cfg.is_active() {
            return Ok(cam_rgb[..pixel_count].to_vec());
        }
        if requires_tiling(width, height, max_binding_bytes) {
            return self.capture_deconv_rl_f32_tiled(
                &cam_rgb[..pixel_count],
                (width, height),
                cfg,
                max_binding_bytes,
            );
        }
        let in_rgba = self.arena_checkout_rgba(pixel_count)?;
        let out_rgba = self.arena_checkout_rgba(pixel_count)?;
        let work = self.allocate_capture_deconv_scratch(pixel_count, (width, height), cfg, None)?;
        let exec_res = (|| -> Result<Vec<[f32; RGB_CHANNELS]>> {
            in_rgba.with_mut_slice(|dst| {
                for (d, &[r, g, b]) in dst[..pixel_count]
                    .iter_mut()
                    .zip(cam_rgb[..pixel_count].iter())
                {
                    *d = [r, g, b, OPAQUE_ALPHA];
                }
            })?;
            let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
            self.record_capture_deconv_rl(
                &mut stream,
                (width, height),
                &in_rgba,
                &out_rgba,
                &work,
            )?;
            self.submit_stream_sync(&mut stream)?;
            drop(stream);
            out_rgba.with_slice(|pixels| rgba_f32_to_rgb_f32_unbounded(&pixels[..pixel_count]))
        })();
        let failed = exec_res.is_err();
        work.release(failed);
        if failed {
            out_rgba.discard_on_error();
            in_rgba.discard_on_error();
        } else {
            drop((out_rgba, in_rgba));
        }
        self.trim_scratch_buffers();
        exec_res
    }

    /// Executes pre-demosaic `auto_ca.tmpl.wgsl` on `self.device` for an explicit [`LateralCaPolynomial`],
    /// leaving Green photosites 0-ULP unchanged and shifting Red/Blue on their `2×2` subgrids.
    ///
    /// Automatically tiles across `16 px`-halo GPU submissions when `width * height * 4` exceeds
    /// the storage binding limit (e.g. `50 MP` `8160×6144` = `200.5 MB > 128 MiB`).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU dispatch fails.
    pub fn auto_ca_cfa_f32(
        &self,
        cfa_f32: &[f32],
        dims: (u32, u32),
        cfa: BayerCfa,
        poly: LateralCaPolynomial,
    ) -> Result<Vec<f32>> {
        self.auto_ca_cfa_f32_with_limit(
            cfa_f32,
            dims,
            cfa,
            poly,
            self.effective_max_storage_binding_bytes(),
        )
    }

    /// Variant of [`Self::auto_ca_cfa_f32`] with an explicit per-binding byte ceiling.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU dispatch fails.
    pub fn auto_ca_cfa_f32_with_limit(
        &self,
        cfa_f32: &[f32],
        (width, height): (u32, u32),
        cfa: BayerCfa,
        poly: LateralCaPolynomial,
        max_binding_bytes: u64,
    ) -> Result<Vec<f32>> {
        let pixel_count = Self::validate_cfa_input_len(cfa_f32, width, height)?;
        if poly.red_c1_c2 == [0.0, 0.0] && poly.blue_c1_c2 == [0.0, 0.0] {
            return Ok(cfa_f32[..pixel_count].to_vec());
        }
        let cfa_f32_bytes = (pixel_count as u64).saturating_mul(F32_BYTES);
        if cfa_f32_bytes > max_binding_bytes {
            return self.auto_ca_cfa_f32_tiled(
                &cfa_f32[..pixel_count],
                (width, height),
                cfa,
                poly,
                max_binding_bytes,
            );
        }
        let in_buf = self.arena_checkout_f32(pixel_count)?;
        let out_buf = self.arena_checkout_f32(pixel_count)?;
        let exec_res = (|| -> Result<Vec<f32>> {
            in_buf.with_mut_slice(|dst| {
                dst[..pixel_count].copy_from_slice(&cfa_f32[..pixel_count]);
            })?;
            let uniform_buf = TypedBuffer::<AutoCaUniforms>::uniform_from(
                &self.device,
                &[poly.to_gpu_uniforms(width, height, cfa)],
            )?;
            let kernel = self.kernels.auto_ca.kernel()?;
            let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
            stream.dispatch(
                kernel.as_ref(),
                kernel.grid(width, height),
                &[&*in_buf, &*out_buf, &uniform_buf],
            )?;
            self.submit_stream_sync(&mut stream)?;
            drop(stream);
            out_buf.with_slice(|s| s[..pixel_count].to_vec())
        })();
        if exec_res.is_err() {
            out_buf.discard_on_error();
            in_buf.discard_on_error();
        } else {
            drop((out_buf, in_buf));
        }
        self.trim_scratch_buffers();
        exec_res
    }
}
