//! Re-exports linear Rec.709 Zone V (`18%` middle-grey) spot exposure metering from
//! [`camera_metering`].

pub use camera_metering::{
    SPOT_METER_MAX_EV, SPOT_METER_MAX_RADIUS_NORM, SPOT_METER_MIN_EV, SPOT_METER_MIN_LINEAR_LUMA,
    SPOT_METER_MIN_RADIUS_NORM, SPOT_METER_TARGET_LINEAR_LUMA, SPOT_METER_THIRD_STOP_SCALE,
    compute_spot_meter_exposure_ev,
};

/// Maximum software spot-meter EV adjustment in third-stops (`±8/3 ≈ ±2.67 EV`).
pub const SPOT_METER_MAX_THIRD_STOPS: f32 = SPOT_METER_MAX_EV * SPOT_METER_THIRD_STOP_SCALE;
