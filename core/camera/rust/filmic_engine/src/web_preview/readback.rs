//! Asynchronous WebGPU scope/canvas readback unpacking and `#[wasm_bindgen]` byte-packing helpers.

use wasm_bindgen::prelude::*;

use super::{
    plan::{
        ReadbackExtent, ReadbackKind, compute_scaled_dimensions, pack_rgba8_to_rgb8,
        padded_bytes_per_row, readback_frame_bytes, unpad_rgba_rows, unpad_rgba_rows_to_rgb,
    },
    renderer::WebPreviewError,
};
use crate::scopes::encode_rgb_to_bmp;

/// Lifecycle of the single in-flight scope readback buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ReadbackStatus {
    Idle,
    InFlight,
    Mapped,
    /// `mapAsync` rejected, with the browser's reason.
    Failed(String),
}

/// Unpacked `(ungraded_rgb, graded_rgb)` scope buffers.
pub(super) type ScopeRgbPair = (Vec<u8>, Vec<u8>);

/// Unpacked readback payload: optional scope frames and optional 2D canvas RGBA frame.
pub(super) type UnpackedReadback = (Option<WebPreviewReadback>, Option<(u32, u32, Vec<u8>)>);

/// A submitted readback copy waiting for `mapAsync`.
#[derive(Debug)]
pub(super) struct PendingReadback {
    pub(super) buffer: wgpu::Buffer,
    pub(super) scope: ReadbackExtent,
    pub(super) present: ReadbackExtent,
    pub(super) kind: ReadbackKind,
}

impl PendingReadback {
    /// Copies mapped frames out and unmaps the buffer.
    pub(super) fn read(self) -> Result<UnpackedReadback, WebPreviewError> {
        let unpacked = self.unpack();
        self.buffer.unmap();
        let (scopes, present_rgba) = unpacked.map_err(WebPreviewError::Readback)?;
        let readback = scopes.map(|(ungraded_rgb, graded_rgb)| {
            WebPreviewReadback::new(
                self.scope.width,
                self.scope.height,
                graded_rgb,
                ungraded_rgb,
            )
        });
        let present = present_rgba.map(|rgba| (self.present.width, self.present.height, rgba));
        Ok((readback, present))
    }

    pub(super) fn unpack(&self) -> Result<(Option<ScopeRgbPair>, Option<Vec<u8>>), String> {
        let scope_frame_bytes =
            usize::try_from(readback_frame_bytes(self.scope.width, self.scope.height))
                .map_err(|err| err.to_string())?;
        let scope_pitch = padded_bytes_per_row(self.scope.width);
        let present_pitch = padded_bytes_per_row(self.present.width);
        let byte_range = self.kind.mapped_byte_range(self.scope, self.present);
        let mapped = self
            .buffer
            .get_mapped_range(byte_range)
            .map_err(|err| err.to_string())?;
        match self.kind {
            ReadbackKind::ScopesOnly => {
                let (ungraded, graded) = mapped.split_at(scope_frame_bytes);
                let scopes = (
                    unpad_rgba_rows_to_rgb(
                        ungraded,
                        self.scope.width,
                        self.scope.height,
                        scope_pitch,
                    )?,
                    unpad_rgba_rows_to_rgb(
                        graded,
                        self.scope.width,
                        self.scope.height,
                        scope_pitch,
                    )?,
                );
                Ok((Some(scopes), None))
            }
            ReadbackKind::PresentOnly => {
                let present = unpad_rgba_rows(
                    &mapped,
                    self.present.width,
                    self.present.height,
                    present_pitch,
                )?;
                Ok((None, Some(present)))
            }
            ReadbackKind::ScopesAndPresent => {
                let (ungraded, rest) = mapped.split_at(scope_frame_bytes);
                let (graded, present) = rest.split_at(scope_frame_bytes);
                let scopes = (
                    unpad_rgba_rows_to_rgb(
                        ungraded,
                        self.scope.width,
                        self.scope.height,
                        scope_pitch,
                    )?,
                    unpad_rgba_rows_to_rgb(
                        graded,
                        self.scope.width,
                        self.scope.height,
                        scope_pitch,
                    )?,
                );
                let present_rgba = unpad_rgba_rows(
                    present,
                    self.present.width,
                    self.present.height,
                    present_pitch,
                )?;
                Ok((Some(scopes), Some(present_rgba)))
            }
        }
    }
}

/// Downscaled frames for scopes, white balance and the rangefinder patch.
#[wasm_bindgen]
#[derive(Debug)]
pub struct WebPreviewReadback {
    width: u32,
    height: u32,
    graded_rgb: Vec<u8>,
    ungraded_rgb: Vec<u8>,
}

impl WebPreviewReadback {
    pub(super) const fn new(
        width: u32,
        height: u32,
        graded_rgb: Vec<u8>,
        ungraded_rgb: Vec<u8>,
    ) -> Self {
        Self {
            width,
            height,
            graded_rgb,
            ungraded_rgb,
        }
    }
}

#[wasm_bindgen]
impl WebPreviewReadback {
    /// Readback width in pixels.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Readback height in pixels.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Graded frame (overlays off), packed RGB.
    #[wasm_bindgen(getter, js_name = gradedRgb)]
    #[must_use]
    pub fn graded_rgb(&self) -> js_sys::Uint8Array {
        js_sys::Uint8Array::from(self.graded_rgb.as_slice())
    }

    /// Ungraded camera frame, packed RGB.
    #[wasm_bindgen(getter, js_name = ungradedRgb)]
    #[must_use]
    pub fn ungraded_rgb(&self) -> js_sys::Uint8Array {
        js_sys::Uint8Array::from(self.ungraded_rgb.as_slice())
    }

    /// Graded frame as a top-down 24-bit BMP, encoded lazily on demand.
    #[wasm_bindgen(getter, js_name = gradedBmp)]
    #[must_use]
    pub fn graded_bmp(&self) -> Vec<u8> {
        encode_rgb_to_bmp(&self.graded_rgb, self.width, self.height)
    }

    /// Ungraded camera frame as a top-down 24-bit BMP, encoded lazily on demand.
    #[wasm_bindgen(getter, js_name = ungradedBmp)]
    #[must_use]
    pub fn ungraded_bmp(&self) -> Vec<u8> {
        encode_rgb_to_bmp(&self.ungraded_rgb, self.width, self.height)
    }
}

/// Scales `(source_width, source_height)` to fit within `max_dimension` while preserving aspect
/// ratio and aligning both edges to even pixels.
#[wasm_bindgen(js_name = computeScaledDimensions)]
#[must_use]
pub fn wasm_compute_scaled_dimensions(
    source_width: u32,
    source_height: u32,
    max_dimension: u32,
) -> Vec<u32> {
    let (w, h) = compute_scaled_dimensions(source_width, source_height, max_dimension);
    vec![w, h]
}

/// Strips alpha from tightly-packed `RGBA8` pixels, returning packed `RGB8`.
///
/// # Errors
///
/// Rejects when `rgba` is shorter than `width * height * 4` bytes.
#[wasm_bindgen(js_name = packRgba8ToRgb8)]
pub fn wasm_pack_rgba8_to_rgb8(
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<js_sys::Uint8Array, JsError> {
    let rgb = pack_rgba8_to_rgb8(rgba, width, height).map_err(WebPreviewError::Readback)?;
    Ok(js_sys::Uint8Array::from(rgb.as_slice()))
}
