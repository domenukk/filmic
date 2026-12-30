//! GPU-accelerated Bayer calibration (`bayer_calibrate.tmpl.wgsl`) and standalone GPU demosaicing
//! (`bayer_denoise.tmpl.wgsl` + `demosaic.tmpl.wgsl`) for [`FilmicComputePipeline`].

use std::sync::Arc;

use gpu_compute::{
    CommandStream, ComputeKernel, DeviceError, Result, TypedBuffer, layout::ShaderType,
};

use crate::{
    constants::{RGB_CHANNELS, TOTAL_PIPELINE_HALO_RADIUS},
    gpu_compute_kernels::FilmicComputePipeline,
    pipeline::{
        cfa::{BayerCfa, CfaColor},
        dng_opcode::{DngGainMapOpcode, pack_dng_gain_maps_for_gpu},
        grading::{
            ensure_compute_pipeline_ready, is_hardware_gpu_device, try_get_compute_pipeline,
        },
        raw::RawCalibration,
    },
    recipe::FilmRecipe,
    tiling::{
        bayer_bytes_per_sample, clamp_bayer_coord, copy_tile_interior_rgb_f32,
        extract_padded_tile_with_clamp_into, plan_tiles_from_binding_limit, requires_tiling,
    },
};

const QUAD_SLOTS: usize = 4;
const SAMPLES_PER_PACKED_U32: usize = 2;
const BITS_PER_U16: u32 = 16;
const LOW_U16_MASK: u32 = 0xFFFF;
const APPLY_MATRIX_ENABLED: f32 = 1.0;
const APPLY_MATRIX_DISABLED: f32 = 0.0;

/// Uniform buffer matching `struct BayerCalibUniforms` in `src/shaders/bayer_calibrate.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct BayerCalibUniforms {
    /// `[quad_width, quad_height, row_stride_u32, packed_cfa_colors]`.
    pub dims_and_cfa: [u32; 4],
    /// Per-slot sensor black levels (`slot 0..3`).
    pub black_levels: [f32; 4],
    /// Per-slot `1.0 / max(white - black, 1.0)` spans (`slot 0..3`).
    pub inv_spans: [f32; 4],
    /// Per-slot `AsShotNeutral` white-balance gains (`slot 0..3`).
    pub wb_gains: [f32; 4],
    /// `xyz = cam_to_srgb[0]`, `w = ev_gain`.
    pub cam_to_srgb_row0: [f32; 4],
    /// `xyz = cam_to_srgb[1]`, `w = apply_matrix` (`1.0` = matrix + sRGB, `0.0` = linear WB only).
    pub cam_to_srgb_row1: [f32; 4],
    /// `xyz = cam_to_srgb[2]`, `w = 0.0`.
    pub cam_to_srgb_row2: [f32; 4],
    /// `[map_points_v, map_points_h, top, left]`.
    pub gain_map_grid: [u32; 4],
    /// `[origin_v, origin_h, inv_spacing_v, inv_spacing_h]`.
    pub gain_map_geom: [f32; 4],
    /// `[bottom, right, full_height, full_width]`.
    pub gain_map_bounds: [u32; 4],
}

const _: () = {
    assert!(
        size_of::<BayerCalibUniforms>()
            == size_of::<crate::gpu_compute_kernels::embedded::bayer_calibrate::BayerCalibUniforms>(
            ),
        "BayerCalibUniforms size must match wgsl-tmpl reflected BayerCalibUniforms"
    );
};

/// Optional 4-plane DNG `OpcodeList2` `GainMap` descriptor for `bayer_calibrate.tmpl.wgsl`.
#[derive(Debug, Clone, Copy)]
pub struct GainMapGpuSpec<'a> {
    /// Flattened 4-plane gain map (`4 * points_v * points_h` floats).
    pub planes: &'a [f32],
    /// `[points_v, points_h, top, left]`.
    pub grid: [u32; 4],
    /// `[origin_v, origin_h, inv_spacing_v, inv_spacing_h]`.
    pub geom: [f32; 4],
    /// `[bottom, right, full_height, full_width]`.
    pub bounds: [u32; 4],
}

const fn cfa_color_code(color: CfaColor) -> u32 {
    match color {
        CfaColor::Red => 0,
        CfaColor::Green => 1,
        CfaColor::Blue => 2,
    }
}

/// Packs the 4 quad slot colors (`2` bits per slot) for `bayer_calibrate.tmpl.wgsl`.
#[must_use]
pub const fn pack_cfa_quad_colors(cfa: BayerCfa) -> u32 {
    let cell = cfa.cell();
    cfa_color_code(cell[0])
        | (cfa_color_code(cell[1]) << 2)
        | (cfa_color_code(cell[2]) << 4)
        | (cfa_color_code(cell[3]) << 6)
}

impl BayerCalibUniforms {
    /// Builds [`BayerCalibUniforms`] for a `quad_w × quad_h` (`2×2` quad grid) Bayer mosaic.
    #[must_use]
    pub fn from_calibration(
        quad_w: u32,
        quad_h: u32,
        cfa: BayerCfa,
        calibration: &RawCalibration<'_>,
        cam_to_srgb: Option<&[[f32; 3]; 3]>,
        ev_gain: f32,
        gain_map: Option<&GainMapGpuSpec<'_>>,
    ) -> Self {
        let cell = cfa.cell();
        let mut black_levels = [0.0_f32; QUAD_SLOTS];
        let mut inv_spans = [1.0_f32 / 65535.0; QUAD_SLOTS];
        let mut wb_gains = [1.0_f32; QUAD_SLOTS];
        for slot in 0..QUAD_SLOTS {
            let ch = cfa_color_code(cell[slot]) as usize;
            let black = f32::from(calibration.blacklevels[ch]);
            let white = f32::from(calibration.whitelevels[ch]).max(black + 1.0);
            black_levels[slot] = black;
            inv_spans[slot] = 1.0 / (white - black);
            wb_gains[slot] = calibration.white_balance.gain(ch);
        }
        let (row0, row1, row2) = if let Some(m) = cam_to_srgb {
            (
                [m[0][0], m[0][1], m[0][2], ev_gain],
                [m[1][0], m[1][1], m[1][2], APPLY_MATRIX_ENABLED],
                [m[2][0], m[2][1], m[2][2], 0.0],
            )
        } else {
            (
                [1.0, 0.0, 0.0, 1.0],
                [0.0, 1.0, 0.0, APPLY_MATRIX_DISABLED],
                [0.0, 0.0, 1.0, 0.0],
            )
        };
        let (gain_map_grid, gain_map_geom, gain_map_bounds) = if let Some(gm) = gain_map {
            (gm.grid, gm.geom, gm.bounds)
        } else {
            ([0; 4], [0.0; 4], [0; 4])
        };
        Self {
            dims_and_cfa: [quad_w, quad_h, quad_w, pack_cfa_quad_colors(cfa)],
            black_levels,
            inv_spans,
            wb_gains,
            cam_to_srgb_row0: row0,
            cam_to_srgb_row1: row1,
            cam_to_srgb_row2: row2,
            gain_map_grid,
            gain_map_geom,
            gain_map_bounds,
        }
    }
}

/// Strongly-typed request descriptor for [`FilmicComputePipeline::calibrate_bayer_mosaic`].
#[derive(Debug, Clone, Copy)]
pub struct BayerCalibRequest<'a> {
    /// Sensor width in pixels.
    pub width: usize,
    /// Sensor height in pixels.
    pub height: usize,
    /// Bayer CFA layout of the mosaic.
    pub cfa: BayerCfa,
    /// Per-channel black/white levels and white balance gains.
    pub calibration: &'a RawCalibration<'a>,
    /// Optional 3×3 Camera-to-sRGB matrix (`None` = linear WB normalization only).
    pub cam_to_srgb: Option<&'a [[f32; 3]; 3]>,
    /// Linear baseline exposure gain (`2^BaselineExposure`).
    pub ev_gain: f32,
    /// Optional 4-plane DNG `OpcodeList2` `GainMap` lens-shading grid.
    pub gain_map: Option<&'a GainMapGpuSpec<'a>>,
}

type BayerSamplePair = [u16; SAMPLES_PER_PACKED_U32];

fn pack_mosaic_rows_u32_into(
    samples: &[u16],
    packed: &mut [u32],
    width: usize,
    even_w: usize,
    even_h: usize,
) {
    let quad_cols = even_w / SAMPLES_PER_PACKED_U32;
    for (src_row, dst_row) in samples
        .chunks(width)
        .take(even_h)
        .zip(packed.chunks_exact_mut(quad_cols))
    {
        let (pairs, _) = src_row[..even_w].as_chunks::<SAMPLES_PER_PACKED_U32>();
        for (dst_word, &[s0, s1]) in dst_row.iter_mut().zip(pairs.iter()) {
            *dst_word = u32::from(s0) | (u32::from(s1) << BITS_PER_U16);
        }
    }
}

fn unpack_mosaic_rows_u32(
    packed: &[u32],
    samples: &mut [u16],
    width: usize,
    even_w: usize,
    even_h: usize,
) {
    let quad_cols = even_w / SAMPLES_PER_PACKED_U32;
    for (dst_row, src_row) in samples
        .chunks_mut(width)
        .take(even_h)
        .zip(packed.chunks_exact(quad_cols))
    {
        let (dst_pairs, _) = dst_row[..even_w].as_chunks_mut::<SAMPLES_PER_PACKED_U32>();
        for (pair, &word) in dst_pairs.iter_mut().zip(src_row.iter()) {
            let unpacked: BayerSamplePair = [
                (word & LOW_U16_MASK) as u16,
                ((word >> BITS_PER_U16) & LOW_U16_MASK) as u16,
            ];
            *pair = unpacked;
        }
    }
}

impl FilmicComputePipeline {
    /// Executes `bayer_calibrate.tmpl.wgsl` on `self.device` to normalize `samples` in place
    /// (black/white levels, `AsShotNeutral` WB, optional 4-plane `GainMap`, highlight
    /// reconstruction, `cam_to_srgb` matrix, and chrominance-preserving shoulder).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU buffer allocation/dispatch fails.
    pub fn calibrate_bayer_mosaic(
        &self,
        req: &BayerCalibRequest<'_>,
        samples: &mut [u16],
    ) -> Result<()> {
        let width = req.width;
        let height = req.height;
        let even_w = width & !1;
        let even_h = height & !1;
        if even_w == 0 || even_h == 0 || samples.len() < even_h.saturating_mul(width) {
            return Ok(());
        }
        let quad_cols = even_w / SAMPLES_PER_PACKED_U32;
        let quad_rows = even_h / SAMPLES_PER_PACKED_U32;
        let quad_w = u32::try_from(quad_cols).map_err(|_| DeviceError::Backend {
            message: format!("quad_cols {quad_cols} overflows u32"),
        })?;
        let quad_h = u32::try_from(quad_rows).map_err(|_| DeviceError::Backend {
            message: format!("quad_rows {quad_rows} overflows u32"),
        })?;
        let packed_len = even_h
            .checked_mul(quad_cols)
            .ok_or_else(|| DeviceError::Backend {
                message: format!("packed u32 length overflow for {width}x{height}"),
            })?;
        let binding_limit = self.effective_max_storage_binding_bytes();
        let max_words = usize::try_from(binding_limit / 4).unwrap_or(usize::MAX);
        if packed_len > max_words {
            return Err(DeviceError::Backend {
                message: format!(
                    "Bayer mosaic {width}x{height} ({packed_len} u32 words) exceeds single storage buffer limit"
                ),
            });
        }

        let in_buf = TypedBuffer::<u32>::storage_with(&self.device, packed_len, |dst| {
            pack_mosaic_rows_u32_into(samples, dst, width, even_w, even_h);
        })?;
        let out_buf = TypedBuffer::<u32>::storage(&self.device, packed_len)?;
        let uniforms = BayerCalibUniforms::from_calibration(
            quad_w,
            quad_h,
            req.cfa,
            req.calibration,
            req.cam_to_srgb,
            req.ev_gain,
            req.gain_map,
        );
        let uniform_buf =
            TypedBuffer::<BayerCalibUniforms>::uniform_from(&self.device, &[uniforms])?;
        let has_gain_map = req.gain_map.is_some_and(|gm| !gm.planes.is_empty());
        let gain_slice: &[f32] = match req.gain_map {
            Some(gm) if !gm.planes.is_empty() => gm.planes,
            _ => &[1.0_f32],
        };
        let gain_buf = TypedBuffer::<f32>::storage_from(&self.device, gain_slice)?;

        let kernel: &dyn ComputeKernel = if has_gain_map {
            self.kernels.bayer_calibrate_gain_map.kernel()?.as_ref()
        } else {
            self.kernels.bayer_calibrate.kernel()?.as_ref()
        };

        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        stream.dispatch(
            kernel,
            kernel.grid(quad_w, quad_h),
            &[&in_buf, &out_buf, &uniform_buf, &gain_buf],
        )?;
        stream.submit_and_wait()?;
        drop(stream);

        out_buf.with_slice(|gpu_packed| {
            unpack_mosaic_rows_u32(gpu_packed, samples, width, even_w, even_h);
        })
    }

    /// Executes `bayer_denoise.tmpl.wgsl` directly on a normalized `[0.0, 1.0]` Bayer plane using
    /// explicit Poisson-Gaussian `(noise_a, noise_b)` sensor variance parameters.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/buffer length are invalid or GPU dispatch fails.
    pub fn denoise_bayer_plane(
        &self,
        samples: &[f32],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        noise_a: f32,
        noise_b: f32,
    ) -> Result<Vec<f32>> {
        if width == 0 || height == 0 {
            return Err(DeviceError::Backend {
                message: format!("Image dimensions must be positive: {width}x{height}"),
            });
        }
        let pixel_count = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| DeviceError::Backend {
                message: format!("Bayer dimensions overflow usize: {width}x{height}"),
            })?;
        if samples.len() < pixel_count {
            return Err(DeviceError::Backend {
                message: format!(
                    "Bayer sample slice too short: {} floats for {width}x{height} (need {pixel_count})",
                    samples.len()
                ),
            });
        }
        if recipe.denoise_luma <= 0.0 && recipe.denoise_chroma <= 0.0 {
            return Ok(samples[..pixel_count].to_vec());
        }
        let in_buf = TypedBuffer::<f32>::storage_from(&self.device, &samples[..pixel_count])?;
        let out_buf = TypedBuffer::<f32>::storage(&self.device, pixel_count)?;
        let uniforms =
            crate::gpu_compute_kernels::FilmSimUniforms::from_recipe(recipe, (width, height), None)
                .with_noise_profile(noise_a, noise_b, 1.0);
        let uniform_buf = TypedBuffer::<crate::gpu_compute_kernels::FilmSimUniforms>::uniform_from(
            &self.device,
            &[uniforms],
        )?;
        let pc = crate::gpu_compute_kernels::create_push_constants(
            width,
            height,
            recipe,
            recipe.time,
            false,
        );
        let denoise = self.kernels.bayer_denoise.kernel()?;
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        stream.dispatch_pushed(
            denoise.as_ref(),
            denoise.grid(width, height),
            &[&in_buf, &out_buf, &uniform_buf],
            &pc,
        )?;
        stream.submit_and_wait()?;
        drop(stream);
        out_buf.read()
    }

    /// Runs `bayer_denoise.tmpl.wgsl` (when `denoise_luma > 0.0 || denoise_chroma > 0.0`) followed
    /// by `demosaic.tmpl.wgsl` (5×5 Malvar-He-Cutler with DPC, GIC, and highlight reconstruction)
    /// on `self.device`, returning ungraded 8-bit RGB (`width * height * 3` bytes).
    ///
    /// Automatically switches to [`Self::demosaic_bayer_tiled`] when `width * height * 16` exceeds
    /// `DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE`.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are zero or GPU buffer allocation/dispatch fails.
    pub fn demosaic_bayer(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
    ) -> Result<Vec<u8>> {
        if width == 0 || height == 0 {
            return Err(DeviceError::Backend {
                message: format!("Image dimensions must be positive: {width}x{height}"),
            });
        }
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            return self.demosaic_bayer_tiled(raw_bytes, width, height, recipe, binding_limit);
        }
        let out = self.run_bayer_demosaic_cached(raw_bytes, width, height, recipe, None);
        self.trim_scratch_buffers();
        out
    }

    /// Runs GPU Bayer denoise + MHC demosaic with an explicit optional [`crate::pipeline::dng_opcode::DngNoiseModel`].
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are zero or GPU execution fails.
    pub fn demosaic_bayer_f32_with_noise(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        if width == 0 || height == 0 {
            return Err(DeviceError::Backend {
                message: format!("Image dimensions must be positive: {width}x{height}"),
            });
        }
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            return self.demosaic_bayer_f32_tiled_with_noise(
                raw_bytes,
                (width, height),
                recipe,
                dng_noise,
                binding_limit,
            );
        }
        let out = self.run_bayer_demosaic_f32_cached(raw_bytes, width, height, recipe, dng_noise);
        self.trim_scratch_buffers();
        out
    }

    /// Tiled GPU float-plane demosaicing (`bayer_denoise.tmpl.wgsl` + `demosaic.tmpl.wgsl`).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/sizes are invalid or GPU execution fails on any tile.
    pub fn demosaic_bayer_f32_tiled(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        max_storage_buffer_binding_size: u64,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        self.demosaic_bayer_f32_tiled_with_noise(
            raw_bytes,
            (width, height),
            recipe,
            None,
            max_storage_buffer_binding_size,
        )
    }

    fn demosaic_bayer_f32_tiled_with_noise(
        &self,
        raw_bytes: &[u8],
        (width, height): (u32, u32),
        recipe: &FilmRecipe,
        dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
        max_storage_buffer_binding_size: u64,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        let total_rgb_bytes =
            Self::validate_bayer_tiled_frame(raw_bytes, width, height, "demosaic_bayer_f32_tiled")?;
        let pixel_count = total_rgb_bytes / RGB_CHANNELS;
        let bytes_per_sample = bayer_bytes_per_sample(raw_bytes, width, height);
        let plan = plan_tiles_from_binding_limit(
            width,
            height,
            max_storage_buffer_binding_size,
            TOTAL_PIPELINE_HALO_RADIUS,
        );
        let mut full_out = vec![[0.0_f32; RGB_CHANNELS]; pixel_count];
        let mut padded_raw_buf = Vec::new();
        let stitched = plan.tiles.iter().try_for_each(|tile| {
            extract_padded_tile_with_clamp_into(
                &mut padded_raw_buf,
                raw_bytes,
                (width, height),
                tile,
                bytes_per_sample,
                clamp_bayer_coord,
            );
            let tile_f32 = self.run_bayer_demosaic_f32_tile_cached(
                &padded_raw_buf,
                (tile.padded_w, tile.padded_h),
                (width, height),
                recipe,
                dng_noise,
            )?;
            copy_tile_interior_rgb_f32(&mut full_out, width, &tile_f32, tile);
            Ok(())
        });
        self.trim_scratch_buffers();
        stitched.map(|()| full_out)
    }

    /// Tiled GPU demosaicing (`bayer_denoise.tmpl.wgsl` + `demosaic.tmpl.wgsl`) for high-MP frames.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are zero or GPU execution fails on any tile.
    pub fn demosaic_bayer_tiled(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        max_storage_buffer_binding_size: u64,
    ) -> Result<Vec<u8>> {
        let total_rgb_bytes =
            Self::validate_bayer_tiled_frame(raw_bytes, width, height, "demosaic_bayer_tiled")?;
        let bytes_per_sample = bayer_bytes_per_sample(raw_bytes, width, height);
        self.execute_tiled_stitch(
            width,
            height,
            total_rgb_bytes,
            max_storage_buffer_binding_size,
            |tile, padded_raw_buf, graded_tile_buf| {
                extract_padded_tile_with_clamp_into(
                    padded_raw_buf,
                    raw_bytes,
                    (width, height),
                    tile,
                    bytes_per_sample,
                    clamp_bayer_coord,
                );
                self.run_bayer_demosaic_tile_cached_into(
                    padded_raw_buf,
                    (tile.padded_w, tile.padded_h),
                    (width, height),
                    recipe,
                    graded_tile_buf,
                )
            },
        )
    }
}

/// Parameters for [`try_calibrate_mosaic_on_hardware_gpu`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct HardwareCalibParams<'a> {
    /// Sensor width in pixels.
    pub width: usize,
    /// Sensor height in pixels.
    pub height: usize,
    /// Bayer CFA pattern.
    pub cfa: BayerCfa,
    /// Black/white level and white balance calibration.
    pub calibration: &'a RawCalibration<'a>,
    /// Optional 3×3 Camera-to-sRGB matrix.
    pub cam_to_srgb: Option<&'a [[f32; 3]; 3]>,
    /// Linear baseline exposure gain.
    pub ev_gain: f32,
    /// DNG `OpcodeList2` gain map descriptors.
    pub gain_maps: &'a [DngGainMapOpcode],
}

/// Attempts to calibrate `samples` in place on the hardware GPU via `bayer_calibrate.tmpl.wgsl`,
/// returning `true` when GPU calibration succeeded and `false` when the caller should run the
/// deterministic CPU reference fallback.
#[must_use]
pub(crate) fn try_calibrate_mosaic_on_hardware_gpu(
    params: &HardwareCalibParams<'_>,
    samples: &mut [u16],
) -> bool {
    let width = params.width;
    let height = params.height;
    if width < 2 || height < 2 {
        return false;
    }
    ensure_compute_pipeline_ready();
    if let Some((pipeline, backend_name)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        let packed_gm = if params.gain_maps.is_empty() {
            None
        } else {
            let Some(packed) = pack_dng_gain_maps_for_gpu(params.gain_maps, width, height) else {
                return false;
            };
            Some(packed)
        };
        let gm_spec = packed_gm.as_ref().map(|p| GainMapGpuSpec {
            planes: &p.planes,
            grid: p.grid,
            geom: p.geom,
            bounds: p.bounds,
        });
        let req = BayerCalibRequest {
            width,
            height,
            cfa: params.cfa,
            calibration: params.calibration,
            cam_to_srgb: params.cam_to_srgb,
            ev_gain: params.ev_gain,
            gain_map: gm_spec.as_ref(),
        };
        match pipeline.calibrate_bayer_mosaic(&req, samples) {
            Ok(()) => return true,
            Err(err) => {
                log::warn!(
                    "GPU calibrate_bayer_mosaic failed on {backend_name} ({width}x{height}), falling back to CPU reference: {err}"
                );
            }
        }
    }
    false
}

/// Demosaics a 16-bit LE RGGB Bayer buffer directly into unquantized 32-bit float `[f32; 3]`
/// pixels (`[0.0, 1.0]`) on the hardware GPU (`bayer_denoise.tmpl.wgsl` + `demosaic.tmpl.wgsl`)
/// when a physical discrete/integrated GPU is present, falling back to
/// [`crate::pipeline::raw::demosaic_rggb_u16_le_f32_with_recipe`] on software/CPU adapters or
/// tiled frames.
///
/// # Errors
///
/// Returns an error if both GPU demosaicing and the CPU reference demosaicer fail.
pub(crate) fn demosaic_rggb_f32_gpu_or_fallback(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) -> std::result::Result<Vec<[f32; RGB_CHANNELS]>, Box<dyn std::error::Error>> {
    demosaic_rggb_f32_gpu_or_fallback_with_noise(u16_le_bytes, width, height, recipe, None)
}

pub(crate) fn demosaic_rggb_f32_gpu_or_fallback_with_noise(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
) -> std::result::Result<Vec<[f32; RGB_CHANNELS]>, Box<dyn std::error::Error>> {
    ensure_compute_pipeline_ready();
    if width >= 4
        && height >= 4
        && let Some((pipeline, backend_name)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        match pipeline.demosaic_bayer_f32_with_noise(u16_le_bytes, width, height, recipe, dng_noise)
        {
            Ok(rgb_f32) => return Ok(rgb_f32),
            Err(err) => {
                log::warn!(
                    "GPU demosaic_bayer_f32_with_noise failed on {backend_name} ({width}x{height}), falling back to CPU reference: {err}"
                );
            }
        }
    }
    crate::pipeline::raw::demosaic_rggb_u16_le_f32_for_recipe_with_noise(
        u16_le_bytes,
        width,
        height,
        recipe,
        dng_noise,
    )
}

#[cfg(test)]
mod tests;
