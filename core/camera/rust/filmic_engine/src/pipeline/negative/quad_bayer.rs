//! `4×4` Quad-Bayer (`TetraCell` / `Quadra`) detection and directional remosaicing re-exported
//! from [`raw_develop`], plus the [`dng_io::RawImage`] post-`ActiveArea` adapter.

use dng_io::{RawImage, RawImageData};
pub use raw_develop::{
    is_quad_bayer_mosaic, is_quad_bayer_mosaic_calibrated,
    remosaic_quad_bayer_for_prepare_if_needed, remosaic_quad_bayer_in_place,
    remosaic_quad_bayer_in_place_phase_f32, remosaic_quad_bayer_linear_f32_in_place,
    remosaic_quad_bayer_with_phase_blacks_f32,
};

use crate::{
    constants::CFA_CHANNELS,
    pipeline::{cfa::bayer_cfa_from_rawloader, raw::rawloader_rgbg_to_phase_slots},
};

const BAYER_COMPONENTS_PER_PIXEL: usize = 1;

/// Remosaics `image` in place when detected as Quad-Bayer strictly after `ActiveArea` crop and
/// `GainMap` compensation (`image.crops == [0; 4]`).
pub(super) fn remosaic_quad_bayer_raw_image_if_needed(image: &mut RawImage) {
    if image.cpp != BAYER_COMPONENTS_PER_PIXEL || image.crops != [0; CFA_CHANNELS] {
        return;
    }
    let Ok(cfa) = bayer_cfa_from_rawloader(&image.cfa) else {
        return;
    };
    let RawImageData::Integer(ref mut samples) = image.data else {
        return;
    };
    let phase_blacks = rawloader_rgbg_to_phase_slots(cfa, image.blacklevels.map(f32::from));
    let phase_whites = rawloader_rgbg_to_phase_slots(cfa, image.whitelevels.map(f32::from));
    if is_quad_bayer_mosaic_calibrated(
        image.width,
        image.height,
        cfa,
        phase_blacks,
        phase_whites,
        &[],
        samples,
    ) {
        remosaic_quad_bayer_in_place_phase_f32(
            image.width,
            image.height,
            cfa,
            phase_blacks,
            phase_whites,
            samples,
        );
    }
}
