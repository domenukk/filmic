//! Auto white balance gain estimators re-exported from [`camera_metering`].

pub use camera_metering::{AwbGains, AwbMethod, BoundingBox, calculate_awb_gains};

#[cfg(test)]
mod tests;
