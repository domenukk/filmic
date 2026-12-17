//! `RawImage` -> [`RawMosaic`] normalization and [`RawMosaic::align_to_rggb`] layout transforms.

use std::sync::Arc;

use dng_io::RawImage;

use super::{
    AlignedMosaic, BAYER_COMPONENTS_PER_PIXEL, DngNoiseModel, RawMosaic,
    clone_oriented_post_demosaic_lens_opcodes, crop_raw_image_to_active_area,
    normalize_uncalibrated_mosaic_samples, quad_bayer::remosaic_quad_bayer_for_prepare_if_needed,
    quantize_linear_cfa_f32_to_u16_simd, run_prepare_and_hlrecon_gpu_or_simd,
    scene_linear::SceneLinearRawPayload, take_bayer_mosaic_samples,
};
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        transform::{PixelRect, PixelSize, TiffOrientation, orient_region},
    },
    constants::{CFA_CHANNELS, CFA_U16_MAX_F32},
    pipeline::{
        cfa::BayerCfa,
        dng_opcode::{
            DngCalibrationInput, DngGainMapOpcode, DngOpcodeLists, MAX_BASELINE_EXPOSURE_EV,
            MIN_BASELINE_EXPOSURE_EV, SRGB_TO_XYZ_D50, apply_fix_vignette_radial_cfa_f32_simd,
            compute_camera_to_rec2020_from_rawloader, compute_camera_to_srgb_matrix, mat3_mul,
            solve_dng_color_calibration,
        },
        raw::{BayerPrepareHlreconConfig, RawWhiteBalance, rawloader_rgbg_to_phase_slots},
    },
};

pub(super) fn size_of_image(image: &RawImage) -> Result<PixelSize, CaptureError> {
    let to_u32 = |value: usize| {
        u32::try_from(value).map_err(|_| {
            CaptureError::new(
                CaptureErrorKind::Decode,
                format!("RAW dimension {value} overflows"),
            )
        })
    };
    Ok(PixelSize {
        width: to_u32(image.width)?,
        height: to_u32(image.height)?,
    })
}

/// Converts a decoded RAW image into a normalized [`RawMosaic`].
///
/// # Errors
///
/// Returns [`CaptureErrorKind::UnsupportedFormat`] for floating-point or multi-component data,
/// [`CaptureErrorKind::UnsupportedCfa`] for non-Bayer layouts, and
/// [`CaptureErrorKind::Decode`] for inconsistent sample counts.
pub fn normalized_mosaic(image: RawImage) -> Result<RawMosaic, CaptureError> {
    normalized_mosaic_with_gain_maps(image, &[])
}

fn build_rawloader_scene_linear_payload(
    image: &RawImage,
    cfa: BayerCfa,
    white_balance: RawWhiteBalance,
    opcodes: DngOpcodeLists,
    samples: &[u16],
) -> Option<Arc<SceneLinearRawPayload>> {
    let cam_to_srgb = compute_camera_to_srgb_matrix(&image.xyz_to_cam)?;
    let cam_to_2020 = compute_camera_to_rec2020_from_rawloader(&image.xyz_to_cam)?;
    let wb_rgb = [
        white_balance.gain(0),
        white_balance.gain(1),
        white_balance.gain(2),
    ];
    let phase_blacks = rawloader_rgbg_to_phase_slots(cfa, image.blacklevels.map(f32::from));
    let phase_whites = rawloader_rgbg_to_phase_slots(cfa, image.whitelevels.map(f32::from));
    let ev_raw = image.xyz_to_cam[3][0];
    let baseline_ev = if ev_raw.is_finite() {
        ev_raw.clamp(MIN_BASELINE_EXPOSURE_EV, MAX_BASELINE_EXPOSURE_EV)
    } else {
        0.0
    };
    let baseline_gain = if baseline_ev.abs() > 1e-4 {
        2.0_f32.powf(baseline_ev)
    } else {
        1.0
    };
    let cfg = BayerPrepareHlreconConfig {
        width: image.width,
        height: image.height,
        cfa,
        phase_black_levels: phase_blacks,
        phase_white_levels: phase_whites,
        wb_gains_rgb: wb_rgb,
        kappa_rgb: [1.0, 1.0, 1.0],
        opcode_list_2: &opcodes.opcode_list_2,
        hot_pixel_filter: true,
        highlight_recon: true,
    };
    let mut cfa_f32 = run_prepare_and_hlrecon_gpu_or_simd(&cfg, samples);
    apply_fix_vignette_radial_cfa_f32_simd(
        &opcodes.vignette_radial_2,
        image.width,
        image.height,
        &mut cfa_f32,
    );
    let mut base = solve_dng_color_calibration(&DngCalibrationInput::default());
    base.wb_gains = wb_rgb;
    base.baseline_exposure_ev = baseline_ev;
    base.baseline_exposure_gain = baseline_gain;
    base.cam_to_srgb_d65 = cam_to_srgb;
    base.cam_to_rec2020_d65 = cam_to_2020;
    let cam_d50 = mat3_mul(&SRGB_TO_XYZ_D50, &cam_to_srgb);
    base.raw_cam_to_xyz_d50 = cam_d50;
    base.cam_to_xyz_d50 = cam_d50;
    base.has_camera_matrix = true;
    let mut combined_warps = opcodes.warp_rectilinear_2;
    combined_warps.extend(opcodes.warp_rectilinear_3);
    Some(Arc::new(
        SceneLinearRawPayload::with_embedded_metadata(
            cfa_f32,
            base,
            opcodes.opcode_list_3,
            &opcodes.vignette_radial_3,
            &combined_warps,
            &opcodes.warp_fisheye_3,
            None,
        )
        .with_trim_bounds_3(&opcodes.trim_bounds_3),
    ))
}

pub(crate) fn normalized_mosaic_with_gain_maps(
    mut image: RawImage,
    gain_maps: &[DngGainMapOpcode],
) -> Result<RawMosaic, CaptureError> {
    let mut opcodes = DngOpcodeLists {
        opcode_list_2: gain_maps.to_vec(),
        ..DngOpcodeLists::default()
    };
    crop_raw_image_to_active_area(&mut image, &mut opcodes);

    let (size, cfa, mut samples) = take_bayer_mosaic_samples(&mut image)?;
    let phase_blacks = rawloader_rgbg_to_phase_slots(cfa, image.blacklevels.map(f32::from));
    let phase_whites = rawloader_rgbg_to_phase_slots(cfa, image.whitelevels.map(f32::from));
    if let Some((remosaiced_u16, max_gain)) = remosaic_quad_bayer_for_prepare_if_needed(
        image.width,
        image.height,
        cfa,
        phase_blacks,
        phase_whites,
        &opcodes.opcode_list_2,
        &samples,
    ) {
        samples = remosaiced_u16;
        image.blacklevels = [0; CFA_CHANNELS];
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "65535 / max_gain with max_gain >= 1.0 fits losslessly in u16"
        )]
        let eff_w = (CFA_U16_MAX_F32 / max_gain)
            .round()
            .clamp(1.0, CFA_U16_MAX_F32) as u16;
        image.whitelevels = [eff_w; CFA_CHANNELS];
        opcodes.opcode_list_2.clear();
    }
    let white_balance = RawWhiteBalance::of_image(&image);
    let op2_ref = opcodes.opcode_list_2.clone();
    if let Some(sl) =
        build_rawloader_scene_linear_payload(&image, cfa, white_balance, opcodes, &samples)
    {
        let linear_samples =
            quantize_linear_cfa_f32_to_u16_simd(&sl.cfa_f32, sl.calibration.baseline_exposure_gain);
        return Ok(RawMosaic {
            size,
            cfa,
            samples: linear_samples,
            dng_noise: None,
            scene_linear: Some(sl),
        });
    }

    normalize_uncalibrated_mosaic_samples(&image, cfa, white_balance, &op2_ref, &mut samples);
    Ok(RawMosaic {
        size,
        cfa,
        samples,
        dng_noise: None,
        scene_linear: None,
    })
}

fn u16_slice_to_le_bytes(samples: &[u16]) -> Vec<u8> {
    #[cfg(target_endian = "little")]
    {
        bytemuck::cast_slice::<u16, u8>(samples).to_vec()
    }
    #[cfg(not(target_endian = "little"))]
    {
        samples.iter().flat_map(|s| s.to_le_bytes()).collect()
    }
}

impl RawMosaic {
    /// Attaches an optional calibrated [`DngNoiseModel`] to this mosaic.
    #[must_use]
    pub const fn with_dng_noise(mut self, dng_noise: Option<DngNoiseModel>) -> Self {
        self.dng_noise = dng_noise;
        self
    }

    /// Borrows the stored samples as 16-bit little-endian bytes in $O(1)$ on little-endian targets.
    #[must_use]
    pub fn as_le_bytes(&self) -> std::borrow::Cow<'_, [u8]> {
        #[cfg(target_endian = "little")]
        {
            std::borrow::Cow::Borrowed(bytemuck::cast_slice::<u16, u8>(&self.samples))
        }
        #[cfg(not(target_endian = "little"))]
        {
            std::borrow::Cow::Owned(u16_slice_to_le_bytes(&self.samples))
        }
    }

    /// Row-major 16-bit little-endian bytes of the stored samples.
    #[must_use]
    pub fn to_le_bytes(&self) -> Vec<u8> {
        u16_slice_to_le_bytes(&self.samples)
    }

    /// Returns the source DNG [`TiffOrientation`] preserved on this mosaic (defaults to `TopLeft`).
    #[must_use]
    pub fn source_orientation(&self) -> TiffOrientation {
        self.scene_linear
            .as_ref()
            .map_or(TiffOrientation::TopLeft, |sl| sl.source_orientation())
    }

    /// Transforms the mosaic so its layout is RGGB (pixel-exact, never cropped), orienting any
    /// attached [`SceneLinearRawPayload`] (`cfa_f32`, `OpcodeList3` `GainMap`s, and Stage-3 lens
    /// opcodes) in lockstep and skipping redundant `u16` buffer allocation on scene-linear frames.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::UnsupportedCfa`] when no pixel-exact transform exists.
    pub fn align_to_rggb(&self) -> Result<AlignedMosaic, CaptureError> {
        let alignment = crate::pipeline::cfa::bayer_rggb_alignment(self.cfa, self.size)?;
        if let Some(ref sl) = self.scene_linear {
            if alignment == TiffOrientation::TopLeft {
                return Ok(AlignedMosaic {
                    stored_size: self.size,
                    aligned_size: self.size,
                    alignment,
                    samples_le: Vec::new(),
                    dng_noise: self.dng_noise,
                    scene_linear: Some(Arc::clone(sl)),
                });
            }
            let (aligned_f32, aligned_size) = orient_region(
                &sl.cfa_f32,
                BAYER_COMPONENTS_PER_PIXEL,
                self.size,
                PixelRect::full(self.size),
                alignment,
            )?;
            let dng_orient = dng_io::DngOrientation::from(alignment);
            let (src_h, src_w) = (self.size.height as usize, self.size.width as usize);
            let oriented_op3: Vec<DngGainMapOpcode> = sl
                .opcode_list_3
                .iter()
                .map(|gm| gm.transformed_for_orientation(dng_orient, src_h, src_w))
                .collect();
            let mut oriented_cal = sl.calibration.transformed_for_orientation(dng_orient);
            oriented_cal.stage3_lens = oriented_cal
                .stage3_lens
                .with_oriented_trim_bounds(dng_orient, src_h, src_w);
            let aligned_arc = Arc::new(SceneLinearRawPayload {
                cfa_f32: aligned_f32,
                calibration: oriented_cal,
                opcode_list_3: oriented_op3,
            });
            clone_oriented_post_demosaic_lens_opcodes(sl, &aligned_arc, alignment);
            return Ok(AlignedMosaic {
                stored_size: self.size,
                aligned_size,
                alignment,
                samples_le: Vec::new(),
                dng_noise: self.dng_noise,
                scene_linear: Some(aligned_arc),
            });
        }
        if alignment == TiffOrientation::TopLeft {
            return Ok(AlignedMosaic {
                stored_size: self.size,
                aligned_size: self.size,
                alignment,
                samples_le: self.to_le_bytes(),
                dng_noise: self.dng_noise,
                scene_linear: None,
            });
        }
        let (aligned, aligned_size) = orient_region(
            &self.samples,
            BAYER_COMPONENTS_PER_PIXEL,
            self.size,
            PixelRect::full(self.size),
            alignment,
        )?;
        Ok(AlignedMosaic {
            stored_size: self.size,
            aligned_size,
            alignment,
            samples_le: u16_slice_to_le_bytes(&aligned),
            dng_noise: self.dng_noise,
            scene_linear: None,
        })
    }
}
