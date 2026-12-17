//! Capture finishing domain shared by every platform: framing, orientation, output size, lens
//! routing, and manifest schema constants. Pure Rust, no FFI glue.

pub mod af_tracking;
pub mod develop;
pub mod error;
pub mod exif_xmp;
pub mod exposure_limits;
pub mod exposure_match;
pub mod finishing;
pub mod focus_zone;
pub mod gps;
pub mod header_inspect;
pub mod image_ops;
pub mod lens;
pub mod manifest_schema;
pub mod orientation;
pub mod photo_frame;
pub mod qr;
pub mod transform;
pub mod view_transform;
pub mod windows_camera;

pub use af_tracking::{
    AfTrackingMode, AfTrackingRequest, AfTrackingUpdate, DEFAULT_FACE_BOX_HEIGHT_NORM,
    DEFAULT_FACE_BOX_WIDTH_NORM, DEFAULT_NEUTRAL_FOCUS_DISTANCE_M, DEFAULT_OBJECT_BOX_NORM,
    FACE_TRACKING_EMA_ALPHA, HardwareFaceRect, MAX_TRACKED_BOX_NORM, MAX_TRACKED_FOCUS_DISTANCE_M,
    MIN_HARDWARE_FACE_CONFIDENCE, MIN_OBJECT_TRACK_CONFIDENCE, MIN_RGB_FACE_CONFIDENCE,
    MIN_TRACKED_BOX_NORM, MIN_TRACKED_FOCUS_DISTANCE_M, OBJECT_TRACKING_EMA_ALPHA,
    REFERENCE_FACE_HEIGHT_AT_1M_NORM, TrackedSubjectKind, evaluate_af_subject_tracking,
};
pub use exif_xmp::{
    PhotoExifMetadata, embed_jpeg_exif_and_recipe_xmp, extract_recipe_from_photo_xmp,
    import_recipe_from_photo_file, parse_jpeg_exif_metadata,
};
pub use exposure_limits::{
    AUTO_EXPOSURE_READOUT_FAST_JUMP_EV, AUTO_EXPOSURE_READOUT_HYSTERESIS_EV,
    AUTO_EXPOSURE_READOUT_MIN_HOLD_MS, AutoExposureLimits, AutoExposureReadoutInput,
    BoundedExposureResult, ExposureControlMode, MeteredExposureInput, PHOTOGRAPHIC_ISO_THIRD_STOPS,
    PHOTOGRAPHIC_SHUTTER_THIRD_STOPS_S, SensorExposureCapabilities, StabilizedExposureReadout,
    metered_bench_auto_exposure, resolve_exposure_priority_limits, solve_bounded_auto_exposure,
    stabilize_auto_exposure_readout,
};
pub use focus_zone::{
    DEFAULT_APERTURE_F_NUMBER, DEFAULT_CIRCLE_OF_CONFUSION_MM, DepthOfFieldZone,
    MAX_MANUAL_FOCUS_DISTANCE_M, MIN_MANUAL_FOCUS_DISTANCE_M, calculate_depth_of_field_zone,
};
pub use gps::{GpsCoordinates, GpsTaggingMode};
pub use header_inspect::{
    EncodedImageHeaderInfo, ParsedPhotoExifInfo, apply_software_manual_exposure_fallback,
    compute_multi_exposure_ev_offset, inject_jpeg_border_comment_for_roll,
    inspect_encoded_image_header, inspect_photo_exif_bytes,
};
pub use photo_frame::{
    PhotoFrameSpec, PhotoFrameStyle, format_frame_shutter_speed, render_photo_frame,
};
