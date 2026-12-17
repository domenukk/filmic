//! Typed `#[wasm_bindgen]` Web Worker bridge (`wasm32-unknown-unknown` only) so all heavy DNG/RAW,
//! JXL/WebP/JPEG, cached linear DNG preview sessions, 1:1 ROI loupe crops, 10-bit Log video
//! previews, scopes, AF subject tracking, multi-frame burst/composite, photo framing, and `.cube`
//! 3D LUT parsing execute off the browser main UI thread with zero-copy `ArrayBuffer` transfers.

use std::cell::RefCell;

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use crate::{
    api::{
        BayerRawDevelopInput, DevelopedPhotoResult, LiveViewfinderFrameRequest, LoupeRoiCropResult,
        RawMetadataInfo,
        capture::{
            CompositeFramesRequest, composite_and_develop_frames, evaluate_af_subject_tracking,
        },
        close_dng_preview_session, compute_bmp_rangefinder_patch, compute_live_scopes,
        compute_scopes_from_encoded_bytes, develop_bayer_raw_bytes_with_format,
        develop_dng_bytes_wasm_worker, develop_encoded_image_bytes_with_format, develop_rgb_image,
        export_synthetic_raw_dng,
        framing_and_limits::render_framed_photo,
        grade_dng_preview_session_with_lod, inspect_raw_dng_slice,
        merge_and_develop_burst_raw_with_format, open_dng_preview_session, parse_custom_cube_lut,
        render_dng_full_res_roi_crop_bmp, render_encoded_photo_roi_crop_bmp,
        render_live_viewfinder_frame,
        video::{
            HardwareLogSource, build_synthetic_10bit_log_frame_samples,
            decode_bmp_to_10bit_log_frame_packed, develop_log_video_clip_frames,
        },
    },
    capture::{
        af_tracking::{AfTrackingRequest, AfTrackingUpdate},
        photo_frame::PhotoFrameSpec,
    },
    color_science::PhotoDeliveryFormat,
    constants::{
        BMP_HEADER_BYTES, BMP_SIGNATURE_B, BMP_SIGNATURE_M, LIVE_PREVIEW_GRADED_ONLY_QUALITY,
        WASM_WORKER_RAW_MAX_LONG_EDGE_PX,
    },
    pipeline::multi_exposure::MultiExposureBlendMode,
    presets::{FilmStockId, preset_for_stock},
    recipe::FilmRecipe,
    scopes::{
        AwbAlgorithm, FrameScopes, RangefinderPatchState, SyntheticScenePreset,
        compute_rangefinder_patch_state, encode_rgb_to_bmp,
    },
};

const DEFAULT_LOG_POSTER_WIDTH: u32 = 16;
const DEFAULT_LOG_POSTER_HEIGHT: u32 = 9;
const PACKED_LOG_HEADER_U16S: usize = 2;
const WEB_WORKER_LOG_BACKEND: &str = "WebWorker (Log)";

#[derive(Debug, Deserialize)]
struct WorkerDevelopPhotoReq {
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
    crop_factor: f32,
    #[serde(default)]
    inspect_metadata: bool,
}

#[derive(Debug, Deserialize)]
struct WorkerDevelopBayerRawReq {
    width: u32,
    height: u32,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
    include_dng: bool,
    crop_factor: f32,
    #[serde(default)]
    inspect_metadata: bool,
}

#[derive(Debug, Deserialize)]
struct WorkerMergeBurstReq {
    width: u32,
    height: u32,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
    crop_factor: f32,
}

#[derive(Debug, Deserialize)]
struct WorkerCompositeFramesReq {
    blend_mode: MultiExposureBlendMode,
    auto_ev: bool,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
    crop_factor: f32,
}

#[derive(Debug, Deserialize)]
struct WorkerRenderFramedPhotoReq {
    spec: PhotoFrameSpec,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
}

#[derive(Debug, Deserialize)]
struct WorkerOpenDngSessionReq {
    max_long_edge: u32,
}

#[derive(Debug, Serialize)]
struct WorkerDngSessionInfoReply {
    session_id: String,
    width: u32,
    height: u32,
    orientation_degrees: u32,
}

#[derive(Debug, Deserialize)]
struct WorkerGradeDngSessionReq {
    session_id: String,
    stock_id: Option<FilmStockId>,
    quality: u8,
    crop_factor: f32,
    #[serde(default)]
    scrub_max_long_edge: u32,
}

#[derive(Debug, Deserialize)]
struct WorkerCloseDngSessionReq {
    session_id: String,
}

#[derive(Debug, Serialize)]
struct WorkerCloseDngSessionReply {
    closed: bool,
}

#[derive(Debug, Deserialize)]
struct WorkerLoupeRoiReq {
    #[serde(default)]
    stock_id: Option<FilmStockId>,
    norm_x: f32,
    norm_y: f32,
    out_width: u32,
    out_height: u32,
}

#[derive(Debug, Serialize)]
struct WorkerLoupeMeta {
    width: u32,
    height: u32,
    full_width: u32,
    full_height: u32,
}

#[derive(Debug, Deserialize)]
struct WorkerLogVideoPreviewReq {
    source: HardwareLogSource,
    stock_id: Option<FilmStockId>,
    awb_algorithm: AwbAlgorithm,
    #[serde(default)]
    include_neutral_baseline: bool,
}

#[derive(Debug, Deserialize)]
struct WorkerPreviewScopesReq {
    awb_algorithm: AwbAlgorithm,
}

#[derive(Debug, Serialize)]
struct WorkerDevelopedPhotoMeta {
    width: u32,
    height: u32,
    scopes: FrameScopes,
    execution_backend: String,
    processing_time_ms: f32,
    has_dng: bool,
    raw_metadata: Option<RawMetadataInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    patch_state: Option<RangefinderPatchState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    af_tracking_update: Option<AfTrackingUpdate>,
}

#[derive(Debug, Deserialize)]
struct WorkerSimulatedViewfinderReq {
    scene: SyntheticScenePreset,
    width: u32,
    height: u32,
    #[serde(default)]
    stock_id: Option<FilmStockId>,
    iso: u32,
    shutter_speed_s: f32,
    focus_distance_m: f32,
    time_sec: f32,
    use_bayer_raw_pipeline: bool,
    prev_peak_sharpness: f32,
    prev_sharpness: f32,
    dial_delta_m: f32,
    #[serde(default)]
    af_tracking_request: Option<AfTrackingRequest>,
}

#[derive(Debug, Deserialize)]
struct WorkerLiveViewfinderReq {
    width: u32,
    height: u32,
    #[serde(default)]
    stock_id: Option<FilmStockId>,
    quality: u8,
    compute_rangefinder: bool,
    prev_peak_sharpness: f32,
    prev_sharpness: f32,
    dial_delta_m: f32,
    #[serde(default)]
    af_tracking_request: Option<AfTrackingRequest>,
}

#[derive(Debug, Deserialize)]
struct WorkerExportSyntheticDngReq {
    scene: SyntheticScenePreset,
    width: u32,
    height: u32,
    iso: u32,
    shutter_speed_s: f32,
    focus_distance_m: f32,
}

#[derive(Debug, Clone)]
struct CachedLogPosterSamples {
    digest: [u8; 32],
    width: u32,
    height: u32,
    samples: Vec<u16>,
    decode_source: HardwareLogSource,
}

thread_local! {
    static CACHED_LOG_POSTER: RefCell<Option<CachedLogPosterSamples>> = const { RefCell::new(None) };
}

/// Binary-plus-metadata photo development output owned by a `wasm32` Web Worker.
///
/// Binary fields are returned via `Vec<u8>` getters (`Uint8Array` in JS) so the Web Worker can
/// transfer their underlying `ArrayBuffer`s back to the main thread with zero copies.
#[wasm_bindgen]
#[derive(Debug)]
pub struct WasmWorkerPhotoOutput {
    meta_json: String,
    jpeg_bytes: Vec<u8>,
    preview_bmp_bytes: Vec<u8>,
    ungraded_bmp_bytes: Vec<u8>,
    dng_bytes: Vec<u8>,
}

#[wasm_bindgen]
impl WasmWorkerPhotoOutput {
    /// Serialized [`WorkerDevelopedPhotoMeta`] JSON payload.
    #[wasm_bindgen(getter, js_name = metaJson)]
    #[must_use]
    pub fn meta_json(&self) -> String {
        self.meta_json.clone()
    }

    /// Encoded output image bytes (JPEG, WebP, or JXL).
    #[wasm_bindgen(getter, js_name = jpegBytes)]
    #[must_use]
    pub fn jpeg_bytes(&self) -> Vec<u8> {
        self.jpeg_bytes.clone()
    }

    /// Graded preview thumbnail bytes.
    #[wasm_bindgen(getter, js_name = previewBmpBytes)]
    #[must_use]
    pub fn preview_bmp_bytes(&self) -> Vec<u8> {
        self.preview_bmp_bytes.clone()
    }

    /// Ungraded baseline preview bytes.
    #[wasm_bindgen(getter, js_name = ungradedBmpBytes)]
    #[must_use]
    pub fn ungraded_bmp_bytes(&self) -> Vec<u8> {
        self.ungraded_bmp_bytes.clone()
    }

    /// Optional archived 16-bit DNG negative bytes (empty when absent).
    #[wasm_bindgen(getter, js_name = dngBytes)]
    #[must_use]
    pub fn dng_bytes(&self) -> Vec<u8> {
        self.dng_bytes.clone()
    }
}

/// Binary-plus-metadata 1:1 ROI loupe crop output transferred zero-copy from the Web Worker.
#[wasm_bindgen]
#[derive(Debug)]
pub struct WasmWorkerLoupeOutput {
    meta_json: String,
    bmp_bytes: Vec<u8>,
}

#[wasm_bindgen]
impl WasmWorkerLoupeOutput {
    /// Serialized [`WorkerLoupeMeta`] JSON payload.
    #[wasm_bindgen(getter, js_name = metaJson)]
    #[must_use]
    pub fn meta_json(&self) -> String {
        self.meta_json.clone()
    }

    /// 24-bit BMP ROI crop bytes.
    #[wasm_bindgen(getter, js_name = bmpBytes)]
    #[must_use]
    pub fn bmp_bytes(&self) -> Vec<u8> {
        self.bmp_bytes.clone()
    }
}

fn pack_photo_output(
    developed: DevelopedPhotoResult,
    raw_metadata: Option<RawMetadataInfo>,
) -> Result<WasmWorkerPhotoOutput, JsValue> {
    pack_photo_output_with_viewfinder_telemetry(developed, raw_metadata, None, None)
}

fn pack_photo_output_with_viewfinder_telemetry(
    developed: DevelopedPhotoResult,
    raw_metadata: Option<RawMetadataInfo>,
    patch_state: Option<RangefinderPatchState>,
    af_tracking_update: Option<AfTrackingUpdate>,
) -> Result<WasmWorkerPhotoOutput, JsValue> {
    let has_dng = developed.dng_bytes.as_ref().is_some_and(|b| !b.is_empty());
    let meta = WorkerDevelopedPhotoMeta {
        width: developed.width,
        height: developed.height,
        scopes: developed.scopes,
        execution_backend: developed.execution_backend,
        processing_time_ms: developed.processing_time_ms,
        has_dng,
        raw_metadata,
        patch_state,
        af_tracking_update,
    };
    let meta_json = serialize_json(&meta, "worker photo meta")?;
    Ok(WasmWorkerPhotoOutput {
        meta_json,
        jpeg_bytes: developed.jpeg_bytes,
        preview_bmp_bytes: developed.preview_bmp_bytes,
        ungraded_bmp_bytes: developed.ungraded_bmp_bytes,
        dng_bytes: developed.dng_bytes.unwrap_or_default(),
    })
}

fn pack_loupe_output(crop: LoupeRoiCropResult) -> Result<WasmWorkerLoupeOutput, JsValue> {
    let meta = WorkerLoupeMeta {
        width: crop.width,
        height: crop.height,
        full_width: crop.full_width,
        full_height: crop.full_height,
    };
    Ok(WasmWorkerLoupeOutput {
        meta_json: serialize_json(&meta, "loupe meta")?,
        bmp_bytes: crop.bmp_bytes,
    })
}

fn serialize_json<T: Serialize>(value: &T, label: &str) -> Result<String, JsValue> {
    serde_json::to_string(value)
        .map_err(|err| JsValue::from_str(&format!("Failed to serialize {label}: {err}")))
}

fn parse_req<T: for<'de> Deserialize<'de>>(json: &str) -> Result<T, JsValue> {
    serde_json::from_str(json)
        .map_err(|err| JsValue::from_str(&format!("Invalid worker request JSON: {err}")))
}

fn parse_recipe(recipe_json: &str) -> Result<FilmRecipe, JsValue> {
    FilmRecipe::from_json(recipe_json)
        .map_err(|err| JsValue::from_str(&format!("Invalid worker recipe JSON: {err}")))
}

fn parse_session_id(raw: &str) -> Result<u64, JsValue> {
    raw.trim()
        .parse::<u64>()
        .map_err(|err| JsValue::from_str(&format!("Invalid DNG session id '{raw}': {err}")))
}

fn is_bmp_slice(bytes: &[u8]) -> bool {
    bytes.len() >= BMP_HEADER_BYTES && bytes[0] == BMP_SIGNATURE_B && bytes[1] == BMP_SIGNATURE_M
}

fn split_packed_frames(concatenated: &[u8], lengths: &[u32]) -> Result<Vec<Vec<u8>>, JsValue> {
    let mut frames = Vec::with_capacity(lengths.len());
    let mut offset = 0usize;
    for &len_u32 in lengths {
        let len = usize::try_from(len_u32)
            .map_err(|_| JsValue::from_str("Frame length exceeds wasm32 usize"))?;
        let end = offset
            .checked_add(len)
            .ok_or_else(|| JsValue::from_str("Packed frame offset overflow"))?;
        if end > concatenated.len() {
            return Err(JsValue::from_str(
                "Packed frame lengths exceed concatenated buffer size",
            ));
        }
        frames.push(concatenated[offset..end].to_vec());
        offset = end;
    }
    Ok(frames)
}

struct DevelopedLogPosterFrame {
    width: u32,
    height: u32,
    graded_rgb: Option<Vec<u8>>,
    graded_bmp: Vec<u8>,
}

fn resolve_cached_or_decoded_log_samples(
    source_poster_bmp: &[u8],
    effective_source: HardwareLogSource,
) -> Option<(u32, u32, Vec<u16>, HardwareLogSource)> {
    if source_poster_bmp.is_empty()
        && let Some(hit) = CACHED_LOG_POSTER.with(|slot| slot.borrow().clone())
    {
        return Some((hit.width, hit.height, hit.samples, hit.decode_source));
    }
    if !source_poster_bmp.is_empty() {
        let digest = *blake3::hash(source_poster_bmp).as_bytes();
        if let Some(hit) = CACHED_LOG_POSTER.with(|slot| {
            let guard = slot.borrow();
            guard
                .as_ref()
                .filter(|entry| entry.digest == digest)
                .cloned()
        }) {
            return Some((hit.width, hit.height, hit.samples, hit.decode_source));
        }
        let packed = decode_bmp_to_10bit_log_frame_packed(source_poster_bmp.to_vec());
        if packed.len() <= PACKED_LOG_HEADER_U16S && !is_bmp_slice(source_poster_bmp) {
            return None;
        }
        if packed.len() > PACKED_LOG_HEADER_U16S {
            let width = u32::from(packed[0]);
            let height = u32::from(packed[1]);
            let samples = packed[PACKED_LOG_HEADER_U16S..].to_vec();
            let decode_source = HardwareLogSource::FilmicLogFromRaw;
            CACHED_LOG_POSTER.with(|slot| {
                *slot.borrow_mut() = Some(CachedLogPosterSamples {
                    digest,
                    width,
                    height,
                    samples: samples.clone(),
                    decode_source,
                });
            });
            return Some((width, height, samples, decode_source));
        }
    }
    Some((
        DEFAULT_LOG_POSTER_WIDTH,
        DEFAULT_LOG_POSTER_HEIGHT,
        build_synthetic_10bit_log_frame_samples(
            DEFAULT_LOG_POSTER_WIDTH,
            DEFAULT_LOG_POSTER_HEIGHT,
            0,
        ),
        effective_source,
    ))
}

fn develop_single_log_poster_frame(
    source_poster_bmp: &[u8],
    recipe: FilmRecipe,
    effective_source: HardwareLogSource,
    stock_id: Option<FilmStockId>,
) -> Result<DevelopedLogPosterFrame, String> {
    let Some((frame_w, frame_h, samples, decode_source)) =
        resolve_cached_or_decoded_log_samples(source_poster_bmp, effective_source)
    else {
        return develop_encoded_image_bytes_with_format(
            source_poster_bmp.to_vec(),
            recipe,
            stock_id,
            PhotoDeliveryFormat::Jpeg,
            LIVE_PREVIEW_GRADED_ONLY_QUALITY,
        )
        .map(|res| DevelopedLogPosterFrame {
            width: res.width,
            height: res.height,
            graded_rgb: None,
            graded_bmp: res.preview_bmp_bytes,
        });
    };
    let mut graded_frames = develop_log_video_clip_frames(
        vec![samples],
        frame_w,
        frame_h,
        recipe,
        decode_source,
        stock_id,
    )
    .map_err(|err| err.to_string())?;
    let first = graded_frames
        .drain(..)
        .next()
        .filter(|buf| !buf.is_empty())
        .ok_or_else(|| "develop_log_video_clip_frames returned empty RGB output".to_string())?;
    let graded_bmp = encode_rgb_to_bmp(&first, frame_w, frame_h);
    Ok(DevelopedLogPosterFrame {
        width: frame_w,
        height: frame_h,
        graded_rgb: Some(first),
        graded_bmp,
    })
}

/// Develops an encoded photo buffer (or reuses cached decoded pixels when `encoded_bytes` is empty).
///
/// # Errors
///
/// Returns a [`JsValue`] error string if JSON parsing, image decoding, or development fails.
#[wasm_bindgen(js_name = filmicWorkerDevelopEncoded)]
pub fn wasm_worker_develop_encoded(
    request_json: &str,
    recipe_json: &str,
    encoded_bytes: Vec<u8>,
) -> Result<WasmWorkerPhotoOutput, JsValue> {
    let req: WorkerDevelopPhotoReq = parse_req(request_json)?;
    let recipe = parse_recipe(recipe_json)?;
    let _crop_guard = crate::preview_buffer::ActiveEditCropGuard::enter(req.crop_factor);
    let developed = develop_encoded_image_bytes_with_format(
        encoded_bytes,
        recipe,
        req.stock_id,
        req.format,
        req.quality,
    )
    .map_err(|err| JsValue::from_str(&err))?;
    pack_photo_output(developed, None)
}

/// Develops a 16-bit DNG/RAW file buffer (optionally returning its [`RawMetadataInfo`]) off the main thread.
///
/// # Errors
///
/// Returns a [`JsValue`] error string if JSON parsing, DNG decoding, or development fails.
#[wasm_bindgen(js_name = filmicWorkerDevelopDng)]
pub fn wasm_worker_develop_dng(
    request_json: &str,
    recipe_json: &str,
    dng_bytes: Vec<u8>,
) -> Result<WasmWorkerPhotoOutput, JsValue> {
    let req: WorkerDevelopPhotoReq = parse_req(request_json)?;
    let recipe = parse_recipe(recipe_json)?;
    let raw_metadata = if req.inspect_metadata {
        match inspect_raw_dng_slice(&dng_bytes) {
            Ok(meta) => Some(meta),
            Err(err) => {
                log::warn!("wasm_worker_develop_dng metadata inspect skipped: {err}");
                None
            }
        }
    } else {
        None
    };
    let _crop_guard = crate::preview_buffer::ActiveEditCropGuard::enter(req.crop_factor);
    let developed = develop_dng_bytes_wasm_worker(
        dng_bytes,
        recipe,
        req.stock_id,
        req.format,
        req.quality,
        WASM_WORKER_RAW_MAX_LONG_EDGE_PX,
    )
    .map_err(|err| JsValue::from_str(&err))?;
    pack_photo_output(developed, raw_metadata)
}

/// Develops a packed Bayer RAW / embedded DNG buffer off the main thread.
///
/// # Errors
///
/// Returns a [`JsValue`] error string if JSON parsing or Bayer RAW development fails.
#[wasm_bindgen(js_name = filmicWorkerDevelopBayerRaw)]
pub fn wasm_worker_develop_bayer_raw(
    request_json: &str,
    recipe_json: &str,
    raw_bytes: Vec<u8>,
) -> Result<WasmWorkerPhotoOutput, JsValue> {
    let req: WorkerDevelopBayerRawReq = parse_req(request_json)?;
    let recipe = parse_recipe(recipe_json)?;
    let _crop_guard = crate::preview_buffer::ActiveEditCropGuard::enter(req.crop_factor);
    let developed = develop_bayer_raw_bytes_with_format(BayerRawDevelopInput {
        raw_bytes,
        width: req.width,
        height: req.height,
        recipe,
        stock_id: req.stock_id,
        format: req.format,
        quality: req.quality,
        include_dng: req.include_dng,
    })
    .map_err(|err| JsValue::from_str(&err))?;
    let raw_metadata = if req.inspect_metadata {
        developed
            .dng_bytes
            .as_ref()
            .and_then(|bytes| match inspect_raw_dng_slice(bytes) {
                Ok(meta) => Some(meta),
                Err(err) => {
                    log::warn!("wasm_worker_develop_bayer_raw DNG inspect skipped: {err}");
                    None
                }
            })
    } else {
        None
    };
    pack_photo_output(developed, raw_metadata)
}

/// Aligns, merges, and develops a multi-frame RAW/DNG burst off the main thread.
///
/// # Errors
///
/// Returns a [`JsValue`] error string if JSON parsing, frame unpacking, or burst merge fails.
#[wasm_bindgen(js_name = filmicWorkerMergeBurst)]
pub fn wasm_worker_merge_burst(
    request_json: &str,
    recipe_json: &str,
    packed_frames: &[u8],
    frame_lengths: &[u32],
) -> Result<WasmWorkerPhotoOutput, JsValue> {
    let req: WorkerMergeBurstReq = parse_req(request_json)?;
    let recipe = parse_recipe(recipe_json)?;
    let frames = split_packed_frames(packed_frames, frame_lengths)?;
    let raw_metadata = frames
        .first()
        .and_then(|first| match inspect_raw_dng_slice(first) {
            Ok(meta) => Some(meta),
            Err(err) => {
                log::debug!("wasm_worker_merge_burst first-frame inspect skipped: {err}");
                None
            }
        });
    let _crop_guard = crate::preview_buffer::ActiveEditCropGuard::enter(req.crop_factor);
    let developed = merge_and_develop_burst_raw_with_format(
        frames,
        req.width,
        req.height,
        recipe,
        req.stock_id,
        req.format,
        req.quality,
    )
    .map_err(|err| JsValue::from_str(&err))?;
    pack_photo_output(developed, raw_metadata)
}

/// Composites multiple RAW or encoded photo frames off the main thread.
///
/// # Errors
///
/// Returns a [`JsValue`] error string if JSON parsing, frame unpacking, or compositing fails.
#[wasm_bindgen(js_name = filmicWorkerCompositeFrames)]
pub fn wasm_worker_composite_frames(
    request_json: &str,
    recipe_json: &str,
    packed_frames: &[u8],
    frame_lengths: &[u32],
) -> Result<WasmWorkerPhotoOutput, JsValue> {
    let req: WorkerCompositeFramesReq = parse_req(request_json)?;
    let recipe = parse_recipe(recipe_json)?;
    let frames = split_packed_frames(packed_frames, frame_lengths)?;
    let _crop_guard = crate::preview_buffer::ActiveEditCropGuard::enter(req.crop_factor);
    let developed = composite_and_develop_frames(CompositeFramesRequest {
        frames,
        blend_mode: req.blend_mode,
        auto_ev: req.auto_ev,
        recipe,
        stock_id: req.stock_id,
        format: req.format,
        quality: req.quality,
    })
    .map_err(|err| JsValue::from_str(&err))?;
    pack_photo_output(developed, None)
}

/// Renders a photographic frame border with metadata imprint off the main thread.
///
/// # Errors
///
/// Returns a [`JsValue`] error string if JSON parsing or framed photo rendering fails.
#[wasm_bindgen(js_name = filmicWorkerRenderFramedPhoto)]
pub fn wasm_worker_render_framed_photo(
    request_json: &str,
    recipe_json: &str,
    photo_bytes: Vec<u8>,
) -> Result<Vec<u8>, JsValue> {
    let req: WorkerRenderFramedPhotoReq = parse_req(request_json)?;
    let recipe = parse_recipe(recipe_json)?;
    render_framed_photo(
        photo_bytes,
        req.spec,
        recipe,
        req.stock_id,
        req.format,
        req.quality,
    )
    .map_err(|err| JsValue::from_str(&err.to_string()))
}

/// Parses and activates (or clears when empty) a custom `.cube` 3D LUT inside the worker WASM instance.
///
/// # Errors
///
/// Returns a [`JsValue`] error string if `.cube` LUT parsing or JSON serialization fails.
#[wasm_bindgen(js_name = filmicWorkerParseCustomLut)]
pub fn wasm_worker_parse_custom_lut(cube_text: String) -> Result<String, JsValue> {
    let summary = parse_custom_cube_lut(cube_text).map_err(|err| JsValue::from_str(&err))?;
    serialize_json(&summary, "LUT summary")
}

/// Evaluates face/object autofocus subject tracking on an 8-bit RGB preview buffer off the main thread.
///
/// # Errors
///
/// Returns a [`JsValue`] error string if request parsing or reply serialization fails.
#[wasm_bindgen(js_name = filmicWorkerEvaluateAfSubjectTracking)]
pub fn wasm_worker_evaluate_af_subject_tracking(
    request_json: &str,
    rgb_bytes: Vec<u8>,
) -> Result<String, JsValue> {
    let req: AfTrackingRequest = parse_req(request_json)?;
    let update = evaluate_af_subject_tracking(rgb_bytes, req);
    serialize_json(&update, "AF tracking update")
}

/// Opens a cached linear DNG preview session inside the Web Worker.
///
/// # Errors
///
/// Returns a [`JsValue`] error string if JSON parsing, DNG session creation, or serialization fails.
#[wasm_bindgen(js_name = filmicWorkerOpenDngPreviewSession)]
pub fn wasm_worker_open_dng_preview_session(
    request_json: &str,
    recipe_json: &str,
    dng_bytes: Vec<u8>,
) -> Result<String, JsValue> {
    let req: WorkerOpenDngSessionReq = parse_req(request_json)?;
    let recipe = parse_recipe(recipe_json)?;
    let info = open_dng_preview_session(dng_bytes, req.max_long_edge, recipe)
        .map_err(|err| JsValue::from_str(&err))?;
    serialize_json(
        &WorkerDngSessionInfoReply {
            session_id: info.session_id.to_string(),
            width: info.width,
            height: info.height,
            orientation_degrees: info.orientation_degrees,
        },
        "DNG session info",
    )
}

/// Re-grades an open cached linear DNG preview session (with optional cached half-res scrub LOD).
///
/// # Errors
///
/// Returns a [`JsValue`] error string if JSON/session ID parsing or session grading fails.
#[wasm_bindgen(js_name = filmicWorkerGradeDngPreviewSession)]
pub fn wasm_worker_grade_dng_preview_session(
    request_json: &str,
    recipe_json: &str,
) -> Result<WasmWorkerPhotoOutput, JsValue> {
    let req: WorkerGradeDngSessionReq = parse_req(request_json)?;
    let session_id = parse_session_id(&req.session_id)?;
    let recipe = parse_recipe(recipe_json)?;
    let _crop_guard = crate::preview_buffer::ActiveEditCropGuard::enter(req.crop_factor);
    let developed = grade_dng_preview_session_with_lod(
        session_id,
        recipe,
        req.stock_id,
        req.quality,
        req.scrub_max_long_edge,
    )
    .map_err(|err| JsValue::from_str(&err))?;
    pack_photo_output(developed, None)
}

/// Closes and evicts a cached linear DNG preview session inside the Web Worker.
///
/// # Errors
///
/// Returns a [`JsValue`] error string if request/session ID parsing or serialization fails.
#[wasm_bindgen(js_name = filmicWorkerCloseDngPreviewSession)]
pub fn wasm_worker_close_dng_preview_session(request_json: &str) -> Result<String, JsValue> {
    let req: WorkerCloseDngSessionReq = parse_req(request_json)?;
    let session_id = parse_session_id(&req.session_id)?;
    let closed = close_dng_preview_session(session_id);
    serialize_json(&WorkerCloseDngSessionReply { closed }, "DNG close reply")
}

/// Renders a true 1:1 native-pixel ROI loupe crop from an encoded photo off the main thread.
///
/// # Errors
///
/// Returns a [`JsValue`] error string if request parsing or ROI crop rendering fails.
#[wasm_bindgen(js_name = filmicWorkerRenderEncodedPhotoRoiCropBmp)]
pub fn wasm_worker_render_encoded_photo_roi_crop_bmp(
    request_json: &str,
    encoded_bytes: Vec<u8>,
) -> Result<WasmWorkerLoupeOutput, JsValue> {
    let req: WorkerLoupeRoiReq = parse_req(request_json)?;
    let crop = render_encoded_photo_roi_crop_bmp(
        encoded_bytes,
        req.norm_x,
        req.norm_y,
        req.out_width,
        req.out_height,
    )
    .map_err(|err| JsValue::from_str(&err))?;
    pack_loupe_output(crop)
}

/// Renders a true 1:1 native-pixel ROI loupe crop from a DNG negative off the main thread.
///
/// # Errors
///
/// Returns a [`JsValue`] error string if JSON parsing or full-res DNG ROI rendering fails.
#[wasm_bindgen(js_name = filmicWorkerRenderDngFullResRoiCropBmp)]
pub fn wasm_worker_render_dng_full_res_roi_crop_bmp(
    request_json: &str,
    recipe_json: &str,
    dng_bytes: Vec<u8>,
) -> Result<WasmWorkerLoupeOutput, JsValue> {
    let req: WorkerLoupeRoiReq = parse_req(request_json)?;
    let recipe = parse_recipe(recipe_json)?;
    let crop = render_dng_full_res_roi_crop_bmp(
        dng_bytes,
        recipe,
        req.stock_id,
        req.norm_x,
        req.norm_y,
        req.out_width,
        req.out_height,
    )
    .map_err(|err| JsValue::from_str(&err))?;
    pack_loupe_output(crop)
}

/// Develops an interactive 10-bit Log video preview frame (plus optional neutral baseline & scopes).
///
/// # Errors
///
/// Returns a [`JsValue`] error string if JSON parsing, poster BMP decoding, or grading fails.
#[wasm_bindgen(js_name = filmicWorkerDevelopLogVideoPreview)]
pub fn wasm_worker_develop_log_video_preview(
    request_json: &str,
    recipe_json: &str,
    source_poster_bmp: &[u8],
) -> Result<WasmWorkerPhotoOutput, JsValue> {
    let req: WorkerLogVideoPreviewReq = parse_req(request_json)?;
    let recipe = parse_recipe(recipe_json)?;
    let effective_source = if req.source == HardwareLogSource::None {
        HardwareLogSource::FilmicLogFromRaw
    } else {
        req.source
    };
    let developed_frame =
        develop_single_log_poster_frame(source_poster_bmp, recipe, effective_source, req.stock_id)
            .map_err(|err| JsValue::from_str(&err))?;
    let neutral_bmp = if req.include_neutral_baseline {
        let std_recipe = preset_for_stock(FilmStockId::Standard).recipe;
        develop_single_log_poster_frame(
            source_poster_bmp,
            std_recipe,
            effective_source,
            Some(FilmStockId::Standard),
        )
        .map_err(|err| JsValue::from_str(&err))?
        .graded_bmp
    } else {
        Vec::new()
    };
    let scopes = if let Some(rgb) = developed_frame.graded_rgb {
        compute_live_scopes(
            rgb,
            developed_frame.width,
            developed_frame.height,
            req.awb_algorithm,
        )
        .map_err(|err| JsValue::from_str(&err))?
    } else {
        compute_scopes_from_encoded_bytes(developed_frame.graded_bmp.clone(), req.awb_algorithm)
            .ok_or_else(|| JsValue::from_str("Failed to compute scopes from graded preview BMP"))?
    };
    pack_photo_output(
        DevelopedPhotoResult {
            width: developed_frame.width,
            height: developed_frame.height,
            jpeg_bytes: Vec::new(),
            preview_bmp_bytes: developed_frame.graded_bmp,
            ungraded_bmp_bytes: neutral_bmp,
            dng_bytes: None,
            scopes,
            execution_backend: WEB_WORKER_LOG_BACKEND.to_string(),
            processing_time_ms: 0.0,
        },
        None,
    )
}

/// Computes full [`FrameScopes`] from an encoded preview/BMP buffer off the main thread.
///
/// # Errors
///
/// Returns a [`JsValue`] error string if request parsing or JSON serialization fails.
#[wasm_bindgen(js_name = filmicWorkerComputePreviewScopes)]
pub fn wasm_worker_compute_preview_scopes(
    request_json: &str,
    encoded_bytes: Vec<u8>,
) -> Result<String, JsValue> {
    if encoded_bytes.is_empty() {
        return serialize_json(&Option::<FrameScopes>::None, "empty scopes");
    }
    let req: WorkerPreviewScopesReq = parse_req(request_json)?;
    let scopes = compute_scopes_from_encoded_bytes(encoded_bytes, req.awb_algorithm);
    serialize_json(&scopes, "preview scopes")
}

/// Renders a Calibration Bench simulated viewfinder frame, rangefinder coincidence patch, and
/// optional AF subject tracking update in one off-main-thread Web Worker pass.
///
/// # Errors
///
/// Returns a [`JsValue`] error string if request/recipe parsing or simulated rendering fails.
#[wasm_bindgen(js_name = filmicWorkerRenderSimulatedViewfinder)]
pub fn wasm_worker_render_simulated_viewfinder(
    request_json: &str,
    recipe_json: &str,
) -> Result<WasmWorkerPhotoOutput, JsValue> {
    let req: WorkerSimulatedViewfinderReq = parse_req(request_json)?;
    let recipe = parse_recipe(recipe_json)?;
    let live_frame = render_live_viewfinder_frame(LiveViewfinderFrameRequest {
        scene: req.scene,
        width: req.width,
        height: req.height,
        recipe,
        stock_id: req.stock_id,
        iso: req.iso,
        shutter_speed_s: req.shutter_speed_s,
        focus_distance_m: req.focus_distance_m,
        time_sec: req.time_sec,
        use_bayer_raw_pipeline: req.use_bayer_raw_pipeline,
    })
    .map_err(|err| JsValue::from_str(&err))?;
    let patch_state = compute_bmp_rangefinder_patch(
        live_frame.graded_bmp_bytes.clone(),
        req.prev_peak_sharpness,
        req.prev_sharpness,
        req.dial_delta_m,
    )
    .map_err(|err| JsValue::from_str(&err))?;
    let af_tracking_update = if let Some(mut af_req) = req.af_tracking_request {
        match img_codecs::decode_bmp_to_rgb8(&live_frame.ungraded_bmp_bytes) {
            Ok((rgb, w, h)) => {
                af_req.width = w;
                af_req.height = h;
                Some(evaluate_af_subject_tracking(rgb, af_req))
            }
            Err(err) => {
                log::debug!("filmicWorkerRenderSimulatedViewfinder AF BMP decode skipped: {err}");
                None
            }
        }
    } else {
        None
    };
    pack_photo_output_with_viewfinder_telemetry(
        DevelopedPhotoResult {
            width: live_frame.width,
            height: live_frame.height,
            jpeg_bytes: Vec::new(),
            preview_bmp_bytes: live_frame.graded_bmp_bytes,
            ungraded_bmp_bytes: live_frame.ungraded_bmp_bytes,
            dng_bytes: None,
            scopes: live_frame.scopes,
            execution_backend: live_frame.execution_backend,
            processing_time_ms: live_frame.processing_time_ms,
        },
        None,
        Some(patch_state),
        af_tracking_update,
    )
}

/// Develops a live RGB camera preview frame, optional rangefinder patch, and optional AF subject
/// tracking update off the browser main thread.
///
/// # Errors
///
/// Returns a [`JsValue`] error string if request/recipe parsing or RGB grading fails.
#[wasm_bindgen(js_name = filmicWorkerDevelopLiveViewfinder)]
pub fn wasm_worker_develop_live_viewfinder(
    request_json: &str,
    recipe_json: &str,
    rgb_bytes: Vec<u8>,
) -> Result<WasmWorkerPhotoOutput, JsValue> {
    let req: WorkerLiveViewfinderReq = parse_req(request_json)?;
    let recipe = parse_recipe(recipe_json)?;
    let patch_state = req.compute_rangefinder.then(|| {
        compute_rangefinder_patch_state(
            &rgb_bytes,
            req.width,
            req.height,
            req.prev_peak_sharpness,
            req.prev_sharpness,
            req.dial_delta_m,
        )
    });
    let af_tracking_update = req
        .af_tracking_request
        .map(|af_req| evaluate_af_subject_tracking(rgb_bytes.clone(), af_req));
    let developed = develop_rgb_image(
        rgb_bytes,
        req.width,
        req.height,
        recipe,
        req.stock_id,
        req.quality,
    )
    .map_err(|err| JsValue::from_str(&err))?;
    pack_photo_output_with_viewfinder_telemetry(developed, None, patch_state, af_tracking_update)
}

/// Generates a synthetic 16-bit Bayer RAW DNG negative off the browser main thread.
///
/// # Errors
///
/// Returns a [`JsValue`] error string if request parsing or DNG generation fails.
#[wasm_bindgen(js_name = filmicWorkerExportSyntheticDng)]
pub fn wasm_worker_export_synthetic_dng(request_json: &str) -> Result<Vec<u8>, JsValue> {
    let req: WorkerExportSyntheticDngReq = parse_req(request_json)?;
    export_synthetic_raw_dng(
        req.scene,
        req.width,
        req.height,
        req.iso,
        req.shutter_speed_s,
        req.focus_distance_m,
    )
    .map_err(|err| JsValue::from_str(&err))
}
