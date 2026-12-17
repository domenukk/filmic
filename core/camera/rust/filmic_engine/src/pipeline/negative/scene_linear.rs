//! Scene-linear RAW negative payload (`SceneLinearRawPayload`), `ActiveArea` sensor cropping,
//! and GPU/SIMD dispatchers for 3-pass `bayer_prepare_and_hlrecon`, WB-adaptive VST + 5-scale
//! `Y0U0V0` À-Trous wavelets (`denoise_vst_atrous`), and 4-iteration `capture_deconv_rl`.

#[cfg(test)]
use std::sync::Weak;
use std::{
    cell::Cell,
    sync::{Arc, Mutex},
};

use dng_io::{RawImage, RawImageData};
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use wide::f32x8;

pub use super::linear_raw_dng::{
    DecodedLinearRawDng, try_decode_linear_raw_dng, try_decode_linear_raw_dng_with_recipe,
};
use crate::{
    capture::transform::{PixelSize, TiffOrientation},
    constants::{CFA_CHANNELS, RGB_CHANNELS},
    cpu_reference::wavelet_denoise::{WaveletDenoiseConfig, cpu_denoise_vst_atrous_in_place},
    pipeline::{
        cfa::{BayerCfa, bayer_cfa_from_rawloader},
        dng_opcode::{
            DngColorCalibration, DngFixVignetteRadialOpcode, DngGainMapOpcode, DngNoiseModel,
            DngOpcodeLists, DngRadiometricExposure, DngStage3LensSpec, DngWarpFisheyeOpcode,
            DngWarpRectilinearOpcode, apply_opcode_list1_pre_black_cfa,
            apply_opcode_list3_linear_rgb,
        },
        grading::{
            ensure_compute_pipeline_ready, is_hardware_gpu_device, try_get_compute_pipeline,
        },
        raw::{
            BayerPrepareHlreconConfig, CaptureDeconvConfig, cpu_capture_deconv_rl_in_place,
            cpu_prepare_and_hlrecon_bayer,
            prepare_hlrecon::{
                cpu_prepare_and_hlrecon_bayer_with_noise_and_dpc,
                gpu_prepare_and_hlrecon_bayer_with_noise_and_dpc,
            },
            rawloader_rgbg_to_phase_slots,
        },
    },
};

const SIMD_LANES: usize = 8;
const U16_FULL_SCALE_F32: f32 = 65_535.0;
const EMPIRICAL_RING_SLOTS: usize = 16;
const FINGERPRINT_SAMPLES: usize = 16;
const FNV_OFFSET_BASIS_64: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME_64: u64 = 0x0100_0000_01B3;

#[derive(Clone, Copy)]
struct PendingPreCropNoise {
    active_w: usize,
    active_h: usize,
    shot_rgb: [f32; RGB_CHANNELS],
    read_rgb: [f32; RGB_CHANNELS],
}

#[derive(Clone, Copy)]
enum CachedEmpiricalNoiseKind {
    PreCropFull {
        shot_rgb: [f32; RGB_CHANNELS],
        read_rgb: [f32; RGB_CHANNELS],
    },
    MaskedReadVarOnly {
        read_var_rgb: [f32; RGB_CHANNELS],
    },
}

#[derive(Clone, Copy)]
struct CachedEmpiricalNoise {
    fingerprint: u64,
    kind: CachedEmpiricalNoiseKind,
}

struct EmpiricalNoiseRing {
    entries: [Option<CachedEmpiricalNoise>; EMPIRICAL_RING_SLOTS],
    next_idx: usize,
}

static EMPIRICAL_NOISE_RING: Mutex<EmpiricalNoiseRing> = Mutex::new(EmpiricalNoiseRing {
    entries: [None; EMPIRICAL_RING_SLOTS],
    next_idx: 0,
});

thread_local! {
    static PENDING_PRE_CROP_NOISE: Cell<Option<PendingPreCropNoise>> = const { Cell::new(None) };
}

fn fingerprint_cfa_f32(cfa_f32: &[f32]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS_64 ^ u64::try_from(cfa_f32.len()).unwrap_or(0);
    if cfa_f32.is_empty() {
        return hash;
    }
    let step = (cfa_f32.len() / FINGERPRINT_SAMPLES).max(1);
    for i in 0..FINGERPRINT_SAMPLES {
        let idx = (i * step).min(cfa_f32.len() - 1);
        hash ^= u64::from(cfa_f32[idx].to_bits());
        hash = hash.wrapping_mul(FNV_PRIME_64);
    }
    hash
}

fn insert_empirical_noise_in_ring(cfa_f32: &[f32], kind: CachedEmpiricalNoiseKind) {
    let fp = fingerprint_cfa_f32(cfa_f32);
    let mut ring = EMPIRICAL_NOISE_RING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let slot = ring.next_idx % EMPIRICAL_RING_SLOTS;
    ring.entries[slot] = Some(CachedEmpiricalNoise {
        fingerprint: fp,
        kind,
    });
    ring.next_idx = (slot + 1) % EMPIRICAL_RING_SLOTS;
}

fn record_empirical_noise_in_ring(
    cfa_f32: &[f32],
    shot_rgb: [f32; RGB_CHANNELS],
    read_rgb: [f32; RGB_CHANNELS],
) {
    insert_empirical_noise_in_ring(
        cfa_f32,
        CachedEmpiricalNoiseKind::PreCropFull { shot_rgb, read_rgb },
    );
}

pub(super) fn record_dng_masked_read_var_in_ring(
    cfa_f32: &[f32],
    read_var_rgb: [f32; RGB_CHANNELS],
) {
    insert_empirical_noise_in_ring(
        cfa_f32,
        CachedEmpiricalNoiseKind::MaskedReadVarOnly { read_var_rgb },
    );
}

fn lookup_empirical_noise_in_ring(cfa_f32: &[f32]) -> Option<CachedEmpiricalNoiseKind> {
    let fp = fingerprint_cfa_f32(cfa_f32);
    let ring = EMPIRICAL_NOISE_RING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    ring.entries
        .iter()
        .flatten()
        .find(|entry| entry.fingerprint == fp)
        .map(|entry| entry.kind)
}

fn extract_rawloader_bayer_levels(
    image: &RawImage,
) -> Option<(BayerCfa, [f32; CFA_CHANNELS], [f32; CFA_CHANNELS])> {
    if image.cpp != 1 {
        return None;
    }
    let Ok(cfa) = bayer_cfa_from_rawloader(&image.cfa) else {
        return None;
    };
    let mut bl = image.blacklevels;
    if bl[3] == 0 && bl[0] > 0 && bl[1] > 0 && bl[2] > 0 {
        bl[3] = bl[1];
    }
    let phase_blacks = rawloader_rgbg_to_phase_slots(cfa, bl.map(f32::from));
    let phase_whites = rawloader_rgbg_to_phase_slots(cfa, image.whitelevels.map(f32::from));
    Some((cfa, phase_blacks, phase_whites))
}

fn capture_pre_crop_empirical_noise(image: &RawImage) {
    let [top, right, bottom, left] = image.crops;
    let Some(active_w) = image
        .width
        .checked_sub(left)
        .and_then(|w| w.checked_sub(right))
        .filter(|&w| w > 0)
    else {
        return;
    };
    let Some(active_h) = image
        .height
        .checked_sub(top)
        .and_then(|h| h.checked_sub(bottom))
        .filter(|&h| h > 0)
    else {
        return;
    };
    let Some((cfa, phase_blacks, phase_whites)) = extract_rawloader_bayer_levels(image) else {
        return;
    };
    let RawImageData::Integer(ref samples) = image.data else {
        return;
    };
    if let Some((shot_rgb, read_rgb)) = DngNoiseModel::estimate_unclamped_bayer_u16_rgb(
        samples,
        (image.width, image.height),
        image.crops,
        cfa,
        (phase_blacks, phase_whites),
    ) {
        PENDING_PRE_CROP_NOISE.with(|cell| {
            cell.set(Some(PendingPreCropNoise {
                active_w,
                active_h,
                shot_rgb,
                read_rgb,
            }));
        });
    }
}

// Test-only Weak::ptr_eq compatibility list for `capture::exposure_match::tests` (zero raw
// pointers, zero ABA address reuse because `Weak` pins the allocation header, auto-pruned on use,
// and zero code/state compiled into production builds).
#[cfg(test)]
static TEST_WEAK_STAGE3_LENS: Mutex<Vec<(Weak<SceneLinearRawPayload>, DngStage3LensSpec)>> =
    Mutex::new(Vec::new());

/// Legacy test compatibility hook attaching Stage-3 lens opcodes to an already-wrapped `Arc`;
/// production paths embed `calibration.stage3_lens` directly by value on [`SceneLinearRawPayload`].
#[cfg(test)]
pub(crate) fn register_post_demosaic_lens_opcodes(
    sl: &Arc<SceneLinearRawPayload>,
    vignette_3: &[DngFixVignetteRadialOpcode],
    warp_3: &[DngWarpRectilinearOpcode],
) {
    let spec = DngStage3LensSpec::from_slices(vignette_3, warp_3, &[]);
    if spec.is_empty() {
        return;
    }
    let weak = Arc::downgrade(sl);
    let mut list = TEST_WEAK_STAGE3_LENS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    list.retain(|(w, _)| w.strong_count() > 0 && !Weak::ptr_eq(w, &weak));
    list.push((weak, spec));
}

#[cfg(test)]
fn lookup_test_weak_stage3_lens(sl: &Arc<SceneLinearRawPayload>) -> Option<DngStage3LensSpec> {
    let probe = Arc::downgrade(sl);
    let mut list = TEST_WEAK_STAGE3_LENS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    list.retain(|(w, _)| w.strong_count() > 0);
    list.iter()
        .find(|(w, _)| Weak::ptr_eq(w, &probe))
        .map(|(_, spec)| *spec)
}

/// Compatibility helper for proxy builders that already cloned `calibration: src_sl.calibration`
/// (which carries `stage3_lens` and `radiometric_exposure` directly by value in production).
#[cfg(not(test))]
pub(crate) const fn clone_oriented_post_demosaic_lens_opcodes(
    _src_sl: &Arc<SceneLinearRawPayload>,
    _dst_sl: &Arc<SceneLinearRawPayload>,
    _orientation: TiffOrientation,
) {
}

#[cfg(test)]
pub(crate) fn clone_oriented_post_demosaic_lens_opcodes(
    src_sl: &Arc<SceneLinearRawPayload>,
    dst_sl: &Arc<SceneLinearRawPayload>,
    orientation: TiffOrientation,
) {
    if src_sl.calibration.stage3_lens.is_empty()
        && let Some(spec) = lookup_test_weak_stage3_lens(src_sl)
    {
        let oriented = spec.transformed_for_orientation(dng_io::DngOrientation::from(orientation));
        let weak = Arc::downgrade(dst_sl);
        let mut list = TEST_WEAK_STAGE3_LENS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        list.retain(|(w, _)| w.strong_count() > 0 && !Weak::ptr_eq(w, &weak));
        list.push((weak, oriented));
    }
}

impl SceneLinearRawPayload {
    /// Constructs a [`SceneLinearRawPayload`] embedding radiometric exposure, source DNG
    /// orientation, and post-demosaic Stage-3 lens opcodes directly by value without global state.
    #[must_use]
    pub fn with_embedded_metadata(
        cfa_f32: Vec<f32>,
        mut calibration: DngColorCalibration,
        opcode_list_3: Vec<DngGainMapOpcode>,
        vignette_3: &[DngFixVignetteRadialOpcode],
        warp_3: &[DngWarpRectilinearOpcode],
        fisheye_3: &[DngWarpFisheyeOpcode],
        exposure: Option<DngRadiometricExposure>,
    ) -> Self {
        let lens = DngStage3LensSpec::from_slices(vignette_3, warp_3, fisheye_3);
        if !lens.is_empty() {
            calibration.stage3_lens = lens;
        }
        if exposure.is_some() {
            calibration.radiometric_exposure = exposure;
        }
        Self {
            cfa_f32,
            calibration,
            opcode_list_3,
        }
    }

    /// Attaches DNG 1.6 `WarpRectilinear2` opcodes (`OpcodeList2`/`OpcodeList3`) onto this
    /// payload's embedded [`DngStage3LensSpec`].
    #[must_use]
    pub fn with_warp_rectilinear2(mut self, warp2: &[dng_io::DngWarpRectilinear2Opcode]) -> Self {
        if !warp2.is_empty() {
            self.calibration.stage3_lens =
                self.calibration.stage3_lens.with_warp_rectilinear2(warp2);
        }
        self
    }

    /// Attaches post-demosaic `OpcodeList3` `TrimBounds` opcodes onto this payload's embedded
    /// [`DngStage3LensSpec`].
    #[must_use]
    pub fn with_trim_bounds_3(mut self, trims: &[dng_io::DngTrimBoundsOpcode]) -> Self {
        if !trims.is_empty() {
            self.calibration.stage3_lens = self.calibration.stage3_lens.with_trim_bounds_3(trims);
        }
        self
    }

    /// Returns the embedded per-frame radiometric exposure (`ISO`, `t`, `N`), if present.
    #[inline]
    #[must_use]
    pub const fn radiometric_exposure(&self) -> Option<DngRadiometricExposure> {
        self.calibration.radiometric_exposure
    }

    /// Returns the embedded source DNG [`TiffOrientation`].
    #[must_use]
    pub fn source_orientation(&self) -> TiffOrientation {
        TiffOrientation::from_tag_value(self.calibration.source_orientation.tag_value())
            .unwrap_or(TiffOrientation::TopLeft)
    }

    /// Returns `true` when post-demosaic `OpcodeList3` `GainMap`, `FixVignetteRadial`,
    /// `WarpRectilinear`, `WarpFisheye`, or `TrimBounds` opcodes are embedded directly on `self`.
    #[inline]
    #[must_use]
    pub fn has_post_demosaic_opcodes(&self) -> bool {
        !self.opcode_list_3.is_empty()
            || !self.calibration.stage3_lens.is_empty()
            || self.calibration.stage3_lens.trim_bounds().is_some()
    }

    /// Returns `true` when post-demosaic `OpcodeList3` `GainMap`, `FixVignetteRadial`,
    /// `WarpRectilinear`, `WarpFisheye`, or `TrimBounds` opcodes are attached to `this`.
    #[must_use]
    pub fn has_post_demosaic_opcodes_arc(this: &Arc<Self>) -> bool {
        Self::has_active_post_demosaic_opcodes_arc(this, true)
    }

    /// Returns `true` when any post-demosaic opcode attached to `this` is active under
    /// `apply_lens_warp` (calibrated `OpcodeList3` `GainMap`s and `TrimBounds` always apply;
    /// geometric `stage3_lens` warps apply only when `apply_lens_warp` is `true`).
    #[must_use]
    pub fn has_active_post_demosaic_opcodes_arc(this: &Arc<Self>, apply_lens_warp: bool) -> bool {
        if !this.opcode_list_3.is_empty() || this.calibration.stage3_lens.trim_bounds().is_some() {
            return true;
        }
        if !apply_lens_warp {
            return false;
        }
        #[cfg(test)]
        {
            !this.calibration.stage3_lens.is_empty() || lookup_test_weak_stage3_lens(this).is_some()
        }
        #[cfg(not(test))]
        {
            !this.calibration.stage3_lens.is_empty()
        }
    }

    /// Evaluates post-demosaic `OpcodeList3` `GainMap`, `FixVignetteRadial`, `WarpRectilinear`,
    /// and `WarpFisheye` opcodes in place on a full-frame 3-channel linear camera RGB plane.
    pub fn apply_post_demosaic_opcodes_arc(
        this: &Arc<Self>,
        width: usize,
        height: usize,
        cam_rgb: &mut [[f32; RGB_CHANNELS]],
    ) {
        Self::apply_post_demosaic_opcodes_with_policy(this, width, height, cam_rgb, true);
    }

    /// Like [`Self::apply_post_demosaic_opcodes_arc`], honoring `apply_lens_warp` so recipes
    /// with `lens_correction` disabled preserve native lens geometry while still applying
    /// calibrated sensor `GainMap`s.
    pub fn apply_post_demosaic_opcodes_with_policy(
        this: &Arc<Self>,
        width: usize,
        height: usize,
        cam_rgb: &mut [[f32; RGB_CHANNELS]],
        apply_lens_warp: bool,
    ) {
        apply_opcode_list3_linear_rgb(&this.opcode_list_3, width, height, cam_rgb);
        Self::apply_stage3_lens_with_policy(this, width, height, cam_rgb, apply_lens_warp);
    }

    /// Applies Stage-3 normalized-coordinate lens opcodes (`FixVignetteRadial`, `WarpRectilinear`,
    /// `WarpFisheye`) without re-applying full-resolution `OpcodeList3` `GainMap` bounds, used by
    /// superpixel preview reduction after scaled `GainMap` sampling.
    pub(crate) fn apply_stage3_lens_with_policy(
        this: &Arc<Self>,
        width: usize,
        height: usize,
        cam_rgb: &mut [[f32; RGB_CHANNELS]],
        apply_lens_warp: bool,
    ) {
        if apply_lens_warp {
            if this.calibration.stage3_lens.is_empty() {
                #[cfg(test)]
                if let Some(spec) = lookup_test_weak_stage3_lens(this) {
                    spec.apply_to_rgb_f32(width, height, cam_rgb);
                }
            } else {
                this.calibration
                    .stage3_lens
                    .apply_to_rgb_f32(width, height, cam_rgb);
            }
        }
    }

    /// Resolves a WB-scaled empirical [`DngNoiseModel`] for unprofiled camera RAWs lacking DNG tag
    /// `0xC761` (`NoiseProfile`), preferring pre-crop optical-black + intra-quad estimates captured
    /// before [`crop_raw_image_to_active_area`] and falling back to active-mosaic intra-quad estimation.
    #[must_use]
    pub fn resolve_empirical_noise_model(
        &self,
        size: PixelSize,
        cfa: BayerCfa,
        iso: u32,
    ) -> DngNoiseModel {
        match lookup_empirical_noise_in_ring(&self.cfa_f32) {
            Some(CachedEmpiricalNoiseKind::PreCropFull { shot_rgb, read_rgb }) => {
                DngNoiseModel::from_empirical_rgb_and_iso(shot_rgb, read_rgb, iso)
                    .with_wb_gains(self.calibration.wb_gains)
            }
            Some(CachedEmpiricalNoiseKind::MaskedReadVarOnly { read_var_rgb }) => {
                DngNoiseModel::estimate_from_unprofiled_bayer_f32_with_ob(
                    &self.cfa_f32,
                    (size.width as usize, size.height as usize),
                    cfa,
                    self.calibration.wb_gains,
                    Some(read_var_rgb),
                    iso,
                )
                .with_wb_gains(self.calibration.wb_gains)
            }
            None => DngNoiseModel::estimate_from_unprofiled_bayer_f32(
                &self.cfa_f32,
                (size.width as usize, size.height as usize),
                cfa,
                self.calibration.wb_gains,
                iso,
            )
            .with_wb_gains(self.calibration.wb_gains),
        }
    }
}

/// Runs `GainMap`-aware highlight reconstruction (`HlreconMode::OpposedOnly` local cube-root
/// opposed for `< 42×42 px` specular highlights, full `L0..L8` chrominance pyramid for wide blown
/// clusters) via hardware GPU (when available) or `wide::f32x8` SIMD CPU on an already-normalized,
/// white-balanced `f32` Bayer mosaic (closing the float / delta-black-level DNG bypass).
#[must_use]
pub(super) fn run_hlrecon_on_prepared_bayer_f32_gpu_or_cpu(
    prep_cfa_f32: &[f32],
    (width, height): (usize, usize),
    cfa: BayerCfa,
    wb_gains: [f32; RGB_CHANNELS],
    opcode_list_2: &[DngGainMapOpcode],
    hlrecon: raw_develop::HlreconConfig,
) -> Vec<f32> {
    if hlrecon.mode == raw_develop::HlreconMode::Off {
        return prep_cfa_f32.to_vec();
    }
    let mut pyr_cfg = raw_develop::HlreconPyramidConfig::bayer(width, height, cfa, wb_gains)
        .with_hlrecon(hlrecon);
    let packed_gm = if opcode_list_2.is_empty() {
        None
    } else {
        dng_io::pack_dng_gain_maps_for_gpu(opcode_list_2, width, height)
    };
    let has_clipped = if opcode_list_2.is_empty() || packed_gm.is_some() {
        pyr_cfg.has_clipped_highlights_with_gain_map(prep_cfa_f32, packed_gm.as_ref(), 0)
    } else {
        pyr_cfg.has_clipped_highlights_with_opcodes(prep_cfa_f32, opcode_list_2)
    };
    if !has_clipped {
        return prep_cfa_f32.to_vec();
    }
    if pyr_cfg.hlrecon.mode == raw_develop::HlreconMode::AutoPyramid {
        let has_wide = if opcode_list_2.is_empty() || packed_gm.is_some() {
            pyr_cfg.has_wide_clipped_cluster_with_gain_map(prep_cfa_f32, packed_gm.as_ref(), 0)
        } else {
            pyr_cfg.has_wide_clipped_cluster_with_opcodes(prep_cfa_f32, opcode_list_2)
        };
        if !has_wide {
            pyr_cfg.hlrecon.mode = raw_develop::HlreconMode::OpposedOnly;
        }
    }
    if opcode_list_2.is_empty() || packed_gm.is_some() {
        ensure_compute_pipeline_ready();
        if let Some((pipeline, backend)) = try_get_compute_pipeline()
            && is_hardware_gpu_device(pipeline.device())
        {
            match pipeline.reconstruct_highlights_pyramid_with_gain_map_and_limit(
                &pyr_cfg,
                prep_cfa_f32,
                packed_gm.as_ref(),
                pipeline.effective_max_storage_binding_bytes(),
            ) {
                Ok(gpu_out) => return gpu_out,
                Err(err) => log::warn!(
                    "GPU highlight recon on prepared float Bayer CFA failed on {backend} ({width}x{height}), falling back to CPU: {err}"
                ),
            }
        }
    }
    pyr_cfg.reconstruct_pyramid_cpu_with_opcodes(prep_cfa_f32, opcode_list_2)
}

/// Unbounded scene-linear camera CFA payload (`Arc`-shared on [`super::RawMosaic`] &
/// [`super::AlignedMosaic`] so cloning is $O(1)$).
#[derive(Debug, Clone)]
pub struct SceneLinearRawPayload {
    /// Unbounded scene-linear `f32` CFA samples (`width * height`, preserving `< 0.0` zero-mean
    /// shadow read noise and `> 1.0` `GainMap` + Opposed Highlight Reconstruction headroom).
    pub cfa_f32: Vec<f32>,
    /// Solved camera color calibration (`cam_to_rec2020_d65`, `cam_to_xyz_d50`, `wb_gains`, `baseline_exposure_gain`).
    pub calibration: DngColorCalibration,
    /// Post-demosaic `OpcodeList3` (`0xC74E`) `GainMap` opcodes applied to 3-channel linear camera RGB.
    pub opcode_list_3: Vec<DngGainMapOpcode>,
}

impl PartialEq for SceneLinearRawPayload {
    fn eq(&self, other: &Self) -> bool {
        self.calibration == other.calibration
            && self.opcode_list_3 == other.opcode_list_3
            && self.cfa_f32.len() == other.cfa_f32.len()
            && self
                .cfa_f32
                .iter()
                .zip(&other.cfa_f32)
                .all(|(a, b)| a.to_bits() == b.to_bits())
    }
}

impl Eq for SceneLinearRawPayload {}

/// Crops `image` in place to its valid `ActiveArea` (`image.crops = [top, right, bottom, left]`),
/// capturing pre-crop optical-black + intra-quad sensor noise statistics before discarding borders,
/// shifting the Bayer CFA phase by `(left & 1, top & 1)`, and translating `opcodes`.
pub fn crop_raw_image_to_active_area(image: &mut RawImage, opcodes: &mut DngOpcodeLists) {
    crop_raw_image_to_active_area_with_noise_policy(image, opcodes, true);
}

pub(super) fn crop_raw_image_to_active_area_with_noise_policy(
    image: &mut RawImage,
    opcodes: &mut DngOpcodeLists,
    capture_empirical_noise: bool,
) {
    if capture_empirical_noise {
        capture_pre_crop_empirical_noise(image);
    } else {
        PENDING_PRE_CROP_NOISE.with(|cell| cell.set(None));
    }
    let [top, right, bottom, left] = image.crops;
    if top == 0 && right == 0 && bottom == 0 && left == 0 {
        return;
    }
    let Some(active_w) = image
        .width
        .checked_sub(left)
        .and_then(|w| w.checked_sub(right))
        .filter(|&w| w > 0)
    else {
        return;
    };
    let Some(active_h) = image
        .height
        .checked_sub(top)
        .and_then(|h| h.checked_sub(bottom))
        .filter(|&h| h > 0)
    else {
        return;
    };
    let cpp = image.cpp.max(1);
    let src_stride = image.width.saturating_mul(cpp);
    let dst_stride = active_w.saturating_mul(cpp);
    let col_off = left.saturating_mul(cpp);

    if let RawImageData::Integer(ref mut samples) = image.data {
        if samples.len() < image.height.saturating_mul(src_stride) {
            return;
        }
        let mut cropped = Vec::with_capacity(active_h * dst_stride);
        for row in 0..active_h {
            let src_row_start = (top + row) * src_stride + col_off;
            cropped.extend_from_slice(&samples[src_row_start..src_row_start + dst_stride]);
        }
        *samples = cropped;
    } else {
        return;
    }

    if cpp == 1 && image.cfa.width > 0 && image.cfa.height > 0 {
        let shift_x = left % image.cfa.width;
        let shift_y = top % image.cfa.height;
        if shift_x != 0 || shift_y != 0 {
            image.cfa = image.cfa.shift(shift_x, shift_y);
        }
    }
    image.width = active_w;
    image.height = active_h;
    image.crops = [0; CFA_CHANNELS];

    let crop_list = |list: &mut Vec<DngGainMapOpcode>| {
        *list = list
            .iter()
            .filter_map(|gm| gm.cropped_to_active_area(top, left, active_h, active_w))
            .collect();
    };
    crop_list(&mut opcodes.opcode_list_1);
    crop_list(&mut opcodes.opcode_list_2);
    crop_list(&mut opcodes.opcode_list_3);
}

/// Shifts a `2×2` phase-slot `[f32; 4]` array (`[slot(0,0), slot(1,0), slot(0,1), slot(1,1)]`)
/// when `ActiveArea` cropped an odd `(left, top)` offset.
#[must_use]
pub const fn shift_phase_slots(
    slots: [f32; CFA_CHANNELS],
    left: usize,
    top: usize,
) -> [f32; CFA_CHANNELS] {
    let dx = left & 1;
    let dy = top & 1;
    if dx == 0 && dy == 0 {
        return slots;
    }
    let mut out = [0.0_f32; CFA_CHANNELS];
    let mut sy = 0;
    while sy < 2 {
        let mut sx = 0;
        while sx < 2 {
            let src_slot = ((sy ^ dy) << 1) | (sx ^ dx);
            out[(sy << 1) | sx] = slots[src_slot];
            sx += 1;
        }
        sy += 1;
    }
    out
}

/// Executes 3-pass `bayer_prepare_and_hlrecon` on the hardware GPU (`FilmicComputePipeline::prepare_and_hlrecon_bayer`)
/// when available, falling back to the bit-matched `wide::f32x8` + `rayon` CPU reference.
#[must_use]
pub fn run_prepare_and_hlrecon_gpu_or_simd(
    cfg: &BayerPrepareHlreconConfig<'_>,
    samples: &[u16],
) -> Vec<f32> {
    run_prepare_and_hlrecon_gpu_or_simd_with_explicit_noise(cfg, samples, None)
}

/// Variant of [`run_prepare_and_hlrecon_gpu_or_simd`] honoring authoritative pre-WB DNG tag `0xC761`
/// (`NoiseProfile`) `(noise_a, noise_b)` for Pass-0 hot-pixel outlier detection when present, and
/// otherwise consuming pre-crop empirical sensor noise captured before `ActiveArea` cropping.
#[must_use]
pub fn run_prepare_and_hlrecon_gpu_or_simd_with_explicit_noise(
    cfg: &BayerPrepareHlreconConfig<'_>,
    samples: &[u16],
    explicit_noise_ab: Option<(f32, f32)>,
) -> Vec<f32> {
    run_prepare_and_hlrecon_gpu_or_simd_with_noise_and_dpc(cfg, samples, explicit_noise_ab, 1.0)
}

fn dispatch_prepare_bayer_gpu_or_simd(
    cfg: &BayerPrepareHlreconConfig<'_>,
    samples: &[u16],
    resolved_ab: Option<(f32, f32)>,
    clean_scale: f32,
    custom_dpc: bool,
) -> Vec<f32> {
    if resolved_ab.is_some() || custom_dpc {
        let default_ab = (
            raw_develop::constants::HOT_PIXEL_DEFAULT_NOISE_A,
            raw_develop::constants::HOT_PIXEL_DEFAULT_NOISE_B,
        );
        if let Some((pipeline, _backend)) = try_get_compute_pipeline()
            && is_hardware_gpu_device(pipeline.device())
            && let Ok(gpu_cfa) = gpu_prepare_and_hlrecon_bayer_with_noise_and_dpc(
                &pipeline,
                cfg,
                samples,
                resolved_ab,
                clean_scale,
            )
        {
            gpu_cfa
        } else {
            cpu_prepare_and_hlrecon_bayer_with_noise_and_dpc(
                cfg,
                samples,
                resolved_ab.unwrap_or(default_ab),
                clean_scale,
            )
        }
    } else if let Some((pipeline, _backend)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
        && let Ok(gpu_cfa) = pipeline.prepare_and_hlrecon_bayer(cfg, samples)
    {
        gpu_cfa
    } else {
        cpu_prepare_and_hlrecon_bayer(cfg, samples)
    }
}

/// Variant of [`run_prepare_and_hlrecon_gpu_or_simd_with_explicit_noise`] honoring a recipe-driven
/// Pass-0 defective-pixel threshold multiplier `dpc_scale` (`1.0` bit-exact at default recipe).
#[must_use]
pub fn run_prepare_and_hlrecon_gpu_or_simd_with_noise_and_dpc(
    cfg: &BayerPrepareHlreconConfig<'_>,
    samples: &[u16],
    explicit_noise_ab: Option<(f32, f32)>,
    dpc_scale: f32,
) -> Vec<f32> {
    run_prepare_and_hlrecon_gpu_or_simd_with_noise_dpc_and_hlrecon(
        cfg,
        samples,
        explicit_noise_ab,
        dpc_scale,
        raw_develop::HlreconConfig::DEFAULT,
    )
}

/// Variant of [`run_prepare_and_hlrecon_gpu_or_simd_with_noise_and_dpc`] honoring configurable
/// [`raw_develop::HlreconConfig`] (`mode`, `white_level_scale`, `desat_strength`, `softness`)
/// across hardware GPU and `wide::f32x8` CPU SIMD (`0-ULP` bit-exact at [`raw_develop::HlreconConfig::DEFAULT`]).
#[must_use]
pub fn run_prepare_and_hlrecon_gpu_or_simd_with_noise_dpc_and_hlrecon(
    cfg: &BayerPrepareHlreconConfig<'_>,
    samples: &[u16],
    explicit_noise_ab: Option<(f32, f32)>,
    dpc_scale: f32,
    hlrecon: raw_develop::HlreconConfig,
) -> Vec<f32> {
    const UNIT_EPS: f32 = 1.0e-6;
    let clean_scale = if dpc_scale.is_finite() && dpc_scale > 0.0 {
        dpc_scale
    } else {
        1.0
    };
    let custom_dpc = clean_scale.to_bits() != 1.0_f32.to_bits();
    let pre_crop = PENDING_PRE_CROP_NOISE
        .with(Cell::take)
        .filter(|p| p.active_w == cfg.width && p.active_h == cfg.height);
    let resolved_ab = explicit_noise_ab
        .or_else(|| pre_crop.map(|pending| (pending.shot_rgb[1], pending.read_rgb[1])));
    ensure_compute_pipeline_ready();
    let is_default_hl = hlrecon.mode == raw_develop::HlreconMode::AutoPyramid
        && (hlrecon.white_level_scale - 1.0).abs() <= UNIT_EPS
        && (hlrecon.desat_strength - 1.0).abs() <= UNIT_EPS
        && (hlrecon.softness - 1.0).abs() <= UNIT_EPS;
    let out = if is_default_hl {
        dispatch_prepare_bayer_gpu_or_simd(cfg, samples, resolved_ab, clean_scale, custom_dpc)
    } else {
        let mut prep_only_cfg = cfg.clone();
        prep_only_cfg.highlight_recon = false;
        let prepared = dispatch_prepare_bayer_gpu_or_simd(
            &prep_only_cfg,
            samples,
            resolved_ab,
            clean_scale,
            custom_dpc,
        );
        if !cfg.highlight_recon || hlrecon.mode == raw_develop::HlreconMode::Off {
            prepared
        } else {
            run_hlrecon_on_prepared_bayer_f32_gpu_or_cpu(
                &prepared,
                (cfg.width, cfg.height),
                cfg.cfa,
                cfg.wb_gains_rgb,
                cfg.opcode_list_2,
                hlrecon,
            )
        }
    };
    if explicit_noise_ab.is_none()
        && let Some(pending) = pre_crop
    {
        record_empirical_noise_in_ring(&out, pending.shot_rgb, pending.read_rgb);
    }
    out
}

/// Runs WB-adaptive Generalized Anscombe VST + `Y0U0V0` Edge-Avoiding À-Trous Wavelet denoising
/// (`FilmicComputePipeline::denoise_vst_atrous_f32`) on the hardware GPU when available, falling
/// back to the `wide::f32x8` + `rayon` CPU implementation (`cpu_denoise_vst_atrous_in_place`).
pub fn run_vst_wavelet_denoise_gpu_or_simd_in_place(
    plane: &mut [[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    cfg: &WaveletDenoiseConfig,
) {
    if !cfg.is_active() {
        return;
    }
    ensure_compute_pipeline_ready();
    if let Some((pipeline, _backend)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
        && let Ok(gpu_plane) = pipeline.denoise_vst_atrous_f32(plane, width, height, cfg)
        && gpu_plane.len() == plane.len()
    {
        plane.copy_from_slice(&gpu_plane);
        return;
    }
    cpu_denoise_vst_atrous_in_place(plane, width, height, cfg);
}

/// Runs 4-iteration clip-safe `capture_deconv_rl` on the hardware GPU (`FilmicComputePipeline::capture_deconv_rl_f32`)
/// when available, falling back to the `wide::f32x8` + `rayon` CPU reference.
pub fn run_capture_deconv_rl_gpu_or_simd_in_place(
    cam_rgb: &mut [[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    cfg: &CaptureDeconvConfig,
) {
    if !cfg.is_active() {
        return;
    }
    ensure_compute_pipeline_ready();
    if let Some((pipeline, _backend)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
        && let Ok(gpu_plane) = pipeline.capture_deconv_rl_f32(cam_rgb, width, height, cfg)
        && gpu_plane.len() == cam_rgb.len()
    {
        cam_rgb.copy_from_slice(&gpu_plane);
        return;
    }
    cpu_capture_deconv_rl_in_place(cam_rgb, width, height, cfg);
}

/// Transforms a 3-channel linear camera RGB plane in place into unbounded `Linear Rec.2020 (D65)`
/// using `wide::f32x8` SIMD (+ `rayon`), applying `cam_to_rec2020_d65 * baseline_exposure_gain`.
pub fn transform_camera_rgb_to_linear_rec2020_in_place_simd(
    plane: &mut [[f32; RGB_CHANNELS]],
    cam_to_rec2020: &[[f32; 3]; 3],
    ev_gain: f32,
) {
    let m: [[f32; 3]; 3] =
        std::array::from_fn(|r| std::array::from_fn(|c| cam_to_rec2020[r][c] * ev_gain));
    let transform_block = |blk: &mut [[f32; RGB_CHANNELS]; SIMD_LANES]| {
        let r_in = f32x8::from(blk.map(|p| p[0]));
        let g_in = f32x8::from(blk.map(|p| p[1]));
        let b_in = f32x8::from(blk.map(|p| p[2]));
        let r_out = (f32x8::splat(m[0][0]) * r_in
            + f32x8::splat(m[0][1]) * g_in
            + f32x8::splat(m[0][2]) * b_in)
            .to_array();
        let g_out = (f32x8::splat(m[1][0]) * r_in
            + f32x8::splat(m[1][1]) * g_in
            + f32x8::splat(m[1][2]) * b_in)
            .to_array();
        let b_out = (f32x8::splat(m[2][0]) * r_in
            + f32x8::splat(m[2][1]) * g_in
            + f32x8::splat(m[2][2]) * b_in)
            .to_array();
        for lane in 0..SIMD_LANES {
            blk[lane] = [r_out[lane], g_out[lane], b_out[lane]];
        }
    };

    let (blocks, remainder) = plane.as_chunks_mut::<SIMD_LANES>();
    #[cfg(not(target_arch = "wasm32"))]
    blocks.par_iter_mut().for_each(transform_block);
    #[cfg(target_arch = "wasm32")]
    blocks.iter_mut().for_each(transform_block);

    for px in remainder {
        let [r, g, b] = *px;
        *px = [
            m[0][0] * r + m[0][1] * g + m[0][2] * b,
            m[1][0] * r + m[1][1] * g + m[1][2] * b,
            m[2][0] * r + m[2][1] * g + m[2][2] * b,
        ];
    }
}

/// Quantizes a prepared linear CFA `f32` buffer into linear 16-bit `u16` samples
/// (`(val * ev_gain).clamp(0.0, 1.0) * 65535.0`) using `wide::f32x8` SIMD without applying
/// `cam_to_srgb`, `0.80` shoulder roll-off, or nonlinear sRGB OETF gamma.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded f32 values fit losslessly in u16"
)]
pub fn quantize_linear_cfa_f32_to_u16_simd(cfa_f32: &[f32], ev_gain: f32) -> Vec<u16> {
    let mut out = vec![0_u16; cfa_f32.len()];
    let scale = f32x8::splat(ev_gain);
    let u16_max = f32x8::splat(U16_FULL_SCALE_F32);
    let half = f32x8::splat(0.5);
    let quantize_block = |(dst_blk, src_blk): (&mut [u16; SIMD_LANES], &[f32; SIMD_LANES])| {
        let scaled = (f32x8::from(*src_blk) * scale)
            .max(f32x8::ZERO)
            .min(f32x8::ONE);
        let rounded = (scaled * u16_max + half).to_array();
        for lane in 0..SIMD_LANES {
            dst_blk[lane] = rounded[lane].floor().clamp(0.0, U16_FULL_SCALE_F32) as u16;
        }
    };
    let (src_blocks, src_rem) = cfa_f32.as_chunks::<SIMD_LANES>();
    let (dst_blocks, dst_rem) = out.as_chunks_mut::<SIMD_LANES>();
    #[cfg(not(target_arch = "wasm32"))]
    dst_blocks
        .par_iter_mut()
        .zip(src_blocks.par_iter())
        .for_each(quantize_block);
    #[cfg(target_arch = "wasm32")]
    dst_blocks
        .iter_mut()
        .zip(src_blocks.iter())
        .for_each(quantize_block);

    for (dst, &val) in dst_rem.iter_mut().zip(src_rem.iter()) {
        *dst = ((val * ev_gain).clamp(0.0, 1.0) * U16_FULL_SCALE_F32).round() as u16;
    }
    out
}

/// Helper used by legacy `OpcodeList1` callers on Bayer CFA images.
pub fn maybe_apply_opcode_list1_cfa(
    opcodes: &[DngGainMapOpcode],
    width: usize,
    height: usize,
    samples: &mut [u16],
) {
    if !opcodes.is_empty() {
        apply_opcode_list1_pre_black_cfa(opcodes, width, height, samples);
    }
}
