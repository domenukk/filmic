//! Standalone halo-padded tiled GPU dispatchers for individual scene-linear stages
//! (`auto_ca_cfa_f32_tiled`, `demosaic_rcd_f32_tiled`, `denoise_vst_atrous_f32_tiled`, and
//! `capture_deconv_rl_f32_tiled`) when invoked on frames exceeding `max_storage_buffer_binding_size`
//! (such as `grade_scene_rec2020_plane_tiled_with_noise` on `LinearRaw` / `Rec.2020` planes or
//! `50 MP` standalone stage calls).

use std::sync::{Arc, atomic::Ordering};

use gpu_compute::{CommandStream, DeviceError, Result, TypedBuffer};

use super::{
    FilmicComputePipeline,
    arena::{CheckedOutArenaSlot, PassTimerRecorder},
    scene_linear::{
        UntiledPregradeArena, get_or_compile_xtrans_kernel, resolve_recipe_stock_id,
        rgba_f32_to_rgb_f32_unbounded,
    },
    scene_linear_tiled::{
        can_overlap_async_tiles, copy_tile_interior_rgba_to_rgb_f32, fill_padded_cfa_tile_slice,
    },
    vst_wavelet::CheckedOutVstScratch,
};
use crate::{
    constants::{
        AUTO_CA_TILE_HALO_PX, CAPTURE_DECONV_TILE_HALO_PX, RCD_STANDALONE_TILE_HALO_PX,
        RGB_CHANNELS, VST_STANDALONE_TILE_HALO_PX,
    },
    cpu_reference::wavelet_denoise::{WaveletDenoiseConfig, WaveletDenoiseRecipeExt},
    gpu_compute_kernels::{OPAQUE_ALPHA, RgbaPixel},
    pipeline::{
        cfa::{BayerCfa, XTRANS_CFA_DIM},
        dng_opcode::DngNoiseModel,
        raw::{
            AutoCaUniforms, CaptureDeconvConfig, CaptureDeconvRecipeExt, CaptureDeconvUniforms,
            DemosaicRcdConfig, DemosaicRcdUniforms, DemosaicXTransConfig, DemosaicXTransRecipeExt,
            DemosaicXTransUniforms, LateralCaPolynomial, XTransCfaPattern,
            estimate_scaled_xtrans_auto_ca_polynomial,
        },
    },
    recipe::FilmRecipe,
    tiling::{TileRect, clamp_rgb_coord, plan_tiles_from_binding_limit, requires_tiling},
};

const F32_TO_RGBA_BINDING_SCALE: u64 = 4;
const RGBA_PIXEL_BYTES: u64 = size_of::<RgbaPixel>() as u64;
/// Exact `lcm(6, 8) = 24`-row interior strip alignment matching both the `6×6` X-Trans CFA period
/// and the `16×8` `demosaic_xtrans.tmpl.wgsl` workgroup height.
pub const XTRANS_STRIP_ROW_ALIGN_PX: u32 = 24;
/// `6×6`-phase-preserving overlap apron (`18 = 3 × 6 px > HALO_RAW(10)`) guaranteeing seamless
/// strip-tiled and 2D-tiled GPU X-Trans demosaicing (including Pass-0 48-tap hot-pixel filtering).
pub const XTRANS_TILE_HALO_PX: u32 = 18;
const XTRANS_CFA_PERIOD_U32: u32 = 6;
const _: () = assert!(XTRANS_CFA_PERIOD_U32 as usize == XTRANS_CFA_DIM);

fn align_xtrans_core_extent(raw_core: u32, prefer_row_lcm: bool) -> u32 {
    if prefer_row_lcm && raw_core >= XTRANS_STRIP_ROW_ALIGN_PX {
        (raw_core / XTRANS_STRIP_ROW_ALIGN_PX) * XTRANS_STRIP_ROW_ALIGN_PX
    } else if raw_core >= XTRANS_CFA_PERIOD_U32 {
        (raw_core / XTRANS_CFA_PERIOD_U32) * XTRANS_CFA_PERIOD_U32
    } else {
        raw_core.max(1)
    }
}

#[derive(Debug, Clone, Copy)]
struct XTransTileWindow {
    x0: u32,
    y0: u32,
    w: u32,
    h: u32,
    px0: u32,
    py0: u32,
    tw: u32,
    th: u32,
}

fn plan_xtrans_core_for_halo(
    (width, height): (u32, u32),
    max_binding_bytes: u64,
    halo: u32,
) -> Result<(u32, u32, usize)> {
    let max_px_u64 = max_binding_bytes / RGBA_PIXEL_BYTES;
    let two_halo = halo.saturating_mul(2);
    let min_strip_h = u64::from(two_halo.saturating_add(1).min(height));
    if u64::from(width).saturating_mul(min_strip_h) <= max_px_u64 {
        let max_ph = u32::try_from(max_px_u64 / u64::from(width)).unwrap_or(u32::MAX);
        let core_h = align_xtrans_core_extent(max_ph.saturating_sub(two_halo), true).min(height);
        let cap_h = core_h.saturating_add(two_halo).min(height);
        let cap_px = (width as usize).saturating_mul(cap_h as usize);
        return Ok((width, core_h, cap_px));
    }
    let side = u32::try_from(max_px_u64.isqrt()).unwrap_or(u32::MAX);
    let min_tile_width = two_halo.saturating_add(1).min(width);
    let min_tile_height = two_halo.saturating_add(1).min(height);
    if u64::from(min_tile_width).saturating_mul(u64::from(min_tile_height)) > max_px_u64 {
        return Err(DeviceError::Unsupported(format!(
            "max_binding_bytes ({max_binding_bytes}) is smaller than minimum padded X-Trans tile ({min_tile_width}x{min_tile_height})"
        )));
    }
    let core_h = align_xtrans_core_extent(side.saturating_sub(two_halo), true).min(height);
    let cap_h = core_h.saturating_add(two_halo).min(height);
    let max_pw = u32::try_from(max_px_u64 / u64::from(cap_h.max(1))).unwrap_or(u32::MAX);
    let core_w = align_xtrans_core_extent(max_pw.saturating_sub(two_halo), false).min(width);
    let cap_w = core_w.saturating_add(two_halo).min(width);
    let cap_px = (cap_w as usize).saturating_mul(cap_h as usize);
    Ok((core_w, core_h, cap_px))
}

fn plan_xtrans_fused_tiles(
    (width, height): (u32, u32),
    max_binding_bytes: u64,
    desired_halo: u32,
) -> Result<(Vec<XTransTileWindow>, usize)> {
    let mut halo = desired_halo.max(XTRANS_TILE_HALO_PX);
    let (core_w, core_h, cap_px) = loop {
        match plan_xtrans_core_for_halo((width, height), max_binding_bytes, halo) {
            Ok(plan) => break plan,
            Err(err) => {
                if halo <= XTRANS_TILE_HALO_PX {
                    return Err(err);
                }
                halo = halo
                    .saturating_sub(XTRANS_CFA_PERIOD_U32)
                    .max(XTRANS_TILE_HALO_PX);
            }
        }
    };
    let mut tiles = Vec::new();
    let mut y0 = 0_u32;
    while y0 < height {
        let h = (height - y0).min(core_h);
        let py0 = y0.saturating_sub(halo);
        let py1 = (y0 + h).saturating_add(halo).min(height);
        let th = py1 - py0;
        let mut x0 = 0_u32;
        while x0 < width {
            let w = (width - x0).min(core_w);
            let px0 = x0.saturating_sub(halo);
            let px1 = (x0 + w).saturating_add(halo).min(width);
            let tw = px1 - px0;
            tiles.push(XTransTileWindow {
                x0,
                y0,
                w,
                h,
                px0,
                py0,
                tw,
                th,
            });
            x0 += w;
        }
        y0 += h;
    }
    Ok((tiles, cap_px.max(1)))
}

fn upload_xtrans_tile_cfa(
    buf: &TypedBuffer<f32>,
    cfa_f32: &[f32],
    frame_w: usize,
    tile: XTransTileWindow,
) -> Result<()> {
    let (tile_cols, tile_rows) = (tile.tw as usize, tile.th as usize);
    buf.with_mut_slice(|dst| {
        for ty in 0..tile_rows {
            let src_off = (tile.py0 as usize + ty) * frame_w + tile.px0 as usize;
            dst[ty * tile_cols..(ty + 1) * tile_cols]
                .copy_from_slice(&cfa_f32[src_off..src_off + tile_cols]);
        }
    })
}

fn copy_xtrans_tile_interior(
    full_plane: &mut [[f32; RGB_CHANNELS]],
    frame_w: usize,
    tile_rgba: &[RgbaPixel],
    tile: XTransTileWindow,
) {
    let tile_cols = tile.tw as usize;
    let (ix0, iy0) = ((tile.x0 - tile.px0) as usize, (tile.y0 - tile.py0) as usize);
    let (core_cols, core_rows) = (tile.w as usize, tile.h as usize);
    for row in 0..core_rows {
        let src_start = (iy0 + row) * tile_cols + ix0;
        let dst_off = (tile.y0 as usize + row) * frame_w + tile.x0 as usize;
        if let (Some(src_row), Some(dst_row)) = (
            tile_rgba.get(src_start..src_start + core_cols),
            full_plane.get_mut(dst_off..dst_off + core_cols),
        ) {
            for (dst_px, src_px) in dst_row.iter_mut().zip(src_row.iter()) {
                *dst_px = [src_px[0], src_px[1], src_px[2]];
            }
        }
    }
}

struct FusedXTransTileArena<'a> {
    in_cfa_a: CheckedOutArenaSlot<'a, f32>,
    in_cfa_b: Option<CheckedOutArenaSlot<'a, f32>>,
    f32_slot1: Option<CheckedOutArenaSlot<'a, f32>>,
    rl_y_slots: Option<(CheckedOutArenaSlot<'a, f32>, CheckedOutArenaSlot<'a, f32>)>,
    xtrans_rgba: Option<CheckedOutArenaSlot<'a, RgbaPixel>>,
    deconv_rgba: Option<CheckedOutArenaSlot<'a, RgbaPixel>>,
    vst: Option<CheckedOutVstScratch<'a>>,
    ca_ubo: Option<(TypedBuffer<AutoCaUniforms>, LateralCaPolynomial)>,
    xtrans_ubo: TypedBuffer<DemosaicXTransUniforms>,
    deconv_ubo: Option<TypedBuffer<CaptureDeconvUniforms>>,
}

impl<'a> FusedXTransTileArena<'a> {
    fn acquire(
        pipe: &'a FilmicComputePipeline,
        max_tile_pixels: usize,
        overlap: bool,
        (xtrans_cfg, ca_poly): (&DemosaicXTransConfig, Option<LateralCaPolynomial>),
        (vst_cfg, deconv_cfg): (&WaveletDenoiseConfig, &CaptureDeconvConfig),
    ) -> Result<Self> {
        let dims = (xtrans_cfg.width, xtrans_cfg.height);
        let active_ca = ca_poly.filter(|p| p.red_c1_c2 != [0.0, 0.0] || p.blue_c1_c2 != [0.0, 0.0]);
        let run_rl = deconv_cfg.is_active();
        let in_cfa_a = pipe.arena_checkout_f32(max_tile_pixels)?;
        let in_cfa_b = overlap
            .then(|| pipe.arena_checkout_f32(max_tile_pixels))
            .transpose()?;
        let f32_slot1 = (active_ca.is_some() || run_rl)
            .then(|| pipe.arena_checkout_f32(max_tile_pixels))
            .transpose()?;
        let rl_y_slots = run_rl
            .then(|| -> Result<_> {
                Ok((
                    pipe.arena_checkout_f32(max_tile_pixels)?,
                    pipe.arena_checkout_f32(max_tile_pixels)?,
                ))
            })
            .transpose()?;
        let vst = vst_cfg
            .is_active()
            .then(|| pipe.acquire_or_grow_vst_scratch(max_tile_pixels, vst_cfg, dims, None))
            .transpose()?;
        let xtrans_rgba = vst
            .is_none()
            .then(|| pipe.arena_checkout_rgba(max_tile_pixels))
            .transpose()?;
        let deconv_rgba = (run_rl && vst.is_none())
            .then(|| pipe.arena_checkout_rgba(max_tile_pixels))
            .transpose()?;
        let ca_ubo = active_ca
            .map(|poly| -> Result<_> {
                let u = poly.to_xtrans_gpu_uniforms(dims.0, dims.1, xtrans_cfg.cfa);
                Ok((
                    TypedBuffer::<AutoCaUniforms>::uniform_from(&pipe.device, &[u])?,
                    poly,
                ))
            })
            .transpose()?;
        let xtrans_ubo = TypedBuffer::<DemosaicXTransUniforms>::uniform_from(
            &pipe.device,
            &[xtrans_cfg.to_gpu_uniforms()],
        )?;
        let deconv_ubo = run_rl
            .then(|| {
                TypedBuffer::<CaptureDeconvUniforms>::uniform_from(
                    &pipe.device,
                    &[deconv_cfg.to_gpu_uniforms(dims.0, dims.1, None)],
                )
            })
            .transpose()?;
        Ok(Self {
            in_cfa_a,
            in_cfa_b,
            f32_slot1,
            rl_y_slots,
            xtrans_rgba,
            deconv_rgba,
            vst,
            ca_ubo,
            xtrans_ubo,
            deconv_ubo,
        })
    }

    fn final_buf(&self) -> Result<&TypedBuffer<RgbaPixel>> {
        if self.deconv_ubo.is_some() {
            if let Some(ref buf) = self.deconv_rgba {
                return Ok(buf);
            }
            if let Some(ref vst) = self.vst {
                return Ok(&vst.in_buf);
            }
        }
        if let Some(ref vst) = self.vst {
            return Ok(&vst.out_buf);
        }
        self.xtrans_rgba
            .as_deref()
            .ok_or_else(|| DeviceError::Backend {
                message: "Missing output RGBA buffer in FusedXTransTileArena".to_owned(),
            })
    }

    fn release(self, pipe: &FilmicComputePipeline, on_error: bool) {
        let Self {
            in_cfa_a,
            in_cfa_b,
            f32_slot1,
            rl_y_slots,
            xtrans_rgba,
            deconv_rgba,
            vst,
            ca_ubo,
            xtrans_ubo,
            deconv_ubo,
        } = self;
        drop((ca_ubo, xtrans_ubo, deconv_ubo));
        if on_error {
            if let Some(s) = deconv_rgba {
                s.discard_on_error();
            }
            if let Some(s) = xtrans_rgba {
                s.discard_on_error();
            }
            if let Some((a, b)) = rl_y_slots {
                a.discard_on_error();
                b.discard_on_error();
            }
            if let Some(s) = f32_slot1 {
                s.discard_on_error();
            }
            if let Some(s) = in_cfa_b {
                s.discard_on_error();
            }
            in_cfa_a.discard_on_error();
        } else {
            drop((
                deconv_rgba,
                xtrans_rgba,
                rl_y_slots,
                f32_slot1,
                in_cfa_b,
                in_cfa_a,
            ));
        }
        if let Some(v) = vst {
            pipe.return_vst_scratch(v);
        }
    }
}

fn fill_padded_rgb_to_rgba_tile_slice(
    dst: &mut [RgbaPixel],
    src_plane: &[[f32; RGB_CHANNELS]],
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
        let src_y = clamp_rgb_coord(tile.padded_y.saturating_add(toy), frame_height) as usize;
        let src_row_start = src_y.saturating_mul(frame_cols);
        let dst_row = &mut dst[ty * tile_cols..(ty + 1) * tile_cols];
        if row_in_bounds
            && let Some(src_slice) =
                src_plane.get(src_row_start + first_col..src_row_start + first_col + tile_cols)
        {
            for (d, &[r, g, b]) in dst_row.iter_mut().zip(src_slice.iter()) {
                *d = [r, g, b, OPAQUE_ALPHA];
            }
            continue;
        }
        for (tx, d) in dst_row.iter_mut().enumerate() {
            let tox = u32::try_from(tx).unwrap_or(u32::MAX);
            let src_x = clamp_rgb_coord(tile.padded_x.saturating_add(tox), frame_width) as usize;
            let [r, g, b] = src_plane
                .get(src_row_start + src_x)
                .copied()
                .unwrap_or([0.0; RGB_CHANNELS]);
            *d = [r, g, b, OPAQUE_ALPHA];
        }
    }
}

fn copy_tile_interior_f32(
    dst_cfa: &mut [f32],
    frame_width: u32,
    tile_cfa: &[f32],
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
            tile_cfa.get(src_start..src_start + copy_cols),
            dst_cfa.get_mut(dst_start..dst_start + copy_cols),
        ) {
            dst_row.copy_from_slice(src_row);
        }
    }
}

impl FilmicComputePipeline {
    pub(super) fn auto_ca_cfa_f32_tiled(
        &self,
        cfa_f32: &[f32],
        (width, height): (u32, u32),
        cfa: BayerCfa,
        poly: LateralCaPolynomial,
        max_binding_bytes: u64,
    ) -> Result<Vec<f32>> {
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let rgba_equiv_limit = max_binding_bytes.saturating_mul(F32_TO_RGBA_BINDING_SCALE);
        let plan =
            plan_tiles_from_binding_limit(width, height, rgba_equiv_limit, AUTO_CA_TILE_HALO_PX);
        let max_tile_pixels = Self::max_tile_pixel_capacity(&plan.tiles);
        let in_buf = self.arena_checkout_f32(max_tile_pixels)?;
        let out_buf = self.arena_checkout_f32(max_tile_pixels)?;
        let u0 = poly.to_gpu_uniforms(width, height, cfa);
        let uniform_buf = TypedBuffer::<AutoCaUniforms>::uniform_from(&self.device, &[u0])?;
        let kernel = self.kernels.auto_ca.kernel()?;
        let mut full_out = vec![0.0_f32; pixel_count];
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let res = plan.tiles.iter().enumerate().try_for_each(|(idx, tile)| {
            if idx > 0 {
                stream.begin()?;
            }
            let (tw, th) = (tile.padded_w, tile.padded_h);
            let tile_pixels = (tw as usize).saturating_mul(th as usize);
            in_buf.with_mut_slice(|dst| {
                fill_padded_cfa_tile_slice(&mut dst[..tile_pixels], cfa_f32, (width, height), tile);
            })?;
            uniform_buf.write(&[poly.to_tiled_gpu_uniforms(
                (tw, th),
                (tile.padded_x, tile.padded_y),
                (width, height),
                cfa,
            )])?;
            stream.dispatch(
                kernel.as_ref(),
                kernel.grid(tw, th),
                &[&*in_buf, &*out_buf, &uniform_buf],
            )?;
            self.submit_stream_sync(&mut stream)?;
            out_buf.with_slice(|src| {
                copy_tile_interior_f32(&mut full_out, width, &src[..tile_pixels], tile);
            })
        });
        drop((stream, uniform_buf));
        if res.is_err() {
            in_buf.discard_on_error();
            out_buf.discard_on_error();
        } else {
            drop((in_buf, out_buf));
        }
        self.trim_scratch_buffers();
        res.map(|()| full_out)
    }

    pub(super) fn demosaic_rcd_f32_tiled(
        &self,
        cfa_f32: &[f32],
        cfg: &DemosaicRcdConfig,
        max_binding_bytes: u64,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        let (width, height) = (cfg.width, cfg.height);
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let plan = plan_tiles_from_binding_limit(
            width,
            height,
            max_binding_bytes,
            RCD_STANDALONE_TILE_HALO_PX,
        );
        let max_tile_pixels = Self::max_tile_pixel_capacity(&plan.tiles);
        let in_buf = self.arena_checkout_f32(max_tile_pixels)?;
        let out_rgba = self.arena_checkout_rgba(max_tile_pixels)?;
        let uniform_buf = TypedBuffer::<DemosaicRcdUniforms>::uniform_from(
            &self.device,
            &[cfg.to_gpu_uniforms()],
        )?;
        let kernel = if cfg.dual_lmmse {
            self.kernels.demosaic_rcd_dual.kernel()?
        } else {
            self.kernels.demosaic_rcd.kernel()?
        };
        let mut full_plane = vec![[0.0_f32; RGB_CHANNELS]; pixel_count];
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let res = plan.tiles.iter().enumerate().try_for_each(|(idx, tile)| {
            if idx > 0 {
                stream.begin()?;
            }
            let (tw, th) = (tile.padded_w, tile.padded_h);
            let tile_pixels = (tw as usize).saturating_mul(th as usize);
            in_buf.with_mut_slice(|dst| {
                fill_padded_cfa_tile_slice(&mut dst[..tile_pixels], cfa_f32, (width, height), tile);
            })?;
            let tile_cfg = DemosaicRcdConfig {
                width: tw,
                height: th,
                ..*cfg
            };
            uniform_buf.write(&[tile_cfg.to_gpu_uniforms()])?;
            stream.dispatch(
                kernel.as_ref(),
                kernel.grid(tw, th),
                &[&*in_buf, &*out_rgba, &uniform_buf],
            )?;
            self.submit_stream_sync(&mut stream)?;
            out_rgba.with_slice(|rgba| {
                copy_tile_interior_rgba_to_rgb_f32(
                    &mut full_plane,
                    width,
                    &rgba[..tile_pixels],
                    tile,
                );
            })
        });
        drop((stream, uniform_buf));
        if res.is_err() {
            in_buf.discard_on_error();
            out_rgba.discard_on_error();
        } else {
            drop((in_buf, out_rgba));
        }
        self.trim_scratch_buffers();
        res.map(|()| full_plane)
    }

    pub(super) fn denoise_vst_atrous_f32_tiled(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        (width, height): (u32, u32),
        cfg: &WaveletDenoiseConfig,
        max_binding_bytes: u64,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let plan = plan_tiles_from_binding_limit(
            width,
            height,
            max_binding_bytes,
            VST_STANDALONE_TILE_HALO_PX,
        );
        let max_tile_pixels = Self::max_tile_pixel_capacity(&plan.tiles);
        let vst = self.acquire_or_grow_vst_scratch(max_tile_pixels, cfg, (width, height), None)?;
        let num_scales = cfg.scale_mode.num_scales();
        let mut full_plane = vec![[0.0_f32; RGB_CHANNELS]; pixel_count];
        let mut stream = self.acquire_recording_stream()?;
        let res = plan.tiles.iter().enumerate().try_for_each(|(idx, tile)| {
            if idx > 0 {
                stream.begin()?;
            }
            let (tw, th) = (tile.padded_w, tile.padded_h);
            let tile_pixels = (tw as usize).saturating_mul(th as usize);
            vst.in_buf.with_mut_slice(|dst| {
                fill_padded_rgb_to_rgba_tile_slice(
                    &mut dst[..tile_pixels],
                    rgb_plane,
                    (width, height),
                    tile,
                );
            })?;
            for (s, ubo) in vst.scale_uniforms.iter().enumerate().take(num_scales) {
                ubo.write(&[cfg.to_gpu_uniforms(tw, th, s, None)])?;
            }
            self.record_denoise_vst_atrous(
                &mut stream,
                (tw, th),
                &vst.in_buf,
                &vst.out_buf,
                &vst,
                num_scales,
            )?;
            self.submit_stream_sync(&mut stream)?;
            vst.out_buf.with_slice(|rgba| {
                copy_tile_interior_rgba_to_rgb_f32(
                    &mut full_plane,
                    width,
                    &rgba[..tile_pixels],
                    tile,
                );
            })
        });
        if res.is_ok() {
            self.return_stream_to_pool(stream);
        } else {
            drop(stream);
        }
        self.return_vst_scratch(vst);
        self.trim_scratch_buffers();
        res.map(|()| full_plane)
    }

    pub(super) fn capture_deconv_rl_f32_tiled(
        &self,
        cam_rgb: &[[f32; RGB_CHANNELS]],
        (width, height): (u32, u32),
        cfg: &CaptureDeconvConfig,
        max_binding_bytes: u64,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let plan = plan_tiles_from_binding_limit(
            width,
            height,
            max_binding_bytes,
            CAPTURE_DECONV_TILE_HALO_PX,
        );
        let max_tile_pixels = Self::max_tile_pixel_capacity(&plan.tiles);
        let run_rl = cfg.is_active();
        let rl_len = if run_rl { max_tile_pixels } else { 1 };
        let in_rgba = self.arena_checkout_rgba(max_tile_pixels)?;
        let out_rgba = self.arena_checkout_rgba(max_tile_pixels)?;
        let y_obs = self.arena_checkout_f32(rl_len)?;
        let mask = self.arena_checkout_f32(rl_len)?;
        let y_src = self.arena_checkout_f32(rl_len)?;
        let y_dst = self.arena_checkout_f32(rl_len)?;
        let uniform_buf = TypedBuffer::<CaptureDeconvUniforms>::uniform_from(
            &self.device,
            &[cfg.to_gpu_uniforms(width, height, None)],
        )?;
        let mut full_plane = vec![[0.0_f32; RGB_CHANNELS]; pixel_count];
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let res = plan.tiles.iter().enumerate().try_for_each(|(idx, tile)| {
            if idx > 0 {
                stream.begin()?;
            }
            let (tw, th) = (tile.padded_w, tile.padded_h);
            let tile_pixels = (tw as usize).saturating_mul(th as usize);
            in_rgba.with_mut_slice(|dst| {
                fill_padded_rgb_to_rgba_tile_slice(
                    &mut dst[..tile_pixels],
                    cam_rgb,
                    (width, height),
                    tile,
                );
            })?;
            uniform_buf.write(&[cfg.to_gpu_uniforms(tw, th, None)])?;
            self.record_capture_deconv_rl_aliased(
                &mut stream,
                (tw, th),
                (&in_rgba, &out_rgba),
                (&y_obs, &mask, &y_src, &y_dst),
                &uniform_buf,
                run_rl,
            )?;
            self.submit_stream_sync(&mut stream)?;
            out_rgba.with_slice(|rgba| {
                copy_tile_interior_rgba_to_rgb_f32(
                    &mut full_plane,
                    width,
                    &rgba[..tile_pixels],
                    tile,
                );
            })
        });
        drop((stream, uniform_buf));
        if res.is_err() {
            in_rgba.discard_on_error();
            out_rgba.discard_on_error();
            y_obs.discard_on_error();
            mask.discard_on_error();
            y_src.discard_on_error();
            y_dst.discard_on_error();
        } else {
            drop((in_rgba, out_rgba, y_obs, mask, y_src, y_dst));
        }
        self.trim_scratch_buffers();
        res.map(|()| full_plane)
    }

    fn record_fused_xtrans_tile(
        &self,
        stream: &mut CommandStream,
        tile: XTransTileWindow,
        (xtrans_cfg, vst_cfg, deconv_cfg): (
            &DemosaicXTransConfig,
            &WaveletDenoiseConfig,
            &CaptureDeconvConfig,
        ),
        (kernel, arena, active_cfa): (
            &dyn gpu_compute::ComputeKernel,
            &FusedXTransTileArena<'_>,
            &TypedBuffer<f32>,
        ),
    ) -> Result<()> {
        let (tw, th) = (tile.tw, tile.th);
        let shifted_cfa = xtrans_cfg.cfa.shifted(tile.px0 as usize, tile.py0 as usize);
        let cfa_after_ca: &TypedBuffer<f32> =
            if let (Some((ca_ubo, poly)), Some(ca_out)) = (&arena.ca_ubo, &arena.f32_slot1) {
                ca_ubo.write(&[poly.to_xtrans_tiled_gpu_uniforms(
                    (tw, th),
                    (tile.px0, tile.py0),
                    (xtrans_cfg.width, xtrans_cfg.height),
                    shifted_cfa,
                )])?;
                let ca_k = self.kernels.auto_ca.kernel()?;
                stream.dispatch(
                    ca_k.as_ref(),
                    ca_k.grid(tw, th),
                    &[active_cfa, &**ca_out, ca_ubo],
                )?;
                stream.barrier_compute()?;
                ca_out
            } else {
                active_cfa
            };
        let tile_xt = DemosaicXTransConfig {
            width: tw,
            height: th,
            cfa: shifted_cfa,
            ..*xtrans_cfg
        };
        arena.xtrans_ubo.write(&[tile_xt.to_gpu_uniforms()])?;
        let xt_dst: &TypedBuffer<RgbaPixel> = match (&arena.vst, &arena.xtrans_rgba) {
            (Some(v), _) => &v.in_buf,
            (None, Some(slot)) => slot,
            (None, None) => {
                return Err(DeviceError::Backend {
                    message: "Missing X-Trans destination buffer in FusedXTransTileArena"
                        .to_owned(),
                });
            }
        };
        stream.dispatch(
            kernel,
            kernel.grid(tw, th),
            &[cfa_after_ca, xt_dst, &arena.xtrans_ubo],
        )?;
        let post_vst: &TypedBuffer<RgbaPixel> = if let Some(ref vst) = arena.vst {
            let num_scales = vst_cfg.scale_mode.num_scales();
            for (s, ubo) in vst.scale_uniforms.iter().enumerate().take(num_scales) {
                ubo.write(&[vst_cfg.to_gpu_uniforms(tw, th, s, None)])?;
            }
            stream.barrier_compute()?;
            self.record_denoise_vst_atrous(
                stream,
                (tw, th),
                xt_dst,
                &vst.out_buf,
                vst,
                num_scales,
            )?;
            &vst.out_buf
        } else {
            xt_dst
        };
        if let (Some(deconv_ubo), Some(mask), Some((y_src, y_dst))) =
            (&arena.deconv_ubo, &arena.f32_slot1, &arena.rl_y_slots)
        {
            deconv_ubo.write(&[deconv_cfg.to_gpu_uniforms(tw, th, None)])?;
            let deconv_dst = arena.final_buf()?;
            stream.barrier_compute()?;
            self.record_capture_deconv_rl_aliased(
                stream,
                (tw, th),
                (post_vst, deconv_dst),
                (active_cfa, mask, y_src, y_dst),
                deconv_ubo,
                true,
            )?;
        }
        Ok(())
    }

    fn run_fused_xtrans_tile_loop(
        &self,
        tiles: &[XTransTileWindow],
        cfa_f32: &[f32],
        (xtrans_cfg, vst_cfg, deconv_cfg): (
            &DemosaicXTransConfig,
            &WaveletDenoiseConfig,
            &CaptureDeconvConfig,
        ),
        arena: &FusedXTransTileArena<'_>,
        full_plane: &mut [[f32; RGB_CHANNELS]],
    ) -> Result<()> {
        let frame_w = xtrans_cfg.width as usize;
        let overlap = arena.in_cfa_b.is_some();
        let kernel = get_or_compile_xtrans_kernel(&self.device)?;
        let final_buf = arena.final_buf()?;
        let mut prev_rgba: Vec<RgbaPixel> = Vec::new();
        let mut prev_tile: Option<XTransTileWindow> = None;
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let mut timer = PassTimerRecorder::new(self.is_gpu_pass_timings_enabled());

        if let Some(&first_tile) = tiles.first() {
            upload_xtrans_tile_cfa(&arena.in_cfa_a, cfa_f32, frame_w, first_tile)?;
        }
        for (idx, &tile) in tiles.iter().enumerate() {
            if idx > 0 {
                stream.begin()?;
            }
            let active_cfa: &TypedBuffer<f32> = match (overlap, idx % 2, &arena.in_cfa_b) {
                (true, 1, Some(alt)) => alt,
                _ => &arena.in_cfa_a,
            };
            if !overlap && idx > 0 {
                upload_xtrans_tile_cfa(active_cfa, cfa_f32, frame_w, tile)?;
            }
            if idx == 0 {
                timer.begin_pass(&mut stream, "fused_xtrans_tile");
            }
            self.record_fused_xtrans_tile(
                &mut stream,
                tile,
                (xtrans_cfg, vst_cfg, deconv_cfg),
                (kernel.as_ref(), arena, active_cfa),
            )?;
            if idx == 0 {
                timer.end_pass(&mut stream, "fused_xtrans_tile");
            }
            let tile_pixels = (tile.tw as usize).saturating_mul(tile.th as usize);
            if overlap {
                stream.submit_async()?;
                if let Some(done) = prev_tile.take() {
                    copy_xtrans_tile_interior(full_plane, frame_w, &prev_rgba, done);
                }
                if let Some(&next_tile) = tiles.get(idx + 1) {
                    let next_cfa: &TypedBuffer<f32> = match ((idx + 1) % 2, &arena.in_cfa_b) {
                        (1, Some(alt)) => alt,
                        _ => &arena.in_cfa_a,
                    };
                    upload_xtrans_tile_cfa(next_cfa, cfa_f32, frame_w, next_tile)?;
                    self.async_tile_overlaps.fetch_add(1, Ordering::Relaxed);
                }
                stream.wait()?;
                if idx == 0 {
                    timer.finish_into(self, &stream);
                    timer = PassTimerRecorder::new(false);
                }
                prev_rgba.resize(tile_pixels, [0.0; 4]);
                final_buf.with_slice(|rgba| prev_rgba.copy_from_slice(&rgba[..tile_pixels]))?;
                prev_tile = Some(tile);
            } else {
                self.submit_stream_sync(&mut stream)?;
                if idx == 0 {
                    timer.finish_into(self, &stream);
                    timer = PassTimerRecorder::new(false);
                }
                final_buf.with_slice(|rgba| {
                    copy_xtrans_tile_interior(full_plane, frame_w, &rgba[..tile_pixels], tile);
                })?;
            }
        }
        if let Some(last) = prev_tile.take() {
            copy_xtrans_tile_interior(full_plane, frame_w, &prev_rgba, last);
        }
        drop(stream);
        Ok(())
    }

    /// Single-pass GPU-fused tiled X-Trans pre-grade (`auto_ca` + `demosaic_xtrans` + `VST` +
    /// `capture_deconv_rl`) using a combined `6×6`-aligned halo, [`TransientGpuBufferArena`]
    /// stage-lifetime aliasing, and double-buffered async tile overlap with zero full-frame
    /// intermediate host `Vec<[f32; 3]>` round-trips.
    pub(super) fn demosaic_xtrans_and_deconv_tiled(
        &self,
        cfa_f32: &[f32],
        (xtrans_cfg, ca_poly): (&DemosaicXTransConfig, Option<LateralCaPolynomial>),
        vst_cfg: &WaveletDenoiseConfig,
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
        max_binding_bytes: u64,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        let (width, height) = (xtrans_cfg.width, xtrans_cfg.height);
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let deconv_cfg = CaptureDeconvConfig::from_recipe_and_noise(recipe, dng_noise, 1.0);
        let has_ca =
            ca_poly.is_some_and(|p| p.red_c1_c2 != [0.0, 0.0] || p.blue_c1_c2 != [0.0, 0.0]);
        let raw_halo = XTRANS_TILE_HALO_PX
            .saturating_add(if has_ca { AUTO_CA_TILE_HALO_PX } else { 0 })
            .saturating_add(if vst_cfg.is_active() {
                VST_STANDALONE_TILE_HALO_PX
            } else {
                0
            })
            .saturating_add(if deconv_cfg.is_active() {
                CAPTURE_DECONV_TILE_HALO_PX
            } else {
                0
            });
        let desired_halo = raw_halo.next_multiple_of(XTRANS_CFA_PERIOD_U32);
        let (tiles, max_tile_pixels) =
            plan_xtrans_fused_tiles((width, height), max_binding_bytes, desired_halo)?;
        let overlap = can_overlap_async_tiles(tiles.len());
        let arena = FusedXTransTileArena::acquire(
            self,
            max_tile_pixels,
            overlap,
            (xtrans_cfg, ca_poly),
            (vst_cfg, &deconv_cfg),
        )?;
        let mut full_plane = vec![[0.0_f32; RGB_CHANNELS]; pixel_count];
        let res = self.run_fused_xtrans_tile_loop(
            &tiles,
            cfa_f32,
            (xtrans_cfg, vst_cfg, &deconv_cfg),
            &arena,
            &mut full_plane,
        );
        arena.release(self, res.is_err());
        if res.is_ok() {
            self.fused_xtrans_tiled_dispatches
                .fetch_add(1, Ordering::Relaxed);
        }
        self.trim_scratch_buffers();
        res.map(|()| full_plane)
    }

    /// Runs workgroup-tiled Fujifilm X-Trans `6×6` directional demosaicing (`demosaic_xtrans.tmpl.wgsl`),
    /// optional WB-adaptive Generalized Anscombe VST + 5-scale `Y0U0V0` À-Trous wavelets, and optional
    /// 4-iteration clip-safe Richardson-Lucy capture deconvolution on `self.device`, seamlessly
    /// strip-tiling along `24`-row (`lcm(6, 8)`) `6×6`-phase-aligned bands whenever the frame exceeds
    /// the device's per-binding byte budget (e.g. `26–40 MP` X-Trans or mobile `32 MiB` limits).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU shader compilation/dispatch fails.
    pub fn demosaic_xtrans_and_deconv_scene_linear_f32(
        &self,
        cfa_f32: &[f32],
        dims: (u32, u32),
        cfa: XTransCfaPattern,
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        self.demosaic_xtrans_and_deconv_scene_linear_f32_with_limit(
            cfa_f32,
            dims,
            cfa,
            recipe,
            dng_noise,
            self.effective_max_storage_binding_bytes(),
        )
    }

    /// Variant of [`Self::demosaic_xtrans_and_deconv_scene_linear_f32`] with an explicit
    /// `max_binding_bytes` ceiling per GPU storage buffer.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid, `max_binding_bytes` is too small for a
    /// single padded tile, or GPU dispatch fails.
    pub fn demosaic_xtrans_and_deconv_scene_linear_f32_with_limit(
        &self,
        cfa_f32: &[f32],
        (width, height): (u32, u32),
        cfa: XTransCfaPattern,
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
        max_binding_bytes: u64,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        let pixel_count = Self::validate_cfa_input_len(cfa_f32, width, height)?;
        let ca_amount = recipe.effective_raw_auto_ca_amount();
        let ca_poly = if ca_amount > 0.0 {
            estimate_scaled_xtrans_auto_ca_polynomial(
                &cfa_f32[..pixel_count],
                width,
                height,
                cfa,
                ca_amount,
            )
        } else {
            None
        };
        self.demosaic_xtrans_and_deconv_scene_linear_f32_with_ca_poly(
            &cfa_f32[..pixel_count],
            (width, height),
            cfa,
            recipe,
            (dng_noise, ca_poly),
            max_binding_bytes,
        )
    }

    pub(crate) fn demosaic_xtrans_and_deconv_scene_linear_f32_with_ca_poly(
        &self,
        cfa_f32: &[f32],
        (width, height): (u32, u32),
        cfa: XTransCfaPattern,
        recipe: &FilmRecipe,
        (dng_noise, ca_poly): (Option<DngNoiseModel>, Option<LateralCaPolynomial>),
        max_binding_bytes: u64,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        let pixel_count = Self::validate_cfa_input_len(cfa_f32, width, height)?;
        let xtrans_cfg =
            DemosaicXTransConfig::from_recipe_and_noise(width, height, cfa, recipe, dng_noise);
        let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
            recipe,
            dng_noise,
            resolve_recipe_stock_id(recipe),
            crate::cpu_reference::capture_wavelet_scale_mode_for_recipe(recipe),
        );
        if requires_tiling(width, height, max_binding_bytes) {
            return self.demosaic_xtrans_and_deconv_tiled(
                &cfa_f32[..pixel_count],
                (&xtrans_cfg, ca_poly),
                &vst_cfg,
                recipe,
                dng_noise,
                max_binding_bytes,
            );
        }
        self.demosaic_xtrans_and_deconv_untiled(
            &cfa_f32[..pixel_count],
            (&xtrans_cfg, ca_poly),
            &vst_cfg,
            recipe,
            dng_noise,
        )
    }

    fn demosaic_xtrans_and_deconv_untiled(
        &self,
        cfa_slice: &[f32],
        (xtrans_cfg, ca_poly): (&DemosaicXTransConfig, Option<LateralCaPolynomial>),
        vst_cfg: &WaveletDenoiseConfig,
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        let (width, height, cfa) = (xtrans_cfg.width, xtrans_cfg.height, xtrans_cfg.cfa);
        let dims = (width, height);
        let pixel_count = cfa_slice.len();
        let kernel = get_or_compile_xtrans_kernel(&self.device)?;
        let ca_u = ca_poly
            .filter(|p| p.red_c1_c2 != [0.0, 0.0] || p.blue_c1_c2 != [0.0, 0.0])
            .map(|p| p.to_xtrans_gpu_uniforms(width, height, cfa));
        let deconv_cfg = CaptureDeconvConfig::from_recipe_and_noise(recipe, dng_noise, 1.0);
        let arena = UntiledPregradeArena::acquire(
            self,
            cfa_slice,
            dims,
            ca_u,
            (vst_cfg, &deconv_cfg),
            (None, true),
        )?;
        let xtrans_ubo = TypedBuffer::<DemosaicXTransUniforms>::uniform_from(
            &self.device,
            &[xtrans_cfg.to_gpu_uniforms()],
        )?;
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let mut timer = PassTimerRecorder::new(self.is_gpu_pass_timings_enabled());
        let exec_res = (|| -> Result<Vec<[f32; RGB_CHANNELS]>> {
            let demosaic_in = arena.record_optional_ca(self, &mut stream, &mut timer, dims)?;
            let xtrans_dst = arena.demosaic_dst()?;
            timer.begin_pass(&mut stream, "demosaic_xtrans");
            stream.dispatch(
                kernel.as_ref(),
                kernel.grid(width, height),
                &[demosaic_in, xtrans_dst, &xtrans_ubo],
            )?;
            timer.end_pass(&mut stream, "demosaic_xtrans");
            let post_vst = self.record_optional_vst_stage(
                &mut stream,
                dims,
                xtrans_dst,
                arena.vst_scratch.as_deref(),
                vst_cfg.scale_mode.num_scales(),
            )?;
            let final_buf = arena.final_pregrade_buf()?;
            if arena.deconv_ubo.is_some() {
                arena.record_deconv_into(
                    self,
                    &mut stream,
                    &mut timer,
                    dims,
                    (post_vst, final_buf),
                )?;
            }
            self.submit_stream_sync(&mut stream)?;
            timer.finish_into(self, &stream);
            final_buf.with_slice(|pixels| rgba_f32_to_rgb_f32_unbounded(&pixels[..pixel_count]))
        })();
        drop((stream, xtrans_ubo));
        arena.release(self, exec_res.is_err());
        self.trim_scratch_buffers();
        exec_res
    }
}
