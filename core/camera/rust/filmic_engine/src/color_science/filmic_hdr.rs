//! Thin `filmic_engine` integration over the standalone [`gainmap_iso`] crate (`gpu-compute` WGSL
//! + `wide::f32x8` SIMD ISO/TS 21496-1 highlight headroom synthesis & Ultra HDR / `jhgm` muxing).

#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Mutex, OnceLock, PoisonError};

pub use gainmap_iso::{
    DEFAULT_SHOULDER_ONSET_LINEAR as FILMIC_SHOULDER_ONSET_LINEAR, GainMapInnerRect,
    HEADROOM_ACTIVE_EPSILON as FILMIC_HDR_HEADROOM_EPSILON,
    MAX_HEADROOM_STOPS as MAX_FILMIC_HDR_HEADROOM_STOPS,
    MIN_HEADROOM_STOPS as MIN_FILMIC_HDR_HEADROOM_STOPS, SynthesizedGainMap as FilmicIsoGainMap,
    embed_iso21496_in_jpeg as embed_iso21496_gain_map_in_jpeg, extract_jpeg_gain_map,
    jpeg_has_iso21496_gain_map, merge_ultrahdr_directory_into_xmp, parse_jhgm_bundle,
    recompute_mpf_offsets_in_place,
};
#[cfg(not(target_arch = "wasm32"))]
use gainmap_iso::{GainMapError, GainMapGpuSynthesizer};
use gainmap_iso::{
    GainMapGamut, ShoulderHeadroomConfig, synthesize_display_gain_map_simd,
    synthesize_scene_linear_gain_map_simd,
};

use crate::{color_science::OutputColorSpace, constants::RGB_CHANNELS};

#[cfg(not(target_arch = "wasm32"))]
static CACHED_GAINMAP_GPU_SYNTH: OnceLock<Mutex<Option<(usize, GainMapGpuSynthesizer)>>> =
    OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
fn cached_gpu_gain_map_synthesizer(
    device: &std::sync::Arc<dyn gpu_compute::ComputeDevice>,
) -> gpu_compute::Result<GainMapGpuSynthesizer> {
    let device_key = std::sync::Arc::as_ptr(device).cast::<()>() as usize;
    let cache = CACHED_GAINMAP_GPU_SYNTH.get_or_init(|| Mutex::new(None));
    let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((cached_key, ref synth)) = *guard
        && cached_key == device_key
    {
        return Ok(synth.clone());
    }
    let synth = GainMapGpuSynthesizer::new(std::sync::Arc::clone(device))?;
    *guard = Some((device_key, synth.clone()));
    Ok(synth)
}

/// Subtle slide-film projector highlight sheen (`+0.5 EV` ≈ `1.41×` specular peak).
pub const SUBTLE_SLIDE_HDR_HEADROOM_STOPS: f32 = 0.5;

const fn to_gainmap_gamut(space: OutputColorSpace) -> GainMapGamut {
    match space {
        OutputColorSpace::Srgb => GainMapGamut::Srgb,
        OutputColorSpace::DisplayP3 => GainMapGamut::DisplayP3,
    }
}

/// Clamps `headroom_stops` to `[0.0, 2.0 EV]`, snapping `< 0.01 EV` or non-finite values to `0.0`.
#[inline]
#[must_use]
pub fn sanitize_filmic_hdr_headroom(headroom_stops: f32) -> f32 {
    ShoulderHeadroomConfig::with_headroom_stops(headroom_stops).sanitized_headroom()
}

/// Synthesizes a shoulder-only [`FilmicIsoGainMap`] from a finished SDR RGB8 photo, dispatching
/// `gainmap_iso.tmpl.wgsl` via `gpu-compute` when a hardware GPU is active and falling back to
/// `wide::f32x8` 8-lane SIMD + Rayon otherwise.
#[must_use]
pub fn build_filmic_display_gain_map(
    rgb8: &[u8],
    width: u32,
    height: u32,
    color_space: OutputColorSpace,
    headroom_stops: f32,
) -> Option<FilmicIsoGainMap> {
    let cfg = ShoulderHeadroomConfig::with_headroom_stops(headroom_stops);
    if cfg.sanitized_headroom() <= 0.0 || width == 0 || height == 0 {
        return None;
    }
    let gamut = to_gainmap_gamut(color_space);
    #[cfg(not(target_arch = "wasm32"))]
    if width.saturating_mul(height) >= 65_536
        && crate::pipeline::grading::has_hardware_gpu_adapter()
        && let Some((device, _)) = crate::pipeline::grading::shared_compute_device()
    {
        match cached_gpu_gain_map_synthesizer(&device)
            .map_err(|e| GainMapError::Gpu(format!("GPU gain-map compiler failed: {e}")))
            .and_then(|synth| synth.synthesize(rgb8, width, height, gamut, cfg))
        {
            Ok(res) => return res,
            Err(err) => log::warn!("GPU gain-map dispatch failed, using f32x8 SIMD: {err}"),
        }
    }
    synthesize_display_gain_map_simd(rgb8, width, height, gamut, cfg)
}

/// Synthesizes a physically grounded [`FilmicIsoGainMap`] comparing unbounded `SceneLinearRec2020`
/// pre-shoulder luminance against delivered SDR RGB8 luminance via `wide::f32x8` SIMD + Rayon.
#[must_use]
pub fn build_filmic_scene_linear_gain_map(
    scene_rec2020: &[[f32; RGB_CHANNELS]],
    sdr_rgb8: &[u8],
    width: u32,
    height: u32,
    exposure_ev: f32,
    color_space: OutputColorSpace,
    headroom_stops: f32,
) -> Option<FilmicIsoGainMap> {
    let cfg = ShoulderHeadroomConfig::with_headroom_stops(headroom_stops);
    synthesize_scene_linear_gain_map_simd(
        scene_rec2020,
        sdr_rgb8,
        width,
        height,
        exposure_ev,
        to_gainmap_gamut(color_space),
        cfg,
    )
}

/// Helper converting [`OutputColorSpace`] to [`GainMapGamut`] when building a `jixel::GainMap`.
#[must_use]
pub const fn filmic_gainmap_gamut(color_space: OutputColorSpace) -> GainMapGamut {
    to_gainmap_gamut(color_space)
}
