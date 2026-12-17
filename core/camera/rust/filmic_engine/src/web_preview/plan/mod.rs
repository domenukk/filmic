//! Platform-independent planning for the browser WebGPU viewfinder: shader sources, uniform
//! layouts, dispatch sizes and the asynchronous scope readback geometry.
//!
//! Everything here is plain Rust so it is unit-tested natively; the `wasm32` renderer in
//! `super::renderer` only wires these values into `wgpu` objects.

use core::mem::{align_of, size_of};
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

use bytemuck::{Pod, Zeroable};

use crate::{recipe::FilmRecipe, shaders::shader_bindings};

mod live_aux_pack;
mod video_media_plan;

pub use live_aux_pack::{
    ADV_FLAG_COLOR_CURVES_TAIL, ADV_FLAG_GRAD_ND_ACTIVE, ADV_FLAG_GRAD_ND_HARD_EDGE,
    ADV_FLAG_HAL_ENERGY_CONSERVING, ADV_FLAG_LIVE_OPTICS_TAIL, LIVE_OPTICS_TAIL_VEC4S,
    pack_live_preview_adv_color_words,
};
pub use video_media_plan::{
    LOG_SOURCE_WIRE_APPLE_LOG, LOG_SOURCE_WIRE_HLG10, LOG_SOURCE_WIRE_NONE, WebVideoTrimRangeDto,
    detect_mp4_log_transfer_wire, encode_rgba8_to_bmp, grade_video_rgba_frame,
    prepare_video_rgba_for_gpu_upload, resample_interleaved_f32, serialize_video_trim_range_json,
};

/// Viewfinder blit shader: samples the graded frame (and the ungraded camera frame for the
/// A/B split curtain) into the canvas surface with selfie mirroring and crop zoom.
pub const VIEWFINDER_BLIT_WGSL: &str =
    shader_bindings::embedded::viewfinder_blit::PRECOMPILED_POINTS[0].webgpu_source;

/// Vertex entry point of [`VIEWFINDER_BLIT_WGSL`].
pub const BLIT_VERTEX_ENTRY: &str = "vs_main";

/// Fragment entry point of [`VIEWFINDER_BLIT_WGSL`].
pub const BLIT_FRAGMENT_ENTRY: &str = "fs_main";

/// Compute entry point shared by `film_grade_image` and `blur`.
pub const COMPUTE_ENTRY: &str = shader_bindings::embedded::film_grade_image::ENTRY_POINT.as_str();

/// Vertices of the single full-screen triangle drawn by [`VIEWFINDER_BLIT_WGSL`].
pub const FULLSCREEN_TRIANGLE_VERTICES: u32 = 3;

/// `film_grade_image` workgroup width (`WG_WIDTH` in `film_grade_image.tmpl.wgsl`).
pub const GRADE_WORKGROUP_WIDTH: u32 =
    shader_bindings::embedded::film_grade_image::WORKGROUP_SIZE_X;

/// `film_grade_image` workgroup height (`WG_HEIGHT` in `film_grade_image.tmpl.wgsl`).
pub const GRADE_WORKGROUP_HEIGHT: u32 =
    shader_bindings::embedded::film_grade_image::WORKGROUP_SIZE_Y;

/// `blur` square workgroup edge (`WG_SIZE` in `blur.tmpl.wgsl`).
pub const BLUR_WORKGROUP_SIZE: u32 = shader_bindings::embedded::blur::WORKGROUP_SIZE_X;

/// Largest edge of the downscaled frames read back for scopes, white balance and the
/// rangefinder patch (the size the CPU live path used to grade every frame at).
pub const READBACK_MAX_DIM: u32 = 256;

/// Largest edge of the `Offscreen2d` canvas presentation target (decoupled from the compact
/// [`READBACK_MAX_DIM`] scope buffer so software-presented WebGPU previews stay crisp HD).
pub const PRESENT_MAX_DIM: u32 = 960;

/// A scope readback is issued at most every this many rendered frames (~5 Hz at 30 fps),
/// and never while the previous one is still mapping.
pub const READBACK_INTERVAL_FRAMES: u64 = 6;

/// Graded frames that may be submitted but unfinished on the GPU (and queued for display)
/// before further camera frames are dropped instead of queued.
pub const MAX_FRAMES_IN_FLIGHT: u32 = 2;

/// `wgpu::COPY_BYTES_PER_ROW_ALIGNMENT`: texture-to-buffer copies pad rows to 256 bytes.
pub const COPY_BYTES_PER_ROW_ALIGNMENT: u32 = 256;

/// Bytes per `Rgba8Unorm` texel.
pub const RGBA8_BYTES_PER_PIXEL: u32 = 4;

/// Bytes per packed RGB pixel handed to scopes and BMP encoding.
pub const RGB_BYTES_PER_PIXEL: usize = 3;

/// Channels in one 3D LUT texel (`RGBA`).
pub const LUT_CHANNELS: usize = 4;

/// Edge length of the 3D LUT lattice uploaded to the GPU (`33³`).
pub const LUT_DIM: u32 = 33;

/// Number of downscaled frames copied per readback (ungraded camera frame, graded scope frame,
/// and GPU-blitted canvas presentation frame).
pub const READBACK_FRAME_COUNT: u64 = 3;

/// Neutral crop zoom (no `Transform.scale`).
pub const UNSCALED_CROP: f32 = 1.0;

/// WebGPU `GPUAdapterInfo.architecture` string reported by `SwiftShader` software adapters.
pub const SWIFTSHADER_ARCH: &str = "swiftshader";

/// HTML `<canvas>` 2D rendering context identifier used by the software presenter.
pub const CANVAS_2D_CONTEXT_ID: &str = "2d";

/// `u32` encoding of a `true` WGSL flag.
const WGSL_TRUE: u32 = 1;

/// `u32` encoding of a `false` WGSL flag.
const WGSL_FALSE: u32 = 0;

/// `film_grade_image` RGB input tag (`SPEC_IS_RAW = 0`): camera frames are display-encoded.
const SPEC_RGB_INPUT: i32 = 0;

/// Uniform block of [`VIEWFINDER_BLIT_WGSL`] (`struct BlitParams`, 16 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct ViewfinderBlitParams {
    /// Screen-space x (`0..1`) left of which the ungraded frame is shown.
    pub split_ratio: f32,
    /// `1` when the A/B split curtain is active.
    pub split_enabled: u32,
    /// `1` to mirror horizontally (front / selfie camera).
    pub mirror_x: u32,
    /// Crop zoom around the frame centre (`>= 1`).
    pub crop_scale: f32,
}

const _: () = assert!(
    size_of::<ViewfinderBlitParams>()
        == size_of::<shader_bindings::embedded::viewfinder_blit::BlitParams>()
        && align_of::<ViewfinderBlitParams>()
            == align_of::<shader_bindings::embedded::viewfinder_blit::BlitParams>(),
    "ViewfinderBlitParams layout must match reflected viewfinder_blit::BlitParams"
);

impl ViewfinderBlitParams {
    /// Straight copy: no split, no mirror, no zoom (used for the readback downscales).
    pub const IDENTITY: Self = Self {
        split_ratio: 0.0,
        split_enabled: WGSL_FALSE,
        mirror_x: WGSL_FALSE,
        crop_scale: UNSCALED_CROP,
    };

    /// Builds the on-screen blit parameters from the viewfinder state.
    #[must_use]
    pub fn new(mirror: bool, split_ratio: Option<f32>, crop_scale: f32) -> Self {
        let crop = if crop_scale.is_finite() {
            crop_scale.max(UNSCALED_CROP)
        } else {
            UNSCALED_CROP
        };
        Self {
            split_ratio: split_ratio.map_or(0.0, |ratio| ratio.clamp(0.0, 1.0)),
            split_enabled: if split_ratio.is_some() {
                WGSL_TRUE
            } else {
                WGSL_FALSE
            },
            mirror_x: if mirror { WGSL_TRUE } else { WGSL_FALSE },
            crop_scale: crop,
        }
    }
}

/// Specialization key of the live grade compute pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GradePipelineKey {
    /// Whether a 3D LUT is applied (`SPEC_LUT_ENABLED`).
    pub lut_enabled: bool,
    /// Scene tonemap operator (`SPEC_TONEMAP_MODE`).
    pub tonemap_mode: i32,
}

impl GradePipelineKey {
    /// Key for grading `recipe` with or without a LUT.
    #[must_use]
    pub const fn for_recipe(recipe: &FilmRecipe, lut_enabled: bool) -> Self {
        Self {
            lut_enabled,
            tonemap_mode: recipe.tonemap_mode.code(),
        }
    }
}

/// Counts graded frames submitted to the GPU but not finished yet.
///
/// The viewfinder never waits on the GPU: once [`MAX_FRAMES_IN_FLIGHT`] frames are pending,
/// new camera frames are dropped, so a slow GPU lowers the frame rate instead of growing the
/// queue (and the viewfinder lag) without bound. Clones share one counter.
#[derive(Debug, Clone, Default)]
pub struct FrameBudget {
    in_flight: Arc<AtomicU32>,
}

impl FrameBudget {
    /// Whether another frame may be reserved right now.
    #[must_use]
    pub fn has_room(&self) -> bool {
        self.in_flight.load(Ordering::Acquire) < MAX_FRAMES_IN_FLIGHT
    }

    /// Reserves a slot for one frame, or `None` while [`MAX_FRAMES_IN_FLIGHT`] are pending.
    #[must_use]
    pub fn try_reserve(&self) -> Option<FrameSlot> {
        let mut current = self.in_flight.load(Ordering::Acquire);
        loop {
            if current >= MAX_FRAMES_IN_FLIGHT {
                return None;
            }
            match self.in_flight.compare_exchange_weak(
                current,
                current + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    return Some(FrameSlot {
                        in_flight: Arc::clone(&self.in_flight),
                    });
                }
                Err(actual) => current = actual,
            }
        }
    }
}

/// One reserved [`FrameBudget`] slot, released on drop: right away when the frame is not
/// submitted, or from `on_submitted_work_done` once the GPU finished it.
#[derive(Debug)]
#[must_use = "dropping the slot releases it immediately"]
pub struct FrameSlot {
    in_flight: Arc<AtomicU32>,
}

impl Drop for FrameSlot {
    fn drop(&mut self) {
        let mut current = self.in_flight.load(Ordering::Acquire);
        loop {
            let Some(next) = current.checked_sub(1) else {
                log::error!("viewfinder frame budget released more slots than it reserved");
                break;
            };
            match self.in_flight.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }
    }
}

/// Expands the texture-mode, preview (`PREVIEW = true`) `film_grade_image` kernel specialized
/// for display-referred RGB camera frames, lowered to the WebGPU dialect (push constants
/// become `@group(1) @binding(0) var<uniform>`).
///
/// # Errors
///
/// Returns the template expansion error message.
pub fn expand_live_grade_shader(key: GradePipelineKey) -> Result<String, String> {
    shader_bindings::embedded::film_grade_image::Params::builder()
        .preview(true)
        .specialized(true)
        .spec_log_mode(0)
        .spec_lut_enabled(i32::from(key.lut_enabled))
        .spec_tonemap_mode(key.tonemap_mode)
        .spec_is_raw(SPEC_RGB_INPUT)
        .buffer_mode(false)
        .spec_lut_filter_mode(1)
        .build()
        .expand_for(wgsl_tmpl::TargetDialect::WebGpu)
        .map(wgsl_tmpl::ExpandedShader::into_string)
        .map_err(|err| format!("film_grade_image WebGPU expansion failed: {err}"))
}

/// Expands the texture `blur` kernel (halation source) lowered to the WebGPU dialect.
///
/// # Errors
///
/// Returns the template expansion error message.
pub fn expand_blur_shader() -> Result<String, String> {
    shader_bindings::embedded::blur::Params {}
        .expand_for(wgsl_tmpl::TargetDialect::WebGpu)
        .map(wgsl_tmpl::ExpandedShader::into_string)
        .map_err(|err| format!("blur WebGPU expansion failed: {err}"))
}

/// Number of workgroups covering `extent` texels with `workgroup`-wide groups.
#[must_use]
pub const fn workgroup_count(extent: u32, workgroup: u32) -> u32 {
    extent.div_ceil(workgroup)
}

/// Aspect-preserving size whose longest edge is at most `max_dim` (never 0).
#[must_use]
fn scaled_max_edge_dims(width: u32, height: u32, max_dim: u32) -> (u32, u32) {
    let cap = max_dim.max(1);
    let longest = width.max(height).max(1);
    if longest <= cap {
        return (width.max(1), height.max(1));
    }
    let scale = |edge: u32| -> u32 {
        let scaled = u64::from(edge) * u64::from(cap) / u64::from(longest);
        u32::try_from(scaled).unwrap_or(cap).max(1)
    };
    (scale(width), scale(height))
}

/// Aspect-preserving size whose longest edge is at most [`READBACK_MAX_DIM`] (never 0).
#[must_use]
pub fn readback_dims(width: u32, height: u32) -> (u32, u32) {
    scaled_max_edge_dims(width, height, READBACK_MAX_DIM)
}

/// Aspect-preserving size whose longest edge is at most [`PRESENT_MAX_DIM`] (never 0) for
/// `Offscreen2d` canvas presentation.
#[must_use]
pub fn present_dims(width: u32, height: u32) -> (u32, u32) {
    scaled_max_edge_dims(width, height, PRESENT_MAX_DIM)
}

/// Half-resolution blur target dimensions (`W/2 × H/2`, clamped to `>= 1`) used for lazy
/// halation, anamorphic streak, diffusion, local tonemap, and dehaze passes.
#[must_use]
pub const fn blur_dims(width: u32, height: u32) -> (u32, u32) {
    let bw = width / 2;
    let bh = height / 2;
    (if bw > 0 { bw } else { 1 }, if bh > 0 { bh } else { 1 })
}

/// Whether `recipe` enables any effect that samples the half-resolution blurred texture.
#[must_use]
pub fn recipe_needs_blur(recipe: &FilmRecipe) -> bool {
    let eps = crate::color_science::LENS_OPTICS_EPSILON;
    recipe.halation_amount > 0.0
        || recipe.has_active_optical_mist()
        || recipe.flare_anamorphic_streak > 0.0
        || recipe.local_tonemap_strength > 0.0
        || recipe.diffusion_amount > eps
        || recipe.dehaze_amount.abs() > eps
}

/// Whether `recipe` enables any viewfinder overlay that alters the graded output pixels
/// (requiring an overlay-free compute pass for accurate scope readback).
#[must_use]
pub fn recipe_has_preview_overlays(recipe: &FilmRecipe) -> bool {
    recipe.has_any_monitoring_overlay()
}

/// Row pitch of an `Rgba8Unorm` texture-to-buffer copy (`width * 4`, padded to 256 bytes).
#[must_use]
pub const fn padded_bytes_per_row(width: u32) -> u32 {
    (width * RGBA8_BYTES_PER_PIXEL).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT)
}

/// Byte size of one padded frame region in the readback buffer.
#[must_use]
pub fn readback_frame_bytes(width: u32, height: u32) -> u64 {
    u64::from(padded_bytes_per_row(width)) * u64::from(height)
}

/// Pixel width and height of a 2D readback or presentation target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadbackExtent {
    /// Width in pixels (`>= 1`).
    pub width: u32,
    /// Height in pixels (`>= 1`).
    pub height: u32,
}

impl ReadbackExtent {
    /// Constructs a [`ReadbackExtent`] from `(width, height)`.
    #[must_use]
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

/// Total byte size of the 3-slot mappable readback buffer (`2` scope slots + `1` present slot).
#[must_use]
pub fn readback_buffer_bytes(scope: ReadbackExtent, present: ReadbackExtent) -> u64 {
    readback_frame_bytes(scope.width, scope.height) * 2
        + readback_frame_bytes(present.width, present.height)
}

/// Even-pixel alignment step for scaled web camera dimensions (`2×2` Bayer quads).
pub const WEB_DIMENSION_ALIGNMENT: u32 = 2;

/// Minimum scaled web camera dimension in pixels.
pub const MIN_WEB_SCALED_DIMENSION: u32 = 2;

/// What a GPU readback submission copies out of the viewfinder targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadbackKind {
    /// Downscaled `ungraded` + `graded8` frames for scopes, AWB, and rangefinder (`Surface` presenter).
    ScopesOnly,
    /// Only the `present8` canvas frame for 2D `<canvas>` presentation (`Offscreen2d` on non-scope frames).
    PresentOnly,
    /// Both scope frames (`ungraded` + `graded8`) and `present8` (`Offscreen2d` on scope frames).
    ScopesAndPresent,
}

impl ReadbackKind {
    /// Whether this readback includes the `ungraded` and `graded8` scope frames.
    #[must_use]
    pub const fn includes_scopes(self) -> bool {
        matches!(self, Self::ScopesOnly | Self::ScopesAndPresent)
    }

    /// Whether this readback includes the `present8` 2D canvas frame.
    #[must_use]
    pub const fn includes_present(self) -> bool {
        matches!(self, Self::PresentOnly | Self::ScopesAndPresent)
    }

    /// Byte range within the 3-slot readback buffer written and mapped for this [`ReadbackKind`].
    #[must_use]
    pub fn mapped_byte_range(
        self,
        scope: ReadbackExtent,
        present: ReadbackExtent,
    ) -> core::ops::Range<u64> {
        let scope_bytes = readback_frame_bytes(scope.width, scope.height);
        let two_scopes = scope_bytes * 2;
        let total_bytes = two_scopes + readback_frame_bytes(present.width, present.height);
        match self {
            Self::ScopesOnly => 0..two_scopes,
            Self::PresentOnly => two_scopes..total_bytes,
            Self::ScopesAndPresent => 0..total_bytes,
        }
    }
}

/// Whether a `GPUAdapterInfo.architecture` string identifies a software WebGPU adapter.
#[must_use]
pub fn is_software_adapter_architecture(arch: &str) -> bool {
    arch.trim().eq_ignore_ascii_case(SWIFTSHADER_ARCH)
}

/// Whether frame `frame_index` should issue a new scope readback.
#[must_use]
pub const fn is_readback_due(frame_index: u64) -> bool {
    frame_index.is_multiple_of(READBACK_INTERVAL_FRAMES)
}

/// Chooses the [`ReadbackKind`] for `frame_index` (`None` on hardware surfaces between scope frames).
#[must_use]
pub const fn plan_readback(frame_index: u64, offscreen_2d: bool) -> Option<ReadbackKind> {
    match (is_readback_due(frame_index), offscreen_2d) {
        (true, true) => Some(ReadbackKind::ScopesAndPresent),
        (true, false) => Some(ReadbackKind::ScopesOnly),
        (false, true) => Some(ReadbackKind::PresentOnly),
        (false, false) => None,
    }
}

/// Scales `(source_width, source_height)` to fit within `max_dimension` while preserving aspect
/// ratio and aligning both edges to [`WEB_DIMENSION_ALIGNMENT`].
#[must_use]
pub fn compute_scaled_dimensions(
    source_width: u32,
    source_height: u32,
    max_dimension: u32,
) -> (u32, u32) {
    let cap = max_dimension.max(MIN_WEB_SCALED_DIMENSION);
    if source_width == 0 || source_height == 0 {
        return (cap, cap);
    }
    let scale_edge = |other: u32, clamped: u32, primary: u32| -> u32 {
        let scaled =
            (u64::from(other) * u64::from(clamped) + u64::from(primary / 2)) / u64::from(primary);
        u32::try_from(scaled).unwrap_or(cap)
    };
    let (raw_w, raw_h) = if source_width >= source_height {
        let w = source_width.min(cap);
        (w, scale_edge(source_height, w, source_width))
    } else {
        let h = source_height.min(cap);
        (scale_edge(source_width, h, source_height), h)
    };
    let align = |dim: u32| -> u32 {
        ((dim / WEB_DIMENSION_ALIGNMENT) * WEB_DIMENSION_ALIGNMENT)
            .clamp(MIN_WEB_SCALED_DIMENSION, cap)
    };
    (align(raw_w), align(raw_h))
}

/// Strips alpha from tightly-packed `RGBA8` pixels (`width * height * 4` bytes), returning `RGB8`.
///
/// # Errors
///
/// Returns a message when `rgba` is shorter than `width * height * 4` bytes.
pub fn pack_rgba8_to_rgb8(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    unpad_rgba_rows_to_rgb(rgba, width, height, width * RGBA8_BYTES_PER_PIXEL)
}

fn validate_padded_rgba_rows(
    padded: &[u8],
    width: u32,
    height: u32,
    bytes_per_row: u32,
) -> Result<(usize, usize, usize, usize), String> {
    let row_pitch = usize::try_from(bytes_per_row).map_err(|err| err.to_string())?;
    let row_pixels = usize::try_from(width).map_err(|err| err.to_string())?;
    let rows = usize::try_from(height).map_err(|err| err.to_string())?;
    let rgba_row_bytes = row_pixels * RGBA8_BYTES_PER_PIXEL as usize;
    let required = row_pitch * rows;
    if padded.len() < required || rgba_row_bytes > row_pitch {
        return Err(format!(
            "readback region holds {} bytes, {width}x{height} at pitch {bytes_per_row} needs {required}",
            padded.len()
        ));
    }
    Ok((row_pitch, row_pixels, rows, rgba_row_bytes))
}

/// Drops row padding and alpha from a mapped `Rgba8Unorm` copy, returning packed RGB.
///
/// # Errors
///
/// Returns a message when `padded` is shorter than `height` rows of `bytes_per_row`.
pub fn unpad_rgba_rows_to_rgb(
    padded: &[u8],
    width: u32,
    height: u32,
    bytes_per_row: u32,
) -> Result<Vec<u8>, String> {
    let (row_pitch, row_pixels, rows, rgba_row_bytes) =
        validate_padded_rgba_rows(padded, width, height, bytes_per_row)?;
    let mut rgb = Vec::with_capacity(row_pixels * rows * RGB_BYTES_PER_PIXEL);
    for row in padded.chunks_exact(row_pitch).take(rows) {
        for texel in row[..rgba_row_bytes].as_chunks::<4>().0 {
            rgb.extend_from_slice(&texel[..RGB_BYTES_PER_PIXEL]);
        }
    }
    Ok(rgb)
}

/// Drops row padding from a mapped `Rgba8Unorm` copy, returning packed RGBA8.
///
/// # Errors
///
/// Returns a message when `padded` is shorter than `height` rows of `bytes_per_row`.
pub fn unpad_rgba_rows(
    padded: &[u8],
    width: u32,
    height: u32,
    bytes_per_row: u32,
) -> Result<Vec<u8>, String> {
    let (row_pitch, _, rows, rgba_row_bytes) =
        validate_padded_rgba_rows(padded, width, height, bytes_per_row)?;
    let mut rgba = Vec::with_capacity(rgba_row_bytes * rows);
    for row in padded.chunks_exact(row_pitch).take(rows) {
        rgba.extend_from_slice(&row[..rgba_row_bytes]);
    }
    Ok(rgba)
}

#[cfg(test)]
mod tests;
