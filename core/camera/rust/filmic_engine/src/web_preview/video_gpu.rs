//! Headless WebGPU video-frame grader (`wasm32` only) designed to execute inside a dedicated
//! browser Web Worker (`navigator.gpu` without any DOM `<canvas>` or surface swapchain).
//!
//! Reuses the exact `film_grade_image` + half-resolution `blur` + `viewfinder_blit` WGSL compute
//! and render pipelines from [`super::gpu`] and [`super::renderer`], keeping exported browser video
//! color science 1:1 with the live WebGPU viewfinder while running ~100–300× faster than
//! single-threaded CPU WASM on heavy film stocks (`NostalgicSun`, `Vivid400`, `SundayMorning`).
//!
//! Software / `SwiftShader` fallback adapters are deliberately rejected in [`WebVideoGpuGrader::create`]
//! so callers cleanly switch to the multi-worker parallel SIMD128 CPU grading pool instead of
//! paying software-rasterizer GPU readback overhead.

use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex, PoisonError},
    task::{Context, Poll, Waker},
};

use serde::Deserialize;
use wasm_bindgen::prelude::*;

use super::{
    gpu::{
        BlurTargets, FRAME_FORMAT, GradeViews, LutTexture, Pipelines, Uniforms, WORKING_FORMAT,
        frame_texture,
    },
    plan::{
        GradePipelineKey, RGBA8_BYTES_PER_PIXEL, ReadbackExtent, blur_dims, padded_bytes_per_row,
        prepare_video_rgba_for_gpu_upload, readback_frame_bytes, recipe_needs_blur,
        unpad_rgba_rows,
    },
    renderer::{
        WebPreviewError, copy_to_readback, encode_blit, encode_blur, encode_grade,
        is_software_webgpu_device, record_device_errors, write_push_constants_buffer,
    },
};
use crate::{
    gpu_compute_kernels::{BlurPushConstants, FilmSimUniforms},
    native_video_bridge::video_scratch::{
        resolve_video_frame_recipe_and_stock_cached, resolve_video_frame_reframe_cached,
    },
    pipeline::grading::extensions::resolve_stock_and_blended_lut,
    presets::{ActiveCustomLut, FilmStockId, resolve_recipe_active_lut},
    recipe::{FilmRecipe, SensorLogMode},
    video_pipeline::advance_recipe_grain_seed,
};

const HARDWARE_VIDEO_BACKEND_PREFIX: &str = "WebGPU Worker";
const SOFTWARE_ADAPTER_REJECT_REASON: &str =
    "software WebGPU adapter detected; use parallel CPU worker pool";
const DEFAULT_VIDEO_FPS_F32: f32 = 24.0;

#[derive(Default)]
struct MapAsyncState {
    result: Option<Result<(), String>>,
    waker: Option<Waker>,
}

struct MapAsyncFuture {
    state: Arc<Mutex<MapAsyncState>>,
}

impl Future for MapAsyncFuture {
    type Output = Result<(), String>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(res) = guard.result.take() {
            return Poll::Ready(res);
        }
        guard.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

struct MappedBufferGuard<'a> {
    buffer: &'a wgpu::Buffer,
}

impl Drop for MappedBufferGuard<'_> {
    fn drop(&mut self) {
        self.buffer.unmap();
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GpuVideoFrameMeta {
    width: u32,
    height: u32,
    stock_name: String,
    frame_index: u32,
    fps: f32,
    log_source_wire: String,
}

#[derive(Debug)]
struct VideoGpuTargets {
    width: u32,
    height: u32,
    input: wgpu::TextureView,
    graded: wgpu::TextureView,
    output8: wgpu::TextureView,
    blur: Option<BlurTargets>,
    staging: wgpu::Buffer,
    staging_bytes: u64,
    grade_group: wgpu::BindGroup,
    push_constant_group: wgpu::BindGroup,
    blit_group: wgpu::BindGroup,
}

impl VideoGpuTargets {
    fn new(
        device: &wgpu::Device,
        pipelines: &Pipelines,
        uniforms: &Uniforms,
        lut: &LutTexture,
        width: u32,
        height: u32,
    ) -> Self {
        use wgpu::TextureUsages as U;
        let dims = (width, height);
        let input = frame_texture(
            device,
            "video_export_input",
            dims,
            FRAME_FORMAT,
            U::COPY_DST | U::TEXTURE_BINDING,
        );
        let graded = frame_texture(
            device,
            "video_export_graded",
            dims,
            WORKING_FORMAT,
            U::STORAGE_BINDING | U::TEXTURE_BINDING,
        );
        let output8 = frame_texture(
            device,
            "video_export_output8",
            dims,
            FRAME_FORMAT,
            U::RENDER_ATTACHMENT | U::COPY_SRC,
        );
        let staging_bytes = readback_frame_bytes(width, height);
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("video_export_staging"),
            size: staging_bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let grade_group = pipelines.grade_group(
            device,
            GradeViews {
                input: &input,
                output: &graded,
                lut: &lut.view,
                blurred: &input,
                film_sim: &uniforms.film_sim,
                adv_color_words: &uniforms.adv_color.buffer,
            },
        );
        let push_constant_group = pipelines.uniform_group(device, &uniforms.push_constants);
        let blit_group = pipelines.blit_group(device, &graded, &input, &uniforms.identity_blit);
        Self {
            width,
            height,
            input,
            graded,
            output8,
            blur: None,
            staging,
            staging_bytes,
            grade_group,
            push_constant_group,
            blit_group,
        }
    }

    fn rebind_grade_group(
        &mut self,
        device: &wgpu::Device,
        pipelines: &Pipelines,
        uniforms: &Uniforms,
        lut: &LutTexture,
    ) {
        let blurred_view = self.blur.as_ref().map_or(&self.input, |b| &b.blurred);
        self.grade_group = pipelines.grade_group(
            device,
            GradeViews {
                input: &self.input,
                output: &self.graded,
                lut: &lut.view,
                blurred: blurred_view,
                film_sim: &uniforms.film_sim,
                adv_color_words: &uniforms.adv_color.buffer,
            },
        );
    }

    fn ensure_blur_targets(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pipelines: &Pipelines,
        uniforms: &Uniforms,
        lut: &LutTexture,
    ) {
        use wgpu::TextureUsages as U;
        if self.blur.is_some() {
            return;
        }
        let (bw, bh) = blur_dims(self.width, self.height);
        let working = U::STORAGE_BINDING | U::TEXTURE_BINDING;
        let blur_tmp = frame_texture(
            device,
            "video_export_blur_tmp",
            (bw, bh),
            WORKING_FORMAT,
            working,
        );
        let blurred = frame_texture(
            device,
            "video_export_blurred",
            (bw, bh),
            WORKING_FORMAT,
            working,
        );
        let horizontal = BlurPushConstants::horizontal(bw, bh);
        let vertical = BlurPushConstants::vertical(bw, bh);
        queue.write_buffer(
            &uniforms.blur_horizontal,
            0,
            bytemuck::bytes_of(&horizontal),
        );
        queue.write_buffer(&uniforms.blur_vertical, 0, bytemuck::bytes_of(&vertical));
        let horizontal_group = pipelines.blur_group(device, &self.input, &blur_tmp);
        let vertical_group = pipelines.blur_group(device, &blur_tmp, &blurred);
        self.blur = Some(BlurTargets {
            width: bw,
            height: bh,
            blurred,
            horizontal_group,
            vertical_group,
            horizontal_uniform_group: pipelines.uniform_group(device, &uniforms.blur_horizontal),
            vertical_uniform_group: pipelines.uniform_group(device, &uniforms.blur_vertical),
        });
        self.rebind_grade_group(device, pipelines, uniforms, lut);
    }
    fn destroy(&self) {
        self.input.texture().destroy();
        self.graded.texture().destroy();
        self.output8.texture().destroy();
        if let Some(ref blur) = self.blur {
            blur.blurred.texture().destroy();
        }
        self.staging.destroy();
    }
}

/// Headless hardware-WebGPU video frame grader usable inside dedicated browser Web Workers.
#[wasm_bindgen(js_name = WebVideoGpuGrader)]
#[derive(Debug)]
pub struct WebVideoGpuGrader {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_label: String,
    pipelines: Pipelines,
    uniforms: Uniforms,
    lut: LutTexture,
    lut_source: Option<ActiveCustomLut>,
    targets: Option<VideoGpuTargets>,
    device_error: Arc<Mutex<Option<String>>>,
}

#[wasm_bindgen(js_class = WebVideoGpuGrader)]
impl WebVideoGpuGrader {
    /// Opens a headless hardware WebGPU device inside the active browser window or worker.
    ///
    /// # Errors
    ///
    /// Rejects when WebGPU is absent, only a software/SwiftShader fallback adapter exists, or
    /// pipeline compilation fails.
    pub async fn create() -> Result<WebVideoGpuGrader, JsError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|err| JsError::new(&WebPreviewError::Adapter(err.to_string()).to_string()))?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("filmic_video_export_worker"),
                ..wgpu::DeviceDescriptor::default()
            })
            .await
            .map_err(|err| JsError::new(&WebPreviewError::Device(err.to_string()).to_string()))?;
        if is_software_webgpu_device(&adapter, &device) {
            return Err(JsError::new(SOFTWARE_ADAPTER_REJECT_REASON));
        }
        let info = adapter.get_info();
        let adapter_label = if info.name.is_empty() {
            HARDWARE_VIDEO_BACKEND_PREFIX.to_owned()
        } else {
            format!("{HARDWARE_VIDEO_BACKEND_PREFIX} ({})", info.name)
        };
        let device_error = record_device_errors(&device);
        let default_recipe = FilmRecipe::default().for_rgb_input();
        let first_key = GradePipelineKey::for_recipe(&default_recipe, false);
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipelines = Pipelines::new(&device, FRAME_FORMAT, first_key)
            .map_err(|err| JsError::new(&WebPreviewError::Pipeline(err).to_string()))?;
        let lut = LutTexture::new(&device);
        let uniforms = Uniforms::new(&device, &queue);
        if let Some(err) = scope.pop().await {
            return Err(JsError::new(
                &WebPreviewError::Pipeline(err.to_string()).to_string(),
            ));
        }
        Ok(Self {
            device,
            queue,
            adapter_label,
            pipelines,
            uniforms,
            lut,
            lut_source: None,
            targets: None,
            device_error,
        })
    }

    /// Human-readable hardware GPU backend description for telemetry/diagnostics.
    #[wasm_bindgen(getter, js_name = backendName)]
    #[must_use]
    pub fn backend_name(&self) -> String {
        self.adapter_label.clone()
    }

    /// Grades one tightly-packed `RGBA8` video frame on hardware WebGPU and returns tightly-packed
    /// opaque `RGBA8` pixels read back via `GPUBuffer.mapAsync`.
    ///
    /// `meta_json` deserializes `{width, height, stockName, frameIndex, fps, logSourceWire}`.
    ///
    /// # Errors
    ///
    /// Rejects on malformed JSON, invalid dimensions/buffer length, unsupported Log wire names,
    /// WebGPU validation or device loss errors, or failed staging-buffer mapping.
    #[wasm_bindgen(js_name = gradeFrame)]
    pub async fn grade_frame(
        &mut self,
        rgba: &[u8],
        meta_json: &str,
        recipe_json: &str,
    ) -> Result<js_sys::Uint8Array, JsError> {
        self.raise_device_error()?;
        let meta: GpuVideoFrameMeta = serde_json::from_str(meta_json)
            .map_err(|err| JsError::new(&format!("invalid GPU video frame metadata: {err}")))?;
        let (staging_buf, staging_bytes) = self.submit_frame(rgba, &meta, recipe_json)?;

        let map_state = Arc::new(Mutex::new(MapAsyncState::default()));
        let map_state_cb = Arc::clone(&map_state);
        staging_buf.map_async(wgpu::MapMode::Read, 0..staging_bytes, move |result| {
            let waker = {
                let mut guard = map_state_cb.lock().unwrap_or_else(PoisonError::into_inner);
                guard.result = Some(result.map_err(|err| err.to_string()));
                guard.waker.take()
            };
            if let Some(w) = waker {
                w.wake();
            }
        });
        MapAsyncFuture { state: map_state }
            .await
            .map_err(|err| JsError::new(&format!("WebVideoGpuGrader mapAsync failed: {err}")))?;

        let pitch = padded_bytes_per_row(meta.width);
        let unpacked = {
            let _unmap_guard = MappedBufferGuard {
                buffer: &staging_buf,
            };
            let mapped = staging_buf
                .get_mapped_range(0..staging_bytes)
                .map_err(|err| JsError::new(&err.to_string()))?;
            unpad_rgba_rows(&mapped, meta.width, meta.height, pitch)
        };
        self.raise_device_error()?;
        let pixels = unpacked.map_err(|err| JsError::new(&err))?;
        Ok(js_sys::Uint8Array::from(pixels.as_slice()))
    }
}

impl WebVideoGpuGrader {
    fn submit_frame(
        &mut self,
        rgba: &[u8],
        meta: &GpuVideoFrameMeta,
        recipe_json: &str,
    ) -> Result<(wgpu::Buffer, u64), JsError> {
        let trimmed_stock = meta.stock_name.trim();
        let stock_opt = (!trimmed_stock.is_empty()).then_some(trimmed_stock);
        let frame_idx_u64 = u64::from(meta.frame_index);
        let (raw_recipe, requested_stock) =
            resolve_video_frame_recipe_and_stock_cached(recipe_json, stock_opt, frame_idx_u64);
        let reframe = resolve_video_frame_reframe_cached(recipe_json, stock_opt, frame_idx_u64);
        let upload_rgba = prepare_video_rgba_for_gpu_upload(
            rgba,
            meta.width,
            meta.height,
            reframe,
            &meta.log_source_wire,
        )
        .map_err(|err| JsError::new(&err))?;

        let mut frame_recipe = raw_recipe
            .for_rgb_input()
            .without_preview_overlays()
            .without_range_isolation_preview();
        frame_recipe.sanitize();
        frame_recipe.log_mode = SensorLogMode::LinearScene;
        frame_recipe.denoise_luma = 0.0;
        frame_recipe.denoise_chroma = 0.0;
        advance_recipe_grain_seed(&mut frame_recipe, frame_idx_u64);
        let (resolved_stock, _blended_lut) =
            resolve_stock_and_blended_lut(&mut frame_recipe, requested_stock, None);

        let dims = (meta.width, meta.height);
        self.ensure_targets(meta.width, meta.height);
        self.refresh_lut(&frame_recipe, resolved_stock)?;
        self.upload_recipe_uniforms(&frame_recipe, dims, resolved_stock);
        self.dispatch_and_submit(&upload_rgba, meta, &frame_recipe)
    }

    fn upload_recipe_uniforms(
        &mut self,
        frame_recipe: &FilmRecipe,
        dims: (u32, u32),
        resolved_stock: Option<FilmStockId>,
    ) {
        let film_sim =
            FilmSimUniforms::for_live_preview_surface(frame_recipe, dims, resolved_stock);
        self.queue
            .write_buffer(&self.uniforms.film_sim, 0, bytemuck::bytes_of(&film_sim));
        let adv_grew =
            self.uniforms
                .adv_color
                .write_recipe(&self.device, &self.queue, frame_recipe);
        if adv_grew && let Some(targets) = self.targets.as_mut() {
            targets.rebind_grade_group(&self.device, &self.pipelines, &self.uniforms, &self.lut);
        }
    }

    fn dispatch_and_submit(
        &mut self,
        upload_rgba: &[u8],
        meta: &GpuVideoFrameMeta,
        frame_recipe: &FilmRecipe,
    ) -> Result<(wgpu::Buffer, u64), JsError> {
        let dims = (meta.width, meta.height);
        let lut_enabled = self.lut_source.is_some();
        let key = GradePipelineKey::for_recipe(frame_recipe, lut_enabled);
        let grade_pipeline = self
            .pipelines
            .grade_pipeline(&self.device, key)
            .map_err(|err| JsError::new(&WebPreviewError::Pipeline(err).to_string()))?
            .clone();
        let needs_blur = recipe_needs_blur(frame_recipe);
        let safe_fps = if meta.fps.is_finite() && meta.fps > 0.0 {
            meta.fps
        } else {
            DEFAULT_VIDEO_FPS_F32
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "video export frame indices fit safely in f32 grain phase precision"
        )]
        let time_s = (meta.frame_index as f32) / safe_fps;

        let targets = self
            .targets
            .as_mut()
            .ok_or_else(|| JsError::new("video GPU targets uninitialized"))?;
        if needs_blur {
            targets.ensure_blur_targets(
                &self.device,
                &self.queue,
                &self.pipelines,
                &self.uniforms,
                &self.lut,
            );
        }
        let bytes_per_row = meta
            .width
            .checked_mul(RGBA8_BYTES_PER_PIXEL)
            .ok_or_else(|| JsError::new("video RGBA row stride overflow"))?;
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: targets.input.texture(),
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            upload_rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(meta.height),
            },
            wgpu::Extent3d {
                width: meta.width,
                height: meta.height,
                depth_or_array_layers: 1,
            },
        );
        write_push_constants_buffer(
            &self.queue,
            &self.uniforms.push_constants,
            dims,
            frame_recipe,
            time_s,
            lut_enabled,
        );
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("video_export_frame"),
            });
        if needs_blur && let Some(blur_targets) = &targets.blur {
            encode_blur(&mut encoder, &self.pipelines, blur_targets);
        }
        encode_grade(
            &mut encoder,
            &grade_pipeline,
            &targets.grade_group,
            &targets.push_constant_group,
            dims,
        );
        encode_blit(
            &mut encoder,
            &self.pipelines.blit_frame,
            &targets.blit_group,
            &targets.output8,
        );
        copy_to_readback(
            &mut encoder,
            &targets.staging,
            ReadbackExtent::new(meta.width, meta.height),
            &targets.output8,
            0,
        );
        self.queue.submit([encoder.finish()]);
        Ok((targets.staging.clone(), targets.staging_bytes))
    }

    fn raise_device_error(&self) -> Result<(), JsError> {
        let slot = self
            .device_error
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        slot.as_ref().map_or(Ok(()), |err| Err(JsError::new(err)))
    }

    fn ensure_targets(&mut self, width: u32, height: u32) {
        if self
            .targets
            .as_ref()
            .is_some_and(|t| t.width == width && t.height == height)
        {
            return;
        }
        if let Some(previous) = self.targets.take() {
            previous.destroy();
        }
        self.targets = Some(VideoGpuTargets::new(
            &self.device,
            &self.pipelines,
            &self.uniforms,
            &self.lut,
            width,
            height,
        ));
    }

    fn refresh_lut(
        &mut self,
        recipe: &FilmRecipe,
        stock: Option<FilmStockId>,
    ) -> Result<(), JsError> {
        let current = resolve_recipe_active_lut(recipe, stock);
        let changed = match (&current, &self.lut_source) {
            (Some(next), Some(previous)) => {
                !Arc::ptr_eq(&next.floats, &previous.floats)
                    || next.dimension != previous.dimension
                    || next.color_space != previous.color_space
            }
            (None, None) => false,
            _ => true,
        };
        if changed {
            if let Some(lut) = &current {
                let floats_33 = lut.floats_33();
                self.lut
                    .upload(&self.queue, &floats_33)
                    .map_err(|err| JsError::new(&WebPreviewError::Pipeline(err).to_string()))?;
            }
            self.lut_source = current;
        }
        Ok(())
    }
}

impl Drop for WebVideoGpuGrader {
    fn drop(&mut self) {
        if let Some(targets) = self.targets.take() {
            targets.destroy();
        }
        self.device.destroy();
    }
}
