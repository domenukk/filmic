//! Halo-padded tiled GPU execution for scene-linear RAW pre-grade stages (`auto_ca` ->
//! `demosaic_rcd` -> `denoise_vst_atrous` -> `capture_deconv_rl`), preserving unbounded `> 1.0`
//! Opposed Highlight Reconstruction speculars and `< 0.0` signed shadow read noise unclipped.
//!
//! Pre-allocates one reusable set of tile GPU buffers and one recycled [`CommandStream`] outside
//! the tile loop so `12.5 MP` (`4080×3072`) and `50 MP` (`8160×6144`) captures execute with zero
//! per-tile `vkAllocateMemory` / `wgpu::Device::create_buffer` churn and zero intermediate host
//! float readbacks.

use std::sync::{Arc, PoisonError, atomic::Ordering};

use gpu_compute::{CommandStream, DeviceError, Result, TypedBuffer};

use super::{
    FilmicComputePipeline,
    arena::{PASS_NAME_FUSED_BAYER_TILE, PassTimerRecorder},
    scene_linear::SceneLinearBayerInput,
    scratch::{CheckedOutLutRef, GradeKernelMode, HalationBlurPass, ScratchGradeDispatch},
    vst_wavelet::CheckedOutVstScratch,
};
use crate::{
    color_science::MultiscalePyramidConfig,
    constants::{
        AUTO_CA_TILE_HALO_PX, CAPTURE_DECONV_TILE_HALO_PX, MAX_FUSED_BAYER_TILE_RGBA_BYTES,
        MAX_SCENE_LINEAR_PREGRADE_TILE_RGBA_BYTES, RCD_STANDALONE_TILE_HALO_PX, RGB_CHANNELS,
        SCENE_LINEAR_PREGRADE_LIGHT_TILE_HALO_PX, SCENE_LINEAR_PREGRADE_TILE_HALO_PX,
    },
    cpu_reference::wavelet_denoise::{
        WaveletDenoiseConfig, WaveletDenoiseRecipeExt, WaveletScaleMode,
        capture_wavelet_scale_mode_for_recipe,
    },
    gpu_compute_kernels::{RgbaPixel, create_push_constants},
    optics::{BackprojectedSourceRoi, required_spatial_halo_px},
    pipeline::{
        cfa::BayerCfa,
        dng_opcode::DngNoiseModel,
        raw::{
            AutoCaUniforms, CaptureDeconvConfig, CaptureDeconvRecipeExt, CaptureDeconvUniforms,
            DemosaicRcdConfig, DemosaicRcdRecipeExt, DemosaicRcdUniforms, LateralCaPolynomial,
        },
    },
    recipe::FilmRecipe,
    tiling::{
        TileRect, clamp_bayer_coord, copy_tile_interior_rgb,
        expand_and_align_roi_for_pyramid_bounded, has_warped_uv_budget_expansion,
        plan_tiles_from_binding_limit, plan_tiles_with_max_side, pyramid_capped_max_tile_side,
    },
};

const FUSED_MIN_HALO_PX: u32 = 16;
const FUSED_MIN_INTERIOR_SIDE_PX: u32 = 32;
const FUSED_HALO_MAX_SIDE_DIVISOR: u32 = 4;
const BYTES_PER_MIB: u64 = 1024 * 1024;

fn log_tiled_substage(
    stage: &str,
    (width, height): (u32, u32),
    tiles: usize,
    budget_bytes: u64,
    (tile_w, tile_h): (u32, u32),
) {
    let msg = format!(
        "capture sub-stage {stage}: {width}x{height} tiles={tiles} budget={}MiB tile={tile_w}x{tile_h}",
        budget_bytes / BYTES_PER_MIB,
    );
    log::debug!("{msg}");
    crate::perf_trace::write_log(&msg);
}

/// Returns `true` when `grade_recipe` has no cross-tile geometric UV warp (`lens_distortion`,
/// `keystone`, `desqueeze`, post-grade radial CA/dispersion, or optical flares), enabling direct
/// single-pass per-tile GPU fusion of Bayer pre-grade + color-matrix + `film_grade_image` with
/// zero intermediate full-frame `rec2020_plane` host allocation.
#[must_use]
pub(super) fn can_fuse_scene_linear_bayer_tiled(grade_recipe: &FilmRecipe) -> bool {
    !has_warped_uv_budget_expansion(grade_recipe) && !grade_recipe.has_active_guided_dehaze()
}

/// Returns `true` when double-buffered async tile overlap (`submit_async` + concurrent host tile
/// staging) is enabled for `tile_count` tiles (keeps mobile `Android`/`iOS` strictly serialized
/// under `gpu_submit_lock` for GPU watchdog safety, and `wasm32` single-threaded safe).
#[must_use]
pub(super) const fn can_overlap_async_tiles(tile_count: usize) -> bool {
    tile_count >= 2
        && !cfg!(target_arch = "wasm32")
        && !cfg!(target_os = "android")
        && !cfg!(target_os = "ios")
}

pub(super) fn fill_padded_cfa_tile_slice(
    dst: &mut [f32],
    src_cfa: &[f32],
    (frame_width, frame_height): (u32, u32),
    tile: &TileRect,
) {
    let tile_cols = tile.padded_w as usize;
    let tile_rows = tile.padded_h as usize;
    let frame_cols = frame_width as usize;
    let first_col = tile.padded_x as usize;
    let row_in_bounds = tile.padded_x.saturating_add(tile.padded_w) <= frame_width;

    for ty in 0..tile_rows {
        let toy = u32::try_from(ty).unwrap_or(u32::MAX);
        let src_y = clamp_bayer_coord(tile.padded_y.saturating_add(toy), frame_height);
        let src_row_start = (src_y as usize).saturating_mul(frame_cols);
        let dst_row = &mut dst[ty * tile_cols..(ty + 1) * tile_cols];
        if row_in_bounds
            && let Some(src_slice) =
                src_cfa.get(src_row_start + first_col..src_row_start + first_col + tile_cols)
        {
            dst_row.copy_from_slice(src_slice);
            continue;
        }
        for (tx, out_px) in dst_row.iter_mut().enumerate() {
            let tox = u32::try_from(tx).unwrap_or(u32::MAX);
            let src_x = clamp_bayer_coord(tile.padded_x.saturating_add(tox), frame_width);
            *out_px = src_cfa
                .get(src_row_start + src_x as usize)
                .copied()
                .unwrap_or(0.0);
        }
    }
}

pub(super) fn copy_tile_interior_rgba_to_rgb_f32(
    dst_plane: &mut [[f32; RGB_CHANNELS]],
    frame_width: u32,
    tile_rgba: &[RgbaPixel],
    tile: &TileRect,
) {
    let local_x = tile.interior_x.saturating_sub(tile.padded_x) as usize;
    let local_y = tile.interior_y.saturating_sub(tile.padded_y) as usize;
    let copy_cols = tile.interior_w as usize;
    let tile_cols = tile.padded_w as usize;
    let dst_cols = frame_width as usize;

    for iy in 0..(tile.interior_h as usize) {
        let src_start = (local_y + iy)
            .saturating_mul(tile_cols)
            .saturating_add(local_x);
        let dst_start = ((tile.interior_y as usize) + iy)
            .saturating_mul(dst_cols)
            .saturating_add(tile.interior_x as usize);
        if let (Some(src_row), Some(dst_row)) = (
            tile_rgba.get(src_start..src_start + copy_cols),
            dst_plane.get_mut(dst_start..dst_start + copy_cols),
        ) {
            for (dst_px, &[r, g, b, _]) in dst_row.iter_mut().zip(src_row.iter()) {
                *dst_px = [r, g, b];
            }
        }
    }
}

/// Cross-capture retained, stage-lifetime-aliased GPU tile buffer set:
/// - `f32_slot0` serves as pre-demosaic `cfa_in` and aliases post-VST RL deconvolution `y_obs`;
/// - `f32_slot1` (lazy) serves as pre-demosaic `auto_ca` output and aliases post-VST RL `mask`;
/// - `rl_y_pair` (lazy) holds RL deconvolution ping-pong planes `(y_src, y_dst)` (`2` extra `f32`
///   planes instead of `4`, cutting peak `f32` tile VRAM by `33%` when CA + deconvolution run).
pub(crate) struct CachedPregradeTileScratch {
    pub(crate) capacity: usize,
    f32_slot0: TypedBuffer<f32>,
    f32_slot1: Option<TypedBuffer<f32>>,
    rl_y_pair: Option<(TypedBuffer<f32>, TypedBuffer<f32>)>,
    dummy_f32: TypedBuffer<f32>,
    rcd_rgba: Option<TypedBuffer<RgbaPixel>>,
    deconv_rgba: Option<TypedBuffer<RgbaPixel>>,
}

struct SceneLinearTileScratch<'a> {
    pool: CachedPregradeTileScratch,
    ca: Option<(TypedBuffer<AutoCaUniforms>, LateralCaPolynomial)>,
    rcd_ubo: TypedBuffer<DemosaicRcdUniforms>,
    vst: Option<CheckedOutVstScratch<'a>>,
    deconv: Option<(TypedBuffer<CaptureDeconvUniforms>, bool, bool)>,
}

struct PregradeTileStageConfigs {
    rcd_base: DemosaicRcdConfig,
    vst_cfg: WaveletDenoiseConfig,
    deconv_cfg: CaptureDeconvConfig,
}

/// Parameters for tiled GPU scene-linear pre-grade execution.
pub(super) struct TiledSceneLinearPregradeSpec<'a> {
    pub(super) cfa_f32: &'a [f32],
    pub(super) full_dims: (u32, u32),
    pub(super) cfa: BayerCfa,
    pub(super) recipe: &'a FilmRecipe,
    pub(super) dng_noise: Option<DngNoiseModel>,
    pub(super) ca_poly: Option<LateralCaPolynomial>,
    pub(super) rec2020_transform: Option<(&'a [[f32; 3]; 3], f32)>,
    pub(super) max_binding_bytes: u64,
}

/// Parameters for single-pass fused tiled GPU Bayer pre-grade + color-matrix + `film_grade_image`.
pub(super) struct FusedBayerTiledSpec<'a> {
    pub(super) input: &'a SceneLinearBayerInput<'a>,
    pub(super) raw_recipe: &'a FilmRecipe,
    pub(super) grade_recipe: &'a FilmRecipe,
    pub(super) lut_floats: Option<&'a [f32]>,
    pub(super) dng_noise: Option<DngNoiseModel>,
    pub(super) ca_poly: Option<LateralCaPolynomial>,
    pub(super) max_binding_bytes: u64,
}

impl FilmicComputePipeline {
    pub(super) fn max_tile_pixel_capacity(tiles: &[TileRect]) -> usize {
        tiles
            .iter()
            .map(|t| (t.padded_w as usize).saturating_mul(t.padded_h as usize))
            .max()
            .unwrap_or(1)
            .max(1)
    }

    fn acquire_or_grow_pregrade_pool(
        &self,
        cap: usize,
        (need_slot1, need_rl, need_rcd_rgba, need_deconv_rgba): (bool, bool, bool, bool),
    ) -> Result<CachedPregradeTileScratch> {
        let cached = self
            .pregrade_tile_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let mut pool = match cached {
            Some(existing) if existing.capacity >= cap => {
                self.pregrade_tile_reuses.fetch_add(1, Ordering::Relaxed);
                existing
            }
            _ => CachedPregradeTileScratch {
                capacity: cap,
                f32_slot0: TypedBuffer::<f32>::storage(&self.device, cap)?,
                f32_slot1: None,
                rl_y_pair: None,
                dummy_f32: TypedBuffer::<f32>::storage(&self.device, 1)?,
                rcd_rgba: None,
                deconv_rgba: None,
            },
        };
        let target = pool.capacity;
        if need_slot1 && pool.f32_slot1.is_none() {
            pool.f32_slot1 = Some(TypedBuffer::<f32>::storage(&self.device, target)?);
        }
        if need_rl && pool.rl_y_pair.is_none() {
            pool.rl_y_pair = Some((
                TypedBuffer::<f32>::storage(&self.device, target)?,
                TypedBuffer::<f32>::storage(&self.device, target)?,
            ));
        }
        if need_rcd_rgba && pool.rcd_rgba.is_none() {
            pool.rcd_rgba = Some(TypedBuffer::<RgbaPixel>::storage(&self.device, target)?);
        }
        if need_deconv_rgba && pool.deconv_rgba.is_none() {
            pool.deconv_rgba = Some(TypedBuffer::<RgbaPixel>::storage(&self.device, target)?);
        }
        Ok(pool)
    }

    fn return_pregrade_pool(&self, pool: CachedPregradeTileScratch) {
        let mut guard = self
            .pregrade_tile_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let replace = guard
            .as_ref()
            .is_none_or(|cur| pool.capacity >= cur.capacity);
        if replace {
            *guard = Some(pool);
        }
    }

    pub(super) fn trim_pregrade_tile_scratch(&self) -> bool {
        let max_retained = self.max_retained_scratch_pixels();
        let mut guard = self
            .pregrade_tile_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if guard.as_ref().is_some_and(|s| s.capacity > max_retained) {
            *guard = None;
            return true;
        }
        false
    }

    fn allocate_scene_linear_tile_scratch(
        &self,
        max_tile_pixels: usize,
        init_tile_dims: (u32, u32),
        spec: &TiledSceneLinearPregradeSpec<'_>,
        stages: &PregradeTileStageConfigs,
    ) -> Result<SceneLinearTileScratch<'_>> {
        let active_ca = spec
            .ca_poly
            .filter(|p| p.red_c1_c2 != [0.0, 0.0] || p.blue_c1_c2 != [0.0, 0.0]);
        let run_rl = stages.deconv_cfg.is_active();
        let run_deconv = run_rl || spec.rec2020_transform.is_some();
        let vst = stages
            .vst_cfg
            .is_active()
            .then(|| {
                self.acquire_or_grow_vst_scratch(
                    max_tile_pixels,
                    &stages.vst_cfg,
                    init_tile_dims,
                    None,
                )
            })
            .transpose()?;
        let need_dedicated_rgba = vst.is_none();
        let pool = self.acquire_or_grow_pregrade_pool(
            max_tile_pixels,
            (
                active_ca.is_some() || run_rl,
                run_rl,
                need_dedicated_rgba,
                run_deconv && need_dedicated_rgba,
            ),
        )?;
        let ca = active_ca
            .map(|poly| -> Result<_> {
                let u =
                    poly.to_tiled_gpu_uniforms(init_tile_dims, (0, 0), spec.full_dims, spec.cfa);
                let ubo = TypedBuffer::<AutoCaUniforms>::uniform_from(&self.device, &[u])?;
                Ok((ubo, poly))
            })
            .transpose()?;
        let rcd_ubo = TypedBuffer::<DemosaicRcdUniforms>::uniform_from(
            &self.device,
            &[stages.rcd_base.to_gpu_uniforms()],
        )?;
        let deconv = run_deconv
            .then(|| -> Result<_> {
                let u = stages.deconv_cfg.to_gpu_uniforms(
                    init_tile_dims.0,
                    init_tile_dims.1,
                    spec.rec2020_transform,
                );
                let ubo = TypedBuffer::<CaptureDeconvUniforms>::uniform_from(&self.device, &[u])?;
                Ok((ubo, run_rl, need_dedicated_rgba))
            })
            .transpose()?;
        Ok(SceneLinearTileScratch {
            pool,
            ca,
            rcd_ubo,
            vst,
            deconv,
        })
    }

    fn upload_scene_linear_tile_cfa(
        in_cfa_buf: &TypedBuffer<f32>,
        tile: &TileRect,
        cfa_f32: &[f32],
        full_dims: (u32, u32),
    ) -> Result<()> {
        let tile_pixels = (tile.padded_w as usize).saturating_mul(tile.padded_h as usize);
        in_cfa_buf.with_mut_slice(|dst| {
            fill_padded_cfa_tile_slice(&mut dst[..tile_pixels], cfa_f32, full_dims, tile);
        })
    }

    fn upload_scene_linear_tile_uniforms(
        tile: &TileRect,
        spec: &TiledSceneLinearPregradeSpec<'_>,
        stages: &PregradeTileStageConfigs,
        scratch: &SceneLinearTileScratch<'_>,
    ) -> Result<DemosaicRcdConfig> {
        let (tw, th) = (tile.padded_w, tile.padded_h);
        if let Some((ref ca_ubo, poly)) = scratch.ca {
            let ca_u = poly.to_tiled_gpu_uniforms(
                (tw, th),
                (tile.padded_x, tile.padded_y),
                spec.full_dims,
                spec.cfa,
            );
            ca_ubo.write(&[ca_u])?;
        }
        let tile_rcd = DemosaicRcdConfig {
            width: tw,
            height: th,
            ..stages.rcd_base
        };
        scratch.rcd_ubo.write(&[tile_rcd.to_gpu_uniforms()])?;
        if let Some(ref vst) = scratch.vst {
            let num_scales = stages.vst_cfg.scale_mode.num_scales();
            for (s, ubo) in vst.scale_uniforms.iter().enumerate().take(num_scales) {
                ubo.write(&[stages.vst_cfg.to_gpu_uniforms(tw, th, s, None)])?;
            }
        }
        if let Some((ref deconv_ubo, _, _)) = scratch.deconv {
            deconv_ubo.write(&[stages.deconv_cfg.to_gpu_uniforms(
                tw,
                th,
                spec.rec2020_transform,
            )])?;
        }
        Ok(tile_rcd)
    }

    fn record_scene_linear_pregrade_tile_stages(
        &self,
        stream: &mut CommandStream,
        tile: &TileRect,
        spec: &TiledSceneLinearPregradeSpec<'_>,
        stages: &PregradeTileStageConfigs,
        scratch: &SceneLinearTileScratch<'_>,
        (in_cfa_buf, deconv_out_override): (&TypedBuffer<f32>, Option<&TypedBuffer<RgbaPixel>>),
    ) -> Result<()> {
        let (tw, th) = (tile.padded_w, tile.padded_h);
        let tile_rcd = Self::upload_scene_linear_tile_uniforms(tile, spec, stages, scratch)?;
        let rcd_dst = match (&scratch.vst, &scratch.pool.rcd_rgba) {
            (Some(vst), _) => &vst.in_buf,
            (None, Some(buf)) => buf,
            (None, None) => {
                return Err(DeviceError::Backend {
                    message: "Missing RCD destination buffer in SceneLinearTileScratch".to_owned(),
                });
            }
        };
        let cfa_after_ca =
            if let (Some((ca_ubo, _)), Some(ca_out)) = (&scratch.ca, &scratch.pool.f32_slot1) {
                let ca_k = self.kernels.auto_ca.kernel()?;
                stream.dispatch(
                    ca_k.as_ref(),
                    ca_k.grid(tw, th),
                    &[in_cfa_buf, ca_out, ca_ubo],
                )?;
                stream.barrier_compute()?;
                ca_out
            } else {
                in_cfa_buf
            };
        let rcd_kernel = if tile_rcd.dual_lmmse {
            self.kernels.demosaic_rcd_dual.kernel()?
        } else {
            self.kernels.demosaic_rcd.kernel()?
        };
        stream.dispatch(
            rcd_kernel.as_ref(),
            rcd_kernel.grid(tw, th),
            &[cfa_after_ca, rcd_dst, &scratch.rcd_ubo],
        )?;
        let post_vst = if let Some(ref vst) = scratch.vst {
            stream.barrier_compute()?;
            self.record_denoise_vst_atrous(
                stream,
                (tw, th),
                rcd_dst,
                &vst.out_buf,
                vst,
                stages.vst_cfg.scale_mode.num_scales(),
            )?;
            &vst.out_buf
        } else {
            rcd_dst
        };
        if let Some((ref deconv_ubo, run_rl, use_dedicated_out)) = scratch.deconv {
            let deconv_dst = if let Some(dst_override) = deconv_out_override {
                dst_override
            } else {
                match (use_dedicated_out, &scratch.pool.deconv_rgba, &scratch.vst) {
                    (true, Some(buf), _) => buf,
                    (false, _, Some(vst)) => &vst.in_buf,
                    _ => {
                        return Err(DeviceError::Backend {
                            message: "Missing deconv destination buffer in SceneLinearTileScratch"
                                .to_owned(),
                        });
                    }
                }
            };
            // Stage-lifetime aliasing: `in_cfa_buf` and `f32_slot1` (`ca_out`) are strictly dead
            // after `demosaic_rcd` + compute barrier, so RL deconvolution aliases them directly as
            // `y_obs` and `mask` with zero extra VRAM allocation (and without touching the other
            // double-buffered CFA input slot being filled concurrently on the CPU).
            let planes = match (run_rl, &scratch.pool.f32_slot1, &scratch.pool.rl_y_pair) {
                (true, Some(mask), Some((y_src, y_dst))) => (in_cfa_buf, mask, y_src, y_dst),
                _ => (
                    &scratch.pool.dummy_f32,
                    &scratch.pool.dummy_f32,
                    &scratch.pool.dummy_f32,
                    &scratch.pool.dummy_f32,
                ),
            };
            stream.barrier_compute()?;
            self.record_capture_deconv_rl_aliased(
                stream,
                (tw, th),
                (post_vst, deconv_dst),
                planes,
                deconv_ubo,
                run_rl,
            )?;
        }
        Ok(())
    }

    fn resolve_pregrade_final_buf<'a>(
        scratch: &'a SceneLinearTileScratch<'_>,
    ) -> Result<&'a TypedBuffer<RgbaPixel>> {
        match (
            &scratch.deconv,
            &scratch.pool.deconv_rgba,
            &scratch.vst,
            &scratch.pool.rcd_rgba,
        ) {
            (Some((_, _, true)), Some(deconv_out), _, _) => Ok(deconv_out),
            (Some((_, _, false)), _, Some(vst), _) => Ok(&vst.in_buf),
            (None, _, Some(vst), _) => Ok(&vst.out_buf),
            (_, _, _, Some(rcd)) => Ok(rcd),
            _ => Err(DeviceError::Backend {
                message: "Missing final buffer in SceneLinearTileScratch".to_owned(),
            }),
        }
    }

    fn run_pregrade_tile_loop(
        &self,
        tiles: &[TileRect],
        spec: &TiledSceneLinearPregradeSpec<'_>,
        stages: &PregradeTileStageConfigs,
        scratch: &SceneLinearTileScratch<'_>,
        in_cfa_alt: Option<&TypedBuffer<f32>>,
        full_plane: &mut [[f32; RGB_CHANNELS]],
    ) -> Result<()> {
        let width = spec.full_dims.0;
        let overlap = in_cfa_alt.is_some();
        let final_buf = Self::resolve_pregrade_final_buf(scratch)?;
        let mut prev_rgba_buf: Vec<RgbaPixel> = Vec::new();
        let mut prev_tile: Option<TileRect> = None;
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;

        if let Some(first_tile) = tiles.first() {
            Self::upload_scene_linear_tile_cfa(
                &scratch.pool.f32_slot0,
                first_tile,
                spec.cfa_f32,
                spec.full_dims,
            )?;
        }
        for (idx, tile) in tiles.iter().enumerate() {
            if idx > 0 {
                crate::workload_priority::yield_to_live_preview_if_active();
                stream.begin()?;
            }
            let active_cfa: &TypedBuffer<f32> = match (overlap, idx % 2, in_cfa_alt) {
                (true, 1, Some(alt)) => alt,
                _ => &scratch.pool.f32_slot0,
            };
            if !overlap && idx > 0 {
                Self::upload_scene_linear_tile_cfa(active_cfa, tile, spec.cfa_f32, spec.full_dims)?;
            }
            self.record_scene_linear_pregrade_tile_stages(
                &mut stream,
                tile,
                spec,
                stages,
                scratch,
                (active_cfa, None),
            )?;
            let tile_pixels = (tile.padded_w as usize).saturating_mul(tile.padded_h as usize);
            if overlap {
                stream.submit_async()?;
                if let Some(done_tile) = prev_tile.take() {
                    copy_tile_interior_rgba_to_rgb_f32(
                        full_plane,
                        width,
                        &prev_rgba_buf,
                        &done_tile,
                    );
                }
                if let Some(next_tile) = tiles.get(idx + 1) {
                    let next_cfa: &TypedBuffer<f32> = match ((idx + 1) % 2, in_cfa_alt) {
                        (1, Some(alt)) => alt,
                        _ => &scratch.pool.f32_slot0,
                    };
                    Self::upload_scene_linear_tile_cfa(
                        next_cfa,
                        next_tile,
                        spec.cfa_f32,
                        spec.full_dims,
                    )?;
                    self.async_tile_overlaps.fetch_add(1, Ordering::Relaxed);
                }
                stream.wait()?;
                prev_rgba_buf.resize(tile_pixels, [0.0; 4]);
                final_buf.with_slice(|rgba| prev_rgba_buf.copy_from_slice(&rgba[..tile_pixels]))?;
                prev_tile = Some(*tile);
            } else {
                self.submit_stream_sync(&mut stream)?;
                final_buf.with_slice(|rgba| {
                    copy_tile_interior_rgba_to_rgb_f32(
                        full_plane,
                        width,
                        &rgba[..tile_pixels],
                        tile,
                    );
                })?;
            }
        }
        if let Some(last_tile) = prev_tile.take() {
            copy_tile_interior_rgba_to_rgb_f32(full_plane, width, &prev_rgba_buf, &last_tile);
        }
        drop(stream);
        Ok(())
    }

    pub(super) fn demosaic_and_deconv_scene_linear_f32_tiled(
        &self,
        spec: &TiledSceneLinearPregradeSpec<'_>,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        let (width, height) = spec.full_dims;
        Self::ensure_positive_dimensions(width, height)?;
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        if spec.cfa_f32.len() < pixel_count {
            return Err(DeviceError::Backend {
                message: format!(
                    "Scene-linear CFA slice too short: {} floats for {width}x{height} (need {pixel_count})",
                    spec.cfa_f32.len()
                ),
            });
        }
        let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
            spec.recipe,
            spec.dng_noise,
            spec.recipe.film_stock,
            capture_wavelet_scale_mode_for_recipe(spec.recipe),
        );
        let deconv_cfg =
            CaptureDeconvConfig::from_recipe_and_noise(spec.recipe, spec.dng_noise, 1.0);
        let halo_px = if vst_cfg.is_active() && vst_cfg.scale_mode == WaveletScaleMode::Full5Scale {
            SCENE_LINEAR_PREGRADE_TILE_HALO_PX
        } else {
            SCENE_LINEAR_PREGRADE_LIGHT_TILE_HALO_PX
        };
        let halo_u32 = u32::try_from(halo_px).unwrap_or(128);
        let tile_budget = spec
            .max_binding_bytes
            .min(MAX_SCENE_LINEAR_PREGRADE_TILE_RGBA_BYTES);
        let plan = plan_tiles_from_binding_limit(width, height, tile_budget, halo_u32);
        let max_tile_pixels = Self::max_tile_pixel_capacity(&plan.tiles);
        let first_dims = plan
            .tiles
            .first()
            .map_or((width, height), |t| (t.padded_w, t.padded_h));
        log_tiled_substage(
            "pregrade-tiled",
            (width, height),
            plan.tiles.len(),
            tile_budget,
            first_dims,
        );
        let stages = PregradeTileStageConfigs {
            rcd_base: DemosaicRcdConfig::from_recipe_and_noise(
                first_dims.0,
                first_dims.1,
                spec.cfa,
                spec.recipe,
                spec.dng_noise,
            ),
            vst_cfg,
            deconv_cfg,
        };
        let mut scratch =
            self.allocate_scene_linear_tile_scratch(max_tile_pixels, first_dims, spec, &stages)?;
        let in_cfa_alt = can_overlap_async_tiles(plan.tiles.len())
            .then(|| self.arena_checkout_f32(max_tile_pixels))
            .transpose()?;
        let mut full_plane = vec![[0.0_f32; RGB_CHANNELS]; pixel_count];

        let run_res = self.run_pregrade_tile_loop(
            &plan.tiles,
            spec,
            &stages,
            &scratch,
            in_cfa_alt.as_deref(),
            &mut full_plane,
        );
        if run_res.is_err() {
            if let Some(alt) = in_cfa_alt {
                alt.discard_on_error();
            }
        } else {
            drop(in_cfa_alt);
        }
        if let Some(vst) = scratch.vst.take() {
            self.return_vst_scratch(vst);
        }
        self.return_pregrade_pool(scratch.pool);
        self.trim_scratch_buffers();
        run_res.map(|()| full_plane)
    }

    fn plan_fused_bayer_tiles(
        &self,
        (width, height): (u32, u32),
        spec: &FusedBayerTiledSpec<'_>,
        stages: &PregradeTileStageConfigs,
    ) -> Vec<TileRect> {
        let has_ca = spec
            .ca_poly
            .is_some_and(|p| p.red_c1_c2 != [0.0, 0.0] || p.blue_c1_c2 != [0.0, 0.0]);
        let pregrade_halo = if stages.vst_cfg.is_active() {
            let vst_halo = if stages.vst_cfg.scale_mode == WaveletScaleMode::Full5Scale {
                SCENE_LINEAR_PREGRADE_TILE_HALO_PX
            } else {
                SCENE_LINEAR_PREGRADE_LIGHT_TILE_HALO_PX
            };
            u32::try_from(vst_halo).unwrap_or(128)
        } else {
            RCD_STANDALONE_TILE_HALO_PX
                .saturating_add(if has_ca { AUTO_CA_TILE_HALO_PX } else { 0 })
                .saturating_add(if stages.deconv_cfg.is_active() {
                    CAPTURE_DECONV_TILE_HALO_PX
                } else {
                    0
                })
        };
        let grade_halo = required_spatial_halo_px(width, height, spec.grade_recipe);
        let raw_halo = pregrade_halo.saturating_add(grade_halo);
        let tile_budget = spec.max_binding_bytes.min(MAX_FUSED_BAYER_TILE_RGBA_BYTES);
        let max_px = (tile_budget / (size_of::<RgbaPixel>() as u64)).max(1);
        let max_side = u32::try_from(max_px.isqrt()).unwrap_or(u32::MAX);
        let effective_halo = if raw_halo
            .saturating_mul(2)
            .saturating_add(FUSED_MIN_INTERIOR_SIDE_PX)
            <= max_side
        {
            raw_halo
        } else {
            raw_halo.min((max_side / FUSED_HALO_MAX_SIDE_DIVISOR).max(FUSED_MIN_HALO_PX))
        };
        let hw_limit = self.device.caps().max_storage_buffer_range;
        let align_limit = tile_budget.min(hw_limit);
        let plan = if let Some(pyr_cap) = pyramid_capped_max_tile_side(
            (width, height),
            align_limit,
            (effective_halo.saturating_add(1)) & !1,
            spec.grade_recipe,
            false,
        ) {
            let capped_side = ((max_side / FUSED_MIN_INTERIOR_SIDE_PX)
                * FUSED_MIN_INTERIOR_SIDE_PX)
                .max(FUSED_MIN_INTERIOR_SIDE_PX)
                .min(pyr_cap);
            let capped_halo = if raw_halo
                .saturating_mul(2)
                .saturating_add(FUSED_MIN_INTERIOR_SIDE_PX)
                <= capped_side
            {
                raw_halo
            } else {
                raw_halo.min((capped_side / FUSED_HALO_MAX_SIDE_DIVISOR).max(FUSED_MIN_HALO_PX))
            };
            let even_halo = (capped_halo.saturating_add(1)) & !1;
            let min_viable = even_halo
                .saturating_mul(2)
                .saturating_add(FUSED_MIN_INTERIOR_SIDE_PX);
            plan_tiles_with_max_side(width, height, capped_side.max(min_viable), even_halo)
        } else {
            plan_tiles_from_binding_limit(width, height, tile_budget, effective_halo)
        };
        if !MultiscalePyramidConfig::has_active_stages(spec.grade_recipe)
            && !spec.grade_recipe.has_active_local_laplacian()
        {
            return plan.tiles;
        }
        plan.tiles
            .into_iter()
            .map(|tile| {
                let base_roi = BackprojectedSourceRoi {
                    src_x: tile.padded_x,
                    src_y: tile.padded_y,
                    src_w: tile.padded_w,
                    src_h: tile.padded_h,
                };
                let aligned = expand_and_align_roi_for_pyramid_bounded(
                    base_roi,
                    (width, height),
                    spec.grade_recipe,
                    false,
                    align_limit,
                );
                let aligned_bytes = u64::from(aligned.src_w)
                    .saturating_mul(u64::from(aligned.src_h))
                    .saturating_mul(size_of::<RgbaPixel>() as u64);
                if aligned_bytes <= hw_limit {
                    TileRect {
                        padded_x: aligned.src_x,
                        padded_y: aligned.src_y,
                        padded_w: aligned.src_w,
                        padded_h: aligned.src_h,
                        ..tile
                    }
                } else {
                    tile
                }
            })
            .collect()
    }

    fn run_fused_bayer_tile_loop(
        &self,
        tiles: &[TileRect],
        spec: &FusedBayerTiledSpec<'_>,
        pregrade_spec: &TiledSceneLinearPregradeSpec<'_>,
        stages: &PregradeTileStageConfigs,
        (pre_scratch, grade_scratch, in_cfa_alt): (
            &SceneLinearTileScratch<'_>,
            &mut super::scratch::CheckedOutRgbScratch<'_>,
            Option<&TypedBuffer<f32>>,
        ),
        (base_u, blur, full_out): (
            crate::gpu_compute_kernels::FilmSimUniforms,
            HalationBlurPass,
            &mut [u8],
        ),
    ) -> Result<()> {
        let (width, height) = (spec.input.width, spec.input.height);
        let overlap = in_cfa_alt.is_some();
        let mut prev_rgb_buf: Vec<u8> = Vec::new();
        let mut prev_tile: Option<TileRect> = None;
        // Declared strictly before `stream` so any `?` unwind after `submit_async()` drops
        // `stream` (`CommandStream` fence wait) BEFORE releasing the checked-out 3D LUT buffer.
        let mut custom_lut: Option<CheckedOutLutRef<'_>> = None;
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let mut timer = PassTimerRecorder::new(self.is_gpu_pass_timings_enabled());

        if let Some(first_tile) = tiles.first() {
            Self::upload_scene_linear_tile_cfa(
                &pre_scratch.pool.f32_slot0,
                first_tile,
                pregrade_spec.cfa_f32,
                pregrade_spec.full_dims,
            )?;
        }
        for (idx, tile) in tiles.iter().enumerate() {
            if idx > 0 {
                crate::workload_priority::yield_to_live_preview_if_active();
                stream.begin()?;
            }
            let (tw, th) = (tile.padded_w, tile.padded_h);
            let active_cfa: &TypedBuffer<f32> = match (overlap, idx % 2, in_cfa_alt) {
                (true, 1, Some(alt)) => alt,
                _ => &pre_scratch.pool.f32_slot0,
            };
            if !overlap && idx > 0 {
                Self::upload_scene_linear_tile_cfa(
                    active_cfa,
                    tile,
                    pregrade_spec.cfa_f32,
                    pregrade_spec.full_dims,
                )?;
            }
            let tile_u = base_u.with_tile_context(tile.padded_x, tile.padded_y, width, height);
            grade_scratch.last_uniforms = tile_u;
            grade_scratch.film_sim_uniforms.write(&[tile_u])?;
            self.prepare_pyramid_scratch_if_needed(grade_scratch, (tw, th), spec.grade_recipe)?;
            let grade_pc = create_push_constants(
                tw,
                th,
                spec.grade_recipe,
                spec.grade_recipe.time,
                spec.lut_floats.is_some(),
            );
            if idx == 0 {
                timer.begin_pass(&mut stream, PASS_NAME_FUSED_BAYER_TILE);
            }
            self.record_scene_linear_pregrade_tile_stages(
                &mut stream,
                tile,
                pregrade_spec,
                stages,
                pre_scratch,
                (active_cfa, Some(&grade_scratch.intermediate_buf)),
            )?;
            stream.barrier_compute()?;
            custom_lut = Some(self.record_blur_and_grade_from_scratch(
                &mut stream,
                &ScratchGradeDispatch {
                    width: tw,
                    height: th,
                    src_dims: (tw, th),
                    recipe: spec.grade_recipe,
                    lut_floats: spec.lut_floats,
                    pc: &grade_pc,
                    blur,
                    scratch: grade_scratch,
                    kernel_mode: GradeKernelMode::CaptureSpecialized,
                },
            )?);
            if idx == 0 {
                timer.end_pass(&mut stream, PASS_NAME_FUSED_BAYER_TILE);
            }
            self.finish_fused_bayer_tile_submit(
                &mut stream,
                (idx, tiles, tile, width),
                pregrade_spec,
                (&pre_scratch.pool.f32_slot0, in_cfa_alt),
                (&grade_scratch.packed_rgb8_buf, &mut timer),
                (&mut prev_tile, &mut prev_rgb_buf, full_out),
            )?;
            drop(custom_lut.take());
        }
        if let Some(last_tile) = prev_tile.take() {
            copy_tile_interior_rgb(full_out, width, &prev_rgb_buf, &last_tile);
        }
        drop(stream);
        drop(custom_lut);
        Ok(())
    }

    fn finish_fused_bayer_tile_submit(
        &self,
        stream: &mut CommandStream,
        (idx, tiles, tile, width): (usize, &[TileRect], &TileRect, u32),
        pregrade_spec: &TiledSceneLinearPregradeSpec<'_>,
        (slot0, in_cfa_alt): (&TypedBuffer<f32>, Option<&TypedBuffer<f32>>),
        (packed_rgb8_buf, timer): (&TypedBuffer<u32>, &mut PassTimerRecorder),
        (prev_tile, prev_rgb_buf, full_out): (&mut Option<TileRect>, &mut Vec<u8>, &mut [u8]),
    ) -> Result<()> {
        let overlap = in_cfa_alt.is_some();
        let tile_pixels = (tile.padded_w as usize).saturating_mul(tile.padded_h as usize);
        let tile_rgb_len = tile_pixels.saturating_mul(RGB_CHANNELS);
        if overlap {
            stream.submit_async()?;
            if let Some(done_tile) = prev_tile.take() {
                copy_tile_interior_rgb(full_out, width, prev_rgb_buf, &done_tile);
            }
            if let Some(next_tile) = tiles.get(idx + 1) {
                let next_cfa = match ((idx + 1) % 2, in_cfa_alt) {
                    (1, Some(alt)) => alt,
                    _ => slot0,
                };
                Self::upload_scene_linear_tile_cfa(
                    next_cfa,
                    next_tile,
                    pregrade_spec.cfa_f32,
                    pregrade_spec.full_dims,
                )?;
                self.async_tile_overlaps.fetch_add(1, Ordering::Relaxed);
            }
            stream.wait()?;
        } else {
            self.submit_stream_sync(stream)?;
        }
        if idx == 0 {
            std::mem::replace(timer, PassTimerRecorder::new(false)).finish_into(self, stream);
        }
        prev_rgb_buf.resize(tile_rgb_len, 0);
        Self::read_packed_rgb8_into(packed_rgb8_buf, tile_pixels, prev_rgb_buf)?;
        if overlap {
            *prev_tile = Some(*tile);
        } else {
            copy_tile_interior_rgb(full_out, width, prev_rgb_buf, tile);
        }
        Ok(())
    }

    fn build_fused_bayer_stage_configs(
        (width, height): (u32, u32),
        spec: &FusedBayerTiledSpec<'_>,
    ) -> PregradeTileStageConfigs {
        PregradeTileStageConfigs {
            rcd_base: DemosaicRcdConfig::from_recipe_and_noise(
                width,
                height,
                spec.input.cfa,
                spec.raw_recipe,
                spec.dng_noise,
            ),
            vst_cfg: WaveletDenoiseConfig::from_recipe_and_noise(
                spec.raw_recipe,
                spec.dng_noise,
                spec.raw_recipe.film_stock,
                capture_wavelet_scale_mode_for_recipe(spec.raw_recipe),
            ),
            deconv_cfg: CaptureDeconvConfig::from_recipe_and_noise(
                spec.raw_recipe,
                spec.dng_noise,
                1.0,
            ),
        }
    }

    /// Single-pass fused tiled GPU Bayer development (`auto_ca` -> `demosaic_rcd` ->
    /// `denoise_vst_atrous` -> `capture_deconv_rl` + `cam_to_rec2020 * ev_gain` ->
    /// `multiscale_pyramid` -> `blur_buffer` (`PackedHalfRgba`) -> `film_grade_image` ->
    /// `rgb8_codec`) executing completely per tile on GPU with zero intermediate full-frame
    /// `rec2020_plane` host allocation and double-buffered async tile overlap.
    pub(super) fn process_scene_linear_bayer_fused_tiled(
        &self,
        spec: &FusedBayerTiledSpec<'_>,
    ) -> Result<Vec<u8>> {
        let (width, height) = (spec.input.width, spec.input.height);
        Self::ensure_positive_dimensions(width, height)?;
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let total_rgb_bytes =
            pixel_count
                .checked_mul(RGB_CHANNELS)
                .ok_or_else(|| DeviceError::Backend {
                    message: format!("RGB output byte overflow for {width}x{height}"),
                })?;
        let stages = Self::build_fused_bayer_stage_configs((width, height), spec);
        let tiles = self.plan_fused_bayer_tiles((width, height), spec, &stages);
        let max_tile_pixels = Self::max_tile_pixel_capacity(&tiles);
        let max_tile_w = tiles
            .iter()
            .map(|t| t.padded_w)
            .max()
            .unwrap_or(width)
            .max(1);
        let max_tile_h = tiles
            .iter()
            .map(|t| t.padded_h)
            .max()
            .unwrap_or(height)
            .max(1);
        let first_dims = tiles
            .first()
            .map_or((width, height), |t| (t.padded_w, t.padded_h));
        log_tiled_substage(
            "mosaic-fused-tiled",
            (width, height),
            tiles.len(),
            spec.max_binding_bytes.min(MAX_FUSED_BAYER_TILE_RGBA_BYTES),
            (max_tile_w, max_tile_h),
        );

        let pregrade_spec = TiledSceneLinearPregradeSpec {
            cfa_f32: &spec.input.cfa_f32[..pixel_count],
            full_dims: (width, height),
            cfa: spec.input.cfa,
            recipe: spec.raw_recipe,
            dng_noise: spec.dng_noise,
            ca_poly: spec.ca_poly,
            rec2020_transform: Some((spec.input.cam_to_rec2020, spec.input.baseline_exposure_gain)),
            max_binding_bytes: spec.max_binding_bytes,
        };
        let mut pre_scratch = self.allocate_scene_linear_tile_scratch(
            max_tile_pixels,
            first_dims,
            &pregrade_spec,
            &stages,
        )?;
        let gained_noise = spec
            .dng_noise
            .map(|nm| nm.with_linear_gain(spec.input.baseline_exposure_gain));
        let base_u = Self::build_uniforms_for_frame_with_noise(
            spec.grade_recipe,
            (width, height),
            gained_noise,
        )
        .with_scene_linear_rec2020(
            spec.grade_recipe.effective_temperature_k(),
            spec.grade_recipe.effective_tint(),
        );
        let base_u = spec
            .lut_floats
            .map_or(base_u, |l| base_u.with_inferred_lut_dim(l));
        let blur = HalationBlurPass::from_recipe(spec.grade_recipe);
        let mut grade_scratch = self.acquire_or_grow_scratch(max_tile_pixels, blur, base_u)?;
        self.prepare_pyramid_scratch_if_needed(
            &mut grade_scratch,
            (max_tile_w, max_tile_h),
            spec.grade_recipe,
        )?;

        let in_cfa_alt = can_overlap_async_tiles(tiles.len())
            .then(|| self.arena_checkout_f32(max_tile_pixels))
            .transpose()?;
        let mut full_out = vec![0_u8; total_rgb_bytes];
        let run_res = self.run_fused_bayer_tile_loop(
            &tiles,
            spec,
            &pregrade_spec,
            &stages,
            (&pre_scratch, &mut grade_scratch, in_cfa_alt.as_deref()),
            (base_u, blur, &mut full_out),
        );
        if run_res.is_err() {
            if let Some(alt) = in_cfa_alt {
                alt.discard_on_error();
            }
        } else {
            drop(in_cfa_alt);
            self.fused_bayer_tiled_dispatches
                .fetch_add(1, Ordering::Relaxed);
        }
        if let Some(vst) = pre_scratch.vst.take() {
            self.return_vst_scratch(vst);
        }
        self.return_pregrade_pool(pre_scratch.pool);
        self.return_scratch_buffers(grade_scratch);
        self.trim_scratch_buffers();
        run_res.map(|()| full_out)
    }
}
