//! `#[wasm_bindgen]` WebGPU viewfinder renderer (`wasm32` only).
//!
//! Dart drives [`WebPreviewRenderer::render_video`] from `HTMLVideoElement.requestVideoFrameCallback`
//! so each new camera frame is uploaded directly and graded at most once, returning as soon as
//! the GPU work is submitted. While [`MAX_FRAMES_IN_FLIGHT`] frames are still on the GPU, new
//! frames are dropped instead of queued. Scope frames arrive later through `mapAsync` and are
//! collected with [`WebPreviewRenderer::take_readback`].

use std::sync::{Arc, Mutex, PoisonError};

use wasm_bindgen::{Clamped, JsCast, prelude::*};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlVideoElement, ImageData};

pub use super::readback::{
    WebPreviewReadback, wasm_compute_scaled_dimensions, wasm_pack_rgba8_to_rgb8,
};
use super::{
    gpu::{
        BlurTargets, FRAME_FORMAT, FrameTargets, LutTexture, Pipelines, ReadbackTargets, Uniforms,
    },
    plan::{
        BLUR_WORKGROUP_SIZE, CANVAS_2D_CONTEXT_ID, FULLSCREEN_TRIANGLE_VERTICES, FrameBudget,
        GRADE_WORKGROUP_HEIGHT, GRADE_WORKGROUP_WIDTH, GradePipelineKey, MAX_FRAMES_IN_FLIGHT,
        ReadbackExtent, ReadbackKind, ViewfinderBlitParams, is_software_adapter_architecture,
        padded_bytes_per_row, plan_readback, present_dims, readback_dims, readback_frame_bytes,
        recipe_has_preview_overlays, recipe_needs_blur, workgroup_count,
    },
    readback::{PendingReadback, ReadbackStatus},
};
use crate::{
    constants::Stopwatch,
    gpu_compute_kernels::{FilmSimUniforms, create_push_constants},
    pipeline::grading::extensions::resolve_stock_and_blended_lut,
    presets::{ActiveCustomLut, FilmStockId, resolve_recipe_active_lut},
    recipe::FilmRecipe,
};

/// Backend label reported to the viewfinder diagnostics.
const BACKEND_LABEL: &str = "WebGPU";
/// Minimum `HTMLMediaElement.readyState` (`HAVE_CURRENT_DATA`) required before sampling `<video>`.
const HTML_VIDEO_HAVE_CURRENT_DATA: u16 = 2;
/// Bytes per tightly packed `RGBA8` camera pixel uploaded via `queue.write_texture`.
const RGBA_BYTES_PER_PIXEL: u32 = 4;

/// Camera pixel source uploaded into the WebGPU input texture.
enum CameraFrameSource<'a> {
    External(wgpu::ExternalImageSource),
    Rgba(&'a [u8]),
}

/// Failures surfaced to Dart as a rejected call (never silently degraded to the CPU).
#[derive(Debug, thiserror::Error)]
pub(super) enum WebPreviewError {
    #[error("WebGPU canvas surface unavailable: {0}")]
    Surface(String),
    #[error("no WebGPU adapter: {0}")]
    Adapter(String),
    #[error("WebGPU device request failed: {0}")]
    Device(String),
    #[error("WebGPU canvas exposes no non-sRGB surface format")]
    SurfaceFormat,
    #[error("WebGPU pipeline setup failed: {0}")]
    Pipeline(String),
    #[error("WebGPU device error: {0}")]
    DeviceLost(String),
    #[error("viewfinder recipe JSON is invalid: {0}")]
    Recipe(String),
    #[error("unknown film stock '{0}'")]
    UnknownStock(String),
    #[error("camera frame has no decoded pixels yet")]
    NoCameraFrame,
    #[error("WebGPU canvas surface error: {0}")]
    SurfaceTexture(String),
    #[error("scope readback failed: {0}")]
    Readback(String),
}

/// How the WebGPU-rendered viewfinder frame is presented to the DOM `<canvas>`.
#[derive(Debug)]
enum CanvasPresenter {
    /// Direct zero-copy WebGPU `<canvas>` swapchain (`GPUCanvasContext`).
    Surface {
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
    },
    /// Offscreen WebGPU render target + `CanvasRenderingContext2d` presentation for
    /// software/SwiftShader WebGPU adapters where Chromium's Linux `SharedImageFactory`
    /// lacks `WebgpuSwapChainTexture` backing. All WGSL compute and render passes
    /// still execute 100% on the `wgpu::Device`.
    Offscreen2d(CanvasRenderingContext2d),
}

impl CanvasPresenter {
    const fn surface_format(&self) -> wgpu::TextureFormat {
        match self {
            Self::Surface { config, .. } => config.format,
            Self::Offscreen2d(_) => FRAME_FORMAT,
        }
    }
}

/// Live viewfinder graded on the GPU straight into a `<canvas>`.
#[wasm_bindgen]
#[derive(Debug)]
pub struct WebPreviewRenderer {
    canvas: HtmlCanvasElement,
    presenter: CanvasPresenter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    backend_name: String,
    pipelines: Pipelines,
    uniforms: Uniforms,
    lut: LutTexture,
    targets: Option<FrameTargets>,
    live_recipe: FilmRecipe,
    readback_recipe: FilmRecipe,
    stock: Option<FilmStockId>,
    lut_source: Option<ActiveCustomLut>,
    frame_index: u64,
    frame_budget: FrameBudget,
    readback_status: Arc<Mutex<ReadbackStatus>>,
    pending_readback: Option<PendingReadback>,
    device_error: Arc<Mutex<Option<String>>>,
    last_submit_ms: f32,
    on_screen: bool,
}

pub(super) fn is_software_webgpu_device(adapter: &wgpu::Adapter, device: &wgpu::Device) -> bool {
    if adapter.get_info().device_type == wgpu::DeviceType::Cpu {
        return true;
    }
    device.as_webgpu().is_some_and(|gpu_device| {
        let info = gpu_device.adapter_info();
        info.is_fallback_adapter() || is_software_adapter_architecture(&info.architecture())
    })
}

async fn request_gpu(
    canvas: &HtmlCanvasElement,
) -> Result<(CanvasPresenter, wgpu::Adapter, wgpu::Device, wgpu::Queue), WebPreviewError> {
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
        .map_err(|err| WebPreviewError::Adapter(err.to_string()))?;
    // Native wgpu backends (Vulkan/DX12) support `wgpu::Features::PIPELINE_CACHE` (`wgpu::PipelineCache`),
    // whereas browser `wasm32` WebGPU is gated because the W3C WebGPU specification does not yet
    // expose `GPUPipelineCache`.
    let required_features = if cfg!(not(target_arch = "wasm32"))
        && adapter.features().contains(wgpu::Features::PIPELINE_CACHE)
    {
        wgpu::Features::PIPELINE_CACHE
    } else {
        wgpu::Features::empty()
    };
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("filmic_viewfinder"),
            required_features,
            ..wgpu::DeviceDescriptor::default()
        })
        .await
        .map_err(|err| WebPreviewError::Device(err.to_string()))?;
    let presenter = if is_software_webgpu_device(&adapter, &device) {
        let ctx_val = canvas
            .get_context(CANVAS_2D_CONTEXT_ID)
            .map_err(|err| WebPreviewError::Surface(format!("{err:?}")))?
            .ok_or_else(|| WebPreviewError::Surface("2d context unavailable".to_string()))?;
        let ctx2d = ctx_val
            .dyn_into::<CanvasRenderingContext2d>()
            .map_err(|err| WebPreviewError::Surface(format!("{err:?}")))?;
        CanvasPresenter::Offscreen2d(ctx2d)
    } else {
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(|err| WebPreviewError::Surface(err.to_string()))?;
        let config = surface_config(&surface, &adapter, canvas)?;
        surface.configure(&device, &config);
        CanvasPresenter::Surface { surface, config }
    };
    Ok((presenter, adapter, device, queue))
}

fn surface_config(
    surface: &wgpu::Surface<'static>,
    adapter: &wgpu::Adapter,
    canvas: &HtmlCanvasElement,
) -> Result<wgpu::SurfaceConfiguration, WebPreviewError> {
    let caps = surface.get_capabilities(adapter);
    // The grade already writes display-encoded values, so an sRGB view would encode twice.
    let format = caps
        .formats
        .iter()
        .copied()
        .find(|format| !format.is_srgb())
        .ok_or(WebPreviewError::SurfaceFormat)?;
    let mut config = surface
        .get_default_config(adapter, canvas.width().max(1), canvas.height().max(1))
        .ok_or(WebPreviewError::SurfaceFormat)?;
    config.format = format;
    config.present_mode = wgpu::PresentMode::Fifo;
    config.desired_maximum_frame_latency = MAX_FRAMES_IN_FLIGHT;
    if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
        config.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
    }
    Ok(config)
}

/// Keeps the first error so the next [`WebPreviewRenderer::render`] rejects with it.
fn keep_first_error(sink: &Mutex<Option<String>>, error: String) {
    let mut slot = sink.lock().unwrap_or_else(PoisonError::into_inner);
    if slot.is_none() {
        *slot = Some(error);
    }
}

/// Routes uncaptured validation errors and device loss (GPU reset, driver crash, the browser
/// reclaiming the context) into one slot that [`WebPreviewRenderer::render`] surfaces to Dart.
pub(super) fn record_device_errors(device: &wgpu::Device) -> Arc<Mutex<Option<String>>> {
    let device_error: Arc<Mutex<Option<String>>> = Arc::default();
    let uncaptured = Arc::clone(&device_error);
    device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
        log::error!("WebGPU viewfinder error: {error}");
        keep_first_error(&uncaptured, error.to_string());
    }));
    let lost = Arc::clone(&device_error);
    device.set_device_lost_callback(move |reason, message| {
        log::warn!("WebGPU viewfinder device lost ({reason:?}): {message}");
        keep_first_error(&lost, format!("device lost ({reason:?}): {message}"));
    });
    device_error
}

#[wasm_bindgen]
impl WebPreviewRenderer {
    /// Opens a WebGPU device that presents to `canvas` and compiles the viewfinder pipelines.
    ///
    /// # Errors
    ///
    /// Rejects when WebGPU, the canvas surface or a pipeline is unavailable, including WGSL the
    /// browser's compiler rejects.
    pub async fn create(canvas: HtmlCanvasElement) -> Result<WebPreviewRenderer, JsError> {
        let (presenter, adapter, device, queue) = request_gpu(&canvas).await?;
        let device_error = record_device_errors(&device);

        let live_recipe = FilmRecipe::default().for_rgb_input();
        let first_key = GradePipelineKey::for_recipe(&live_recipe, false);
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let built = Pipelines::new(&device, presenter.surface_format(), first_key);
        let lut = LutTexture::new(&device);
        let uniforms = Uniforms::new(&device, &queue);
        let initial_dims = (canvas.width().max(1), canvas.height().max(1));
        let initial_film_sim =
            FilmSimUniforms::for_live_preview_surface(&live_recipe, initial_dims, None);
        queue.write_buffer(&uniforms.film_sim, 0, bytemuck::bytes_of(&initial_film_sim));
        let validation = scope.pop().await;
        let pipelines = built.map_err(WebPreviewError::Pipeline)?;
        if let Some(error) = validation {
            return Err(WebPreviewError::Pipeline(error.to_string()).into());
        }

        let adapter_name = adapter.get_info().name;
        Ok(Self {
            backend_name: format!("{BACKEND_LABEL} {adapter_name}").trim().to_string(),
            readback_recipe: live_recipe.without_preview_overlays(),
            live_recipe,
            canvas,
            presenter,
            device,
            queue,
            pipelines,
            uniforms,
            lut,
            targets: None,
            stock: None,
            lut_source: None,
            frame_index: 0,
            frame_budget: FrameBudget::default(),
            readback_status: Arc::new(Mutex::new(ReadbackStatus::Idle)),
            pending_readback: None,
            device_error,
            last_submit_ms: 0.0,
            on_screen: true,
        })
    }

    /// Adapter label shown in the viewfinder diagnostics.
    #[wasm_bindgen(getter, js_name = backendName)]
    #[must_use]
    pub fn backend_name(&self) -> String {
        self.backend_name.clone()
    }

    /// CPU milliseconds the last [`Self::render`] spent encoding and submitting.
    #[wasm_bindgen(getter, js_name = lastSubmitMs)]
    #[must_use]
    pub fn last_submit_ms(&self) -> f32 {
        self.last_submit_ms
    }

    /// Whether the renderer is running on a software WebGPU adapter presented via a 2D canvas
    /// (where `copyExternalImageToTexture(HTMLVideoElement)` can throw `OperationError` and
    /// callers should upload tightly packed RGBA via [`Self::render_rgba`]).
    #[wasm_bindgen(getter, js_name = usesOffscreen2d)]
    #[must_use]
    pub fn uses_offscreen_2d(&self) -> bool {
        matches!(self.presenter, CanvasPresenter::Offscreen2d(_))
    }

    /// Whether the viewfinder is visible and the GPU has room for another frame; callers skip
    /// decoding the camera frame while this is `false`.
    #[wasm_bindgen(getter, js_name = canAcceptFrame)]
    #[must_use]
    pub fn can_accept_frame(&self) -> bool {
        let offscreen_busy = matches!(self.presenter, CanvasPresenter::Offscreen2d(_))
            && self.readback_status() == ReadbackStatus::InFlight;
        self.on_screen && self.frame_budget.has_room() && !offscreen_busy
    }

    /// Applies a `.filmic` recipe JSON and the active film stock name (for its 3D LUT).
    ///
    /// # Errors
    ///
    /// Rejects invalid JSON or an unknown stock name.
    #[wasm_bindgen(js_name = setRecipe)]
    pub fn set_recipe(
        &mut self,
        recipe_json: &str,
        stock_name: Option<String>,
    ) -> Result<(), JsError> {
        let mut recipe = FilmRecipe::from_json(recipe_json)
            .map_err(|err| WebPreviewError::Recipe(err.to_string()))?;
        recipe.sanitize();
        let requested_stock = match stock_name {
            Some(name) => {
                Some(FilmStockId::from_name(&name).ok_or(WebPreviewError::UnknownStock(name))?)
            }
            None => None,
        };
        let mut rgb = recipe.for_rgb_input();
        let (resolved_stock, _resolved_lut) =
            resolve_stock_and_blended_lut(&mut rgb, requested_stock, None);
        self.stock = resolved_stock;
        self.live_recipe = rgb.for_live_preview();
        self.readback_recipe = rgb
            .without_preview_overlays()
            .without_range_isolation_preview();
        let dims = self.targets.as_ref().map_or(
            (self.canvas.width().max(1), self.canvas.height().max(1)),
            |targets| (targets.width, targets.height),
        );
        self.write_film_sim_uniforms(dims);
        self.sync_advanced_color_buffers();
        Ok(())
    }

    /// Sets the selfie mirror, A/B split curtain (`None` = off), crop zoom, and visibility.
    #[wasm_bindgen(js_name = setView)]
    pub fn set_view(
        &mut self,
        mirror: bool,
        split_ratio: Option<f32>,
        crop_scale: f32,
        on_screen: Option<bool>,
    ) {
        self.on_screen = on_screen.unwrap_or(true);
        let params = ViewfinderBlitParams::new(mirror, split_ratio, crop_scale);
        self.queue
            .write_buffer(&self.uniforms.blit, 0, bytemuck::bytes_of(&params));
    }

    /// Grades a live browser `HTMLVideoElement` directly via `copyExternalImageToTexture` without
    /// allocating an intermediate bitmap per frame.
    ///
    /// # Errors
    ///
    /// Rejects after a WebGPU device error or loss, or when video metadata has zero dimensions.
    #[wasm_bindgen(js_name = renderVideo)]
    pub fn render_video(&mut self, video: &HtmlVideoElement, time_s: f32) -> Result<(), JsError> {
        if video.ready_state() < HTML_VIDEO_HAVE_CURRENT_DATA {
            return Ok(());
        }
        let dims = (video.video_width(), video.video_height());
        self.render_frame_source(
            CameraFrameSource::External(wgpu::ExternalImageSource::HTMLVideoElement(video.clone())),
            dims,
            time_s,
        )
    }

    /// Grades a tightly packed `RGBA8` frame via `queue.write_texture`, avoiding
    /// `copyExternalImageToTexture(HTMLVideoElement)` on software/SwiftShader WebGPU adapters or
    /// browsers where direct video external-image upload raises `OperationError`.
    ///
    /// # Errors
    ///
    /// Rejects after a WebGPU device error or loss, or when `rgba.len() != width * height * 4`.
    #[wasm_bindgen(js_name = renderRgba)]
    pub fn render_rgba(
        &mut self,
        rgba: &[u8],
        width: u32,
        height: u32,
        time_s: f32,
    ) -> Result<(), JsError> {
        let (Ok(width_usize), Ok(height_usize)) = (usize::try_from(width), usize::try_from(height))
        else {
            return Err(WebPreviewError::NoCameraFrame.into());
        };
        let expected_bytes = width_usize
            .checked_mul(height_usize)
            .and_then(|px| px.checked_mul(RGBA_BYTES_PER_PIXEL as usize));
        if width == 0 || height == 0 || expected_bytes != Some(rgba.len()) {
            return Err(WebPreviewError::NoCameraFrame.into());
        }
        self.render_frame_source(CameraFrameSource::Rgba(rgba), (width, height), time_s)
    }

    fn render_frame_source(
        &mut self,
        source: CameraFrameSource<'_>,
        dims: (u32, u32),
        time_s: f32,
    ) -> Result<(), JsError> {
        let safe_time_s = if time_s.is_finite() && time_s >= 0.0 {
            time_s
        } else {
            0.0
        };
        let stopwatch = Stopwatch::start();
        self.raise_device_error()?;
        if !self.on_screen {
            return Ok(());
        }
        let Some(slot) = self.frame_budget.try_reserve() else {
            log::debug!("WebGPU viewfinder dropped a camera frame: GPU still busy");
            return Ok(());
        };
        if dims.0 == 0 || dims.1 == 0 {
            return Err(WebPreviewError::NoCameraFrame.into());
        }
        self.ensure_targets(dims);
        self.refresh_lut(dims)?;
        let surface_texture = match &self.presenter {
            CanvasPresenter::Surface { .. } => {
                let Some(tex) = self.acquire_surface_texture()? else {
                    return Ok(());
                };
                Some(tex)
            }
            CanvasPresenter::Offscreen2d(_) => None,
        };
        let offscreen_2d = matches!(self.presenter, CanvasPresenter::Offscreen2d(_));
        if self.readback_status() == ReadbackStatus::Mapped
            && self
                .pending_readback
                .as_ref()
                .is_some_and(|pending| !pending.kind.includes_scopes())
        {
            self.take_readback()?;
        }
        let readback_kind = if self.readback_status() == ReadbackStatus::Idle {
            plan_readback(self.frame_index, offscreen_2d)
        } else {
            None
        };
        let encoder = self.encode_frame(
            source,
            dims,
            safe_time_s,
            surface_texture.as_ref(),
            readback_kind,
        )?;
        self.queue.submit([encoder.finish()]);
        self.queue.on_submitted_work_done(move || drop(slot));
        if let Some(tex) = surface_texture {
            self.queue.present(tex);
        }
        if let Some(kind) = readback_kind {
            self.start_readback(kind)?;
        }
        self.frame_index = self.frame_index.wrapping_add(1);
        self.last_submit_ms = stopwatch.elapsed_ms();
        Ok(())
    }

    /// Returns the latest scope frames once their `mapAsync` resolved (`undefined` otherwise).
    ///
    /// # Errors
    ///
    /// Rejects when the readback mapping failed.
    #[wasm_bindgen(js_name = takeReadback)]
    pub fn take_readback(&mut self) -> Result<Option<WebPreviewReadback>, JsError> {
        // A lost device also rejects every pending map; report the root cause instead.
        self.raise_device_error()?;
        match self.readback_status() {
            ReadbackStatus::Idle | ReadbackStatus::InFlight => Ok(None),
            ReadbackStatus::Failed(reason) => {
                self.set_readback_status(ReadbackStatus::Idle);
                self.pending_readback = None;
                Err(WebPreviewError::Readback(format!("mapAsync was rejected: {reason}")).into())
            }
            ReadbackStatus::Mapped => {
                self.set_readback_status(ReadbackStatus::Idle);
                let pending = self.pending_readback.take().ok_or_else(|| {
                    WebPreviewError::Readback("mapped buffer is missing".to_string())
                })?;
                let (readback, present) = pending.read()?;
                if let (CanvasPresenter::Offscreen2d(ctx2d), Some((width, height, present_rgba))) =
                    (&self.presenter, present)
                {
                    let image_data = ImageData::new_with_u8_clamped_array_and_sh(
                        Clamped(present_rgba.as_slice()),
                        width,
                        height,
                    )
                    .map_err(|err| WebPreviewError::Surface(format!("{err:?}")))?;
                    ctx2d
                        .put_image_data(&image_data, 0.0, 0.0)
                        .map_err(|err| WebPreviewError::Surface(format!("{err:?}")))?;
                }
                Ok(readback)
            }
        }
    }
}

impl WebPreviewRenderer {
    fn readback_status(&self) -> ReadbackStatus {
        self.readback_status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set_readback_status(&self, status: ReadbackStatus) {
        *self
            .readback_status
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = status;
    }

    fn raise_device_error(&self) -> Result<(), WebPreviewError> {
        let slot = self
            .device_error
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        slot.as_ref().map_or(Ok(()), |error| {
            Err(WebPreviewError::DeviceLost(error.clone()))
        })
    }

    fn ensure_targets(&mut self, (width, height): (u32, u32)) {
        if self
            .targets
            .as_ref()
            .is_some_and(|targets| targets.width == width && targets.height == height)
        {
            return;
        }
        let offscreen_2d = matches!(self.presenter, CanvasPresenter::Offscreen2d(_));
        match &mut self.presenter {
            CanvasPresenter::Surface { surface, config } => {
                self.canvas.set_width(width);
                self.canvas.set_height(height);
                config.width = width;
                config.height = height;
                surface.configure(&self.device, config);
            }
            CanvasPresenter::Offscreen2d(_) => {
                let (pw, ph) = present_dims(width, height);
                self.canvas.set_width(pw);
                self.canvas.set_height(ph);
            }
        }
        self.write_film_sim_uniforms((width, height));
        self.targets = Some(FrameTargets::new(
            &self.device,
            &self.pipelines,
            &self.uniforms,
            &self.lut,
            ReadbackExtent::new(width, height),
            offscreen_2d,
        ));
    }

    fn write_film_sim_uniforms(&self, dims: (u32, u32)) {
        let film_sim =
            FilmSimUniforms::for_live_preview_surface(&self.live_recipe, dims, self.stock);
        self.queue
            .write_buffer(&self.uniforms.film_sim, 0, bytemuck::bytes_of(&film_sim));
        let rb_dims = readback_dims(dims.0, dims.1);
        let rb_sim =
            FilmSimUniforms::for_live_preview_surface(&self.readback_recipe, rb_dims, self.stock);
        self.queue.write_buffer(
            &self.uniforms.readback_film_sim,
            0,
            bytemuck::bytes_of(&rb_sim),
        );
    }

    fn sync_advanced_color_buffers(&mut self) {
        let live_grew =
            self.uniforms
                .adv_color
                .write_recipe(&self.device, &self.queue, &self.live_recipe);
        let rb_grew = self.uniforms.readback_adv_color.write_recipe(
            &self.device,
            &self.queue,
            &self.readback_recipe,
        );
        if (live_grew || rb_grew)
            && let Some(targets) = self.targets.as_mut()
        {
            targets.rebind_grade_groups(&self.device, &self.pipelines, &self.uniforms, &self.lut);
        }
    }

    fn refresh_lut(&mut self, dims: (u32, u32)) -> Result<(), WebPreviewError> {
        let current = resolve_recipe_active_lut(&self.live_recipe, self.stock);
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
                    .map_err(WebPreviewError::Pipeline)?;
            }
            self.lut_source = current;
            self.write_film_sim_uniforms(dims);
        }
        Ok(())
    }

    fn acquire_surface_texture(&mut self) -> Result<Option<wgpu::SurfaceTexture>, WebPreviewError> {
        let CanvasPresenter::Surface { surface, config } = &self.presenter else {
            return Ok(None);
        };
        match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => Ok(Some(texture)),
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                Ok(None)
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                log::warn!("WebGPU viewfinder surface outdated; reconfiguring");
                surface.configure(&self.device, config);
                Ok(None)
            }
            wgpu::CurrentSurfaceTexture::Validation => Err(WebPreviewError::SurfaceTexture(
                "getCurrentTexture raised a validation error".to_string(),
            )),
        }
    }

    fn encode_frame(
        &mut self,
        source: CameraFrameSource<'_>,
        (width, height): (u32, u32),
        time_s: f32,
        surface_texture: Option<&wgpu::SurfaceTexture>,
        readback_kind: Option<ReadbackKind>,
    ) -> Result<wgpu::CommandEncoder, WebPreviewError> {
        let lut_enabled = self.lut_source.is_some();
        let key = GradePipelineKey::for_recipe(&self.live_recipe, lut_enabled);
        let grade = self
            .pipelines
            .grade_pipeline(&self.device, key)
            .map_err(WebPreviewError::Pipeline)?
            .clone();
        let needs_blur = recipe_needs_blur(&self.live_recipe);
        let has_preview_overlays = recipe_has_preview_overlays(&self.live_recipe);
        let targets = self
            .targets
            .as_mut()
            .ok_or(WebPreviewError::NoCameraFrame)?;
        if needs_blur {
            targets.ensure_blur_targets(
                &self.device,
                &self.queue,
                &self.pipelines,
                &self.uniforms,
                &self.lut,
            );
        }
        upload_camera_frame(&self.queue, &targets.input, source, (width, height));
        write_push_constants_buffer(
            &self.queue,
            &self.uniforms.push_constants,
            (width, height),
            &self.live_recipe,
            time_s,
            lut_enabled,
        );
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("viewfinder_frame"),
            });
        if needs_blur && let Some(blur_targets) = &targets.blur {
            encode_blur(&mut encoder, &self.pipelines, blur_targets);
        }
        encode_grade(
            &mut encoder,
            &grade,
            &targets.grade_group,
            &targets.push_constant_group,
            (width, height),
        );
        if let Some(surface_texture) = surface_texture {
            let surface_view = surface_texture
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            encode_blit(
                &mut encoder,
                &self.pipelines.blit_surface,
                &targets.blit_group,
                &surface_view,
            );
        }
        if let Some(kind) = readback_kind {
            let readback = &targets.readback;
            if kind.includes_scopes() && has_preview_overlays {
                write_push_constants_buffer(
                    &self.queue,
                    &self.uniforms.readback_push_constants,
                    (readback.width, readback.height),
                    &self.readback_recipe,
                    time_s,
                    lut_enabled,
                );
            }
            encode_readback(
                &mut encoder,
                &self.pipelines,
                &grade,
                &targets.blit_group,
                readback,
                kind,
                has_preview_overlays,
            );
        }
        Ok(encoder)
    }

    fn start_readback(&mut self, kind: ReadbackKind) -> Result<(), WebPreviewError> {
        let readback = &self
            .targets
            .as_ref()
            .ok_or(WebPreviewError::NoCameraFrame)?
            .readback;
        let scope = ReadbackExtent::new(readback.width, readback.height);
        let present = ReadbackExtent::new(readback.present_width, readback.present_height);
        let pending = PendingReadback {
            buffer: readback.buffer.clone(),
            scope,
            present,
            kind,
        };
        let byte_range = kind.mapped_byte_range(scope, present);
        self.set_readback_status(ReadbackStatus::InFlight);
        let status = Arc::clone(&self.readback_status);
        pending
            .buffer
            .map_async(wgpu::MapMode::Read, byte_range, move |result| {
                let next = match result {
                    Ok(()) => ReadbackStatus::Mapped,
                    Err(err) => {
                        log::warn!("WebGPU scope readback mapAsync failed: {err}");
                        ReadbackStatus::Failed(err.to_string())
                    }
                };
                *status.lock().unwrap_or_else(PoisonError::into_inner) = next;
            });
        self.pending_readback = Some(pending);
        Ok(())
    }
}

fn upload_camera_frame(
    queue: &wgpu::Queue,
    target: &wgpu::TextureView,
    source: CameraFrameSource<'_>,
    (width, height): (u32, u32),
) {
    match source {
        CameraFrameSource::External(external) => {
            queue.copy_external_image_to_texture(
                &wgpu::CopyExternalImageSourceInfo {
                    source: external,
                    origin: wgpu::Origin2d::ZERO,
                    flip_y: false,
                },
                wgpu::CopyExternalImageDestInfo {
                    texture: target.texture(),
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                    color_space: wgpu::PredefinedColorSpace::Srgb,
                    premultiplied_alpha: false,
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
        CameraFrameSource::Rgba(rgba) => {
            let Some(bytes_per_row) = width.checked_mul(RGBA_BYTES_PER_PIXEL) else {
                log::warn!("WebGPU RGBA frame row stride overflow for width={width}");
                return;
            };
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: target.texture(),
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
}

pub(super) fn write_push_constants_buffer(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    (width, height): (u32, u32),
    recipe: &FilmRecipe,
    time_s: f32,
    lut_enabled: bool,
) {
    let push_constants = create_push_constants(width, height, recipe, time_s, lut_enabled);
    queue.write_buffer(buffer, 0, bytemuck::bytes_of(&push_constants));
}

fn dispatch_two_group_pass(
    pass: &mut wgpu::ComputePass<'_>,
    group0: &wgpu::BindGroup,
    group1: &wgpu::BindGroup,
    groups_x: u32,
    groups_y: u32,
) {
    pass.set_bind_group(0, group0, &[]);
    pass.set_bind_group(1, group1, &[]);
    pass.dispatch_workgroups(groups_x, groups_y, 1);
}

pub(super) fn encode_blur(
    encoder: &mut wgpu::CommandEncoder,
    pipelines: &Pipelines,
    blur: &BlurTargets,
) {
    let groups_x = workgroup_count(blur.width, BLUR_WORKGROUP_SIZE);
    let groups_y = workgroup_count(blur.height, BLUR_WORKGROUP_SIZE);
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: Some("halation_blur_half"),
        timestamp_writes: None,
    });
    pass.set_pipeline(&pipelines.blur);
    dispatch_two_group_pass(
        &mut pass,
        &blur.horizontal_group,
        &blur.horizontal_uniform_group,
        groups_x,
        groups_y,
    );
    dispatch_two_group_pass(
        &mut pass,
        &blur.vertical_group,
        &blur.vertical_uniform_group,
        groups_x,
        groups_y,
    );
}

pub(super) fn encode_grade(
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::ComputePipeline,
    group: &wgpu::BindGroup,
    push_constant_group: &wgpu::BindGroup,
    (width, height): (u32, u32),
) {
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: Some("film_grade_live"),
        timestamp_writes: None,
    });
    pass.set_pipeline(pipeline);
    dispatch_two_group_pass(
        &mut pass,
        group,
        push_constant_group,
        workgroup_count(width, GRADE_WORKGROUP_WIDTH),
        workgroup_count(height, GRADE_WORKGROUP_HEIGHT),
    );
}

pub(super) fn encode_blit(
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::RenderPipeline,
    group: &wgpu::BindGroup,
    target: &wgpu::TextureView,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("viewfinder_blit"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..FULLSCREEN_TRIANGLE_VERTICES, 0..1);
}

pub(super) fn copy_to_readback(
    encoder: &mut wgpu::CommandEncoder,
    readback_buffer: &wgpu::Buffer,
    extent: ReadbackExtent,
    source: &wgpu::TextureView,
    offset: u64,
) {
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: source.texture(),
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: readback_buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset,
                bytes_per_row: Some(padded_bytes_per_row(extent.width)),
                rows_per_image: Some(extent.height),
            },
        },
        wgpu::Extent3d {
            width: extent.width,
            height: extent.height,
            depth_or_array_layers: 1,
        },
    );
}

fn blit_and_copy_to_readback(
    encoder: &mut wgpu::CommandEncoder,
    blit_pipeline: &wgpu::RenderPipeline,
    group: &wgpu::BindGroup,
    target: &wgpu::TextureView,
    readback_buffer: &wgpu::Buffer,
    extent: ReadbackExtent,
    offset: u64,
) {
    encode_blit(encoder, blit_pipeline, group, target);
    copy_to_readback(encoder, readback_buffer, extent, target, offset);
}

/// Encodes only the passes and buffer copies required by `kind`. When preview overlays are off,
/// scopes downsample directly from the already-graded full-res texture without a 2nd compute pass.
fn encode_readback(
    encoder: &mut wgpu::CommandEncoder,
    pipelines: &Pipelines,
    grade: &wgpu::ComputePipeline,
    live_blit_group: &wgpu::BindGroup,
    readback: &ReadbackTargets,
    kind: ReadbackKind,
    has_preview_overlays: bool,
) {
    let scope_ext = ReadbackExtent::new(readback.width, readback.height);
    let present_ext = ReadbackExtent::new(readback.present_width, readback.present_height);
    let frame_bytes = readback_frame_bytes(readback.width, readback.height);
    if kind.includes_scopes() {
        blit_and_copy_to_readback(
            encoder,
            &pipelines.blit_frame,
            &readback.downscale_group,
            &readback.ungraded,
            &readback.buffer,
            scope_ext,
            0,
        );
        if has_preview_overlays {
            encode_grade(
                encoder,
                grade,
                &readback.grade_group,
                &readback.push_constant_group,
                (readback.width, readback.height),
            );
            blit_and_copy_to_readback(
                encoder,
                &pipelines.blit_frame,
                &readback.graded8_blit_group,
                &readback.graded8,
                &readback.buffer,
                scope_ext,
                frame_bytes,
            );
        } else {
            blit_and_copy_to_readback(
                encoder,
                &pipelines.blit_frame,
                &readback.live_graded_downscale_group,
                &readback.graded8,
                &readback.buffer,
                scope_ext,
                frame_bytes,
            );
        }
    }
    if kind.includes_present() {
        blit_and_copy_to_readback(
            encoder,
            &pipelines.blit_frame,
            live_blit_group,
            &readback.present8,
            &readback.buffer,
            present_ext,
            frame_bytes * 2,
        );
    }
}
