//! Rust Single Source of Truth for selective copy/paste merging across 3-layer
//! [`PhotoEditDocument`]s (replacing duplicated Dart field-copy lists).
//!
//! `negative_scan_inversion` and `negative_scan_config` are **strictly excluded** from look copy
//! so pasting a grade from a scanned film negative onto a digital RAW never inverts the target.

use serde::{Deserialize, Serialize};

use super::{PhotoEditDocument, modifiers::ModifierId};

/// Layer-accurate categories selectable in Darkroom selective copy/paste.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RecipeCopyCategory {
    /// Layer 2 base emulsion stock, matrix, tonemap, curves, 8-band HSL, split tone & 3-way wheels.
    FilmStockAndColor,
    /// Layer 3 stackable filters & darkroom modifiers (grain, mist, halation, toner, border, etc.).
    FiltersAndEffects,
    /// Layer 1 scene exposure, highlight/shadow recovery, local tone, and white balance.
    ExposureAndWb,
    /// Layer 1 sensor denoise, sharpening, capture detail, defringe, moire, and lens correction.
    DenoiseAndSharpening,
    /// Layer 1 `POINT COLOR` (`color_slices`) selective OKLCH picks.
    PointColor,
    /// Layer 1 framing mask, anamorphic desqueeze, horizon roll, and perspective keystone tilt.
    GeometryAndCrop,
    /// Layer 1 guided-filter / gradient / radial / luma local adjustment mask layers.
    LocalMasks,
    /// Layer 1 non-destructive spot / dust healing strokes.
    SpotHeals,
}

impl RecipeCopyCategory {
    /// Returns all 8 canonical copy/paste categories in UI display order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::FilmStockAndColor,
            Self::FiltersAndEffects,
            Self::ExposureAndWb,
            Self::DenoiseAndSharpening,
            Self::PointColor,
            Self::GeometryAndCrop,
            Self::LocalMasks,
            Self::SpotHeals,
        ]
    }
}

/// Merges the selected [`RecipeCopyCategory`] slices from `source` onto `target`.
///
/// Transient preview visualization flags (`isolate_range_preview`, `show_mask_overlay`) are always
/// stripped from copied slices/masks, and `negative_scan_inversion` / `negative_scan_config` are
/// never copied across photos.
#[must_use]
pub fn merge_documents_selective(
    target: &PhotoEditDocument,
    source: &PhotoEditDocument,
    categories: &[RecipeCopyCategory],
) -> PhotoEditDocument {
    let mut out = target.clone();
    for &category in categories {
        match category {
            RecipeCopyCategory::FilmStockAndColor => {
                out.stock = source.stock.clone();
                out.color_curves.clone_from(&source.color_curves);
                out.dehaze_mode = source.dehaze_mode;
                out.local_contrast_mode = source.local_contrast_mode;
                out.local_laplacian_config = source.local_laplacian_config;
            }
            RecipeCopyCategory::FiltersAndEffects => {
                let mut next_id = 1_u64;
                out.modifiers = source
                    .modifiers
                    .iter()
                    .map(|m| {
                        let mut copy = m.sanitized();
                        copy.id = ModifierId::new(next_id);
                        next_id += 1;
                        copy
                    })
                    .collect();
                out.next_modifier_id = next_id;
            }
            RecipeCopyCategory::ExposureAndWb => {
                out.negative.smart_awb = source.negative.smart_awb;
                out.negative.temperature = source.negative.temperature;
                out.negative.tint = source.negative.tint;
                out.negative.smart_exposure = source.negative.smart_exposure;
                out.negative.exposure_compensation = source.negative.exposure_compensation;
                out.negative.shadow_lift = source.negative.shadow_lift;
                out.negative.highlight_rolloff = source.negative.highlight_rolloff;
                out.negative.highlight_reconstruct = source.negative.highlight_reconstruct;
                out.negative.hdr_intensity = source.negative.hdr_intensity;
                out.negative.local_tonemap_strength = source.negative.local_tonemap_strength;
                out.stock.default_exposure_ev = source.stock.default_exposure_ev;
                out.stock.awb_shift_kelvin = source.stock.awb_shift_kelvin;
                out.stock.awb_shift_tint = source.stock.awb_shift_tint;
                out.stock.hdr_headroom = source.stock.hdr_headroom;
            }
            RecipeCopyCategory::DenoiseAndSharpening => {
                out.negative.denoise_luma = source.negative.denoise_luma;
                out.negative.denoise_chroma = source.negative.denoise_chroma;
                out.negative.sharpening = source.negative.sharpening;
                out.negative.capture_sharpening = source.negative.capture_sharpening;
                out.negative.defringe_amount = source.negative.defringe_amount;
                out.negative.moire_suppression = source.negative.moire_suppression;
                out.negative.chromatic_aberration_amount =
                    source.negative.chromatic_aberration_amount;
                out.negative.lens_distortion_amount = source.negative.lens_distortion_amount;
                out.negative.lens_distortion_k2 = source.negative.lens_distortion_k2;
                out.negative.lens_correction = source.negative.lens_correction;
            }
            RecipeCopyCategory::PointColor => {
                out.negative.color_slices = source
                    .negative
                    .color_slices
                    .iter()
                    .copied()
                    .map(|mut slice| {
                        slice.isolate_range_preview = false;
                        slice
                    })
                    .collect();
            }
            RecipeCopyCategory::GeometryAndCrop => {
                out.negative.framing_mask = source.negative.framing_mask;
                out.negative.framing_mask_mode = source.negative.framing_mask_mode;
                out.negative.desqueeze_ratio = source.negative.desqueeze_ratio;
                out.negative.horizon_roll_deg = source.negative.horizon_roll_deg;
                out.negative.keystone_pitch = source.negative.keystone_pitch;
                out.negative.keystone_yaw = source.negative.keystone_yaw;
            }
            RecipeCopyCategory::LocalMasks => {
                out.negative.local_layers = source
                    .negative
                    .local_layers
                    .iter()
                    .cloned()
                    .map(|mut layer| {
                        layer.show_mask_overlay = false;
                        layer
                    })
                    .collect();
                out.graduated_nd = source.graduated_nd;
            }
            RecipeCopyCategory::SpotHeals => {
                out.negative
                    .spot_heals
                    .clone_from(&source.negative.spot_heals);
            }
        }
    }
    out
}
