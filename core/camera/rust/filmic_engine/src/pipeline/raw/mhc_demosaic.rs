//! Re-exports `5×5` Malvar-He-Cutler (`MHC`) Bayer demosaicing and defective-pixel correction
//! (`DPC`) from [`raw_develop`].

pub use raw_develop::{
    apply_dpc_5x5, cpu_mhc_demosaic_bayer_f32_unbounded, cpu_mhc_demosaic_bayer_u16_le,
    cpu_mhc_demosaic_bayer_u16_le_f32, quantize_rgb_float_plane,
};
