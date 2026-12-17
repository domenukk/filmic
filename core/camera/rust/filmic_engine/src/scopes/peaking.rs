//! Re-exports rangefinder peak decay and grain-immune `3×3` Sobel focus peaking kernels from
//! [`camera_metering`].

pub use camera_metering::{
    PEAKING_NOISE_CORE_FLOOR, RANGEFINDER_DIAL_IDLE_EPSILON_M, RANGEFINDER_FOCUS_JUMP_RESET_M,
    RANGEFINDER_IDLE_PEAK_DECAY, RANGEFINDER_SCENE_CHANGE_REL_STEP, RANGEFINDER_SWEEP_PEAK_DECAY,
    SHARPNESS_NOISE_CORE_FLOOR, apply_focus_peaking_from_clean_source, compute_focus_peaking_mask,
    compute_region_sobel_sharpness, decay_or_reset_rangefinder_peak,
};
