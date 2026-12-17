use super::*;

// Section: rust2dart

// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::viewfinder::AfSubjectLockRequest {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.width.into_into_dart().into_dart(),
            self.height.into_into_dart().into_dart(),
            self.mode.into_into_dart().into_dart(),
            self.center_x_norm.into_into_dart().into_dart(),
            self.center_y_norm.into_into_dart().into_dart(),
            self.width_norm.into_into_dart().into_dart(),
            self.height_norm.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::viewfinder::AfSubjectLockRequest
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::viewfinder::AfSubjectLockRequest>
    for crate::api::viewfinder::AfSubjectLockRequest
{
    fn into_into_dart(self) -> crate::api::viewfinder::AfSubjectLockRequest {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::af_tracking::AfTrackingMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Off => 0.into_dart(),
            Self::FacePriority => 1.into_dart(),
            Self::ObjectTracking => 2.into_dart(),
            Self::FaceAndObject => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::af_tracking::AfTrackingMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::af_tracking::AfTrackingMode>
    for crate::capture::af_tracking::AfTrackingMode
{
    fn into_into_dart(self) -> crate::capture::af_tracking::AfTrackingMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::af_tracking::AfTrackingRequest {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.mode.into_into_dart().into_dart(),
            self.width.into_into_dart().into_dart(),
            self.height.into_into_dart().into_dart(),
            self.hardware_faces.into_into_dart().into_dart(),
            self.has_anchor_point.into_into_dart().into_dart(),
            self.anchor_x_norm.into_into_dart().into_dart(),
            self.anchor_y_norm.into_into_dart().into_dart(),
            self.has_previous_track.into_into_dart().into_dart(),
            self.prev_center_x_norm.into_into_dart().into_dart(),
            self.prev_center_y_norm.into_into_dart().into_dart(),
            self.prev_width_norm.into_into_dart().into_dart(),
            self.prev_height_norm.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::af_tracking::AfTrackingRequest
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::af_tracking::AfTrackingRequest>
    for crate::capture::af_tracking::AfTrackingRequest
{
    fn into_into_dart(self) -> crate::capture::af_tracking::AfTrackingRequest {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::af_tracking::AfTrackingUpdate {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.mode.into_into_dart().into_dart(),
            self.subject_kind.into_into_dart().into_dart(),
            self.tracking_locked.into_into_dart().into_dart(),
            self.center_x_norm.into_into_dart().into_dart(),
            self.center_y_norm.into_into_dart().into_dart(),
            self.width_norm.into_into_dart().into_dart(),
            self.height_norm.into_into_dart().into_dart(),
            self.confidence.into_into_dart().into_dart(),
            self.estimated_distance_m.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::af_tracking::AfTrackingUpdate
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::af_tracking::AfTrackingUpdate>
    for crate::capture::af_tracking::AfTrackingUpdate
{
    fn into_into_dart(self) -> crate::capture::af_tracking::AfTrackingUpdate {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::optics::types::AnamorphicCoating {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::CookeBlue => 0.into_dart(),
            Self::VintageAmber => 1.into_dart(),
            Self::MagentaSciFi => 2.into_dart(),
            Self::NeutralWhite => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::optics::types::AnamorphicCoating
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::optics::types::AnamorphicCoating>
    for crate::optics::types::AnamorphicCoating
{
    fn into_into_dart(self) -> crate::optics::types::AnamorphicCoating {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::optics::types::AnamorphicDesqueeze {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Spherical1_0x => 0.into_dart(),
            Self::Desqueeze1_25x => 1.into_dart(),
            Self::Desqueeze1_33x => 2.into_dart(),
            Self::Desqueeze1_50x => 3.into_dart(),
            Self::Desqueeze1_60x => 4.into_dart(),
            Self::Desqueeze1_80x => 5.into_dart(),
            Self::Desqueeze2_00x => 6.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::optics::types::AnamorphicDesqueeze
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::optics::types::AnamorphicDesqueeze>
    for crate::optics::types::AnamorphicDesqueeze
{
    fn into_into_dart(self) -> crate::optics::types::AnamorphicDesqueeze {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::optics::types::ApertureBladeCount {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Circular => 0.into_dart(),
            Self::Five => 1.into_dart(),
            Self::Six => 2.into_dart(),
            Self::Seven => 3.into_dart(),
            Self::Eight => 4.into_dart(),
            Self::Nine => 5.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::optics::types::ApertureBladeCount
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::optics::types::ApertureBladeCount>
    for crate::optics::types::ApertureBladeCount
{
    fn into_into_dart(self) -> crate::optics::types::ApertureBladeCount {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::pipeline::dng::archival::ArchivalDngOutcome {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Compressed => 0.into_dart(),
            Self::AlreadyCompressed => 1.into_dart(),
            Self::NotApplicable => 2.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::pipeline::dng::archival::ArchivalDngOutcome
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::pipeline::dng::archival::ArchivalDngOutcome>
    for crate::pipeline::dng::archival::ArchivalDngOutcome
{
    fn into_into_dart(self) -> crate::pipeline::dng::archival::ArchivalDngOutcome {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::pipeline::dng::archival::ArchivalDngReport {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.outcome.into_into_dart().into_dart(),
            self.original_bytes.into_into_dart().into_dart(),
            self.archived_bytes.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::pipeline::dng::archival::ArchivalDngReport
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::pipeline::dng::archival::ArchivalDngReport>
    for crate::pipeline::dng::archival::ArchivalDngReport
{
    fn into_into_dart(self) -> crate::pipeline::dng::archival::ArchivalDngReport {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::finishing::AspectFrame {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Native => 0.into_dart(),
            Self::Ratio3x2 => 1.into_dart(),
            Self::Ratio4x3 => 2.into_dart(),
            Self::Ratio1x1 => 3.into_dart(),
            Self::Ratio16x9 => 4.into_dart(),
            Self::Ratio65x24 => 5.into_dart(),
            Self::Ratio2_39x1 => 6.into_dart(),
            Self::Ratio1_85x1 => 7.into_dart(),
            Self::Ratio4x5 => 8.into_dart(),
            Self::Ratio2_35x1 => 9.into_dart(),
            Self::Ratio2_76x1 => 10.into_dart(),
            Self::Ratio1_66x1 => 11.into_dart(),
            Self::Ratio1_375x1 => 12.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::finishing::AspectFrame
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::finishing::AspectFrame>
    for crate::capture::finishing::AspectFrame
{
    fn into_into_dart(self) -> crate::capture::finishing::AspectFrame {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::exposure_limits::AutoExposureLimits {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.min_iso.into_into_dart().into_dart(),
            self.max_iso.into_into_dart().into_dart(),
            self.min_shutter_speed_s.into_into_dart().into_dart(),
            self.max_shutter_speed_s.into_into_dart().into_dart(),
            self.reciprocal_focal_min_shutter
                .into_into_dart()
                .into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::exposure_limits::AutoExposureLimits
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::exposure_limits::AutoExposureLimits>
    for crate::capture::exposure_limits::AutoExposureLimits
{
    fn into_into_dart(self) -> crate::capture::exposure_limits::AutoExposureLimits {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::exposure_limits::AutoExposureReadoutInput {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.raw_iso.into_into_dart().into_dart(),
            self.raw_shutter_s.into_into_dart().into_dart(),
            self.prev_display_iso.into_into_dart().into_dart(),
            self.prev_display_shutter_s.into_into_dart().into_dart(),
            self.elapsed_since_iso_change_ms
                .into_into_dart()
                .into_dart(),
            self.elapsed_since_shutter_change_ms
                .into_into_dart()
                .into_dart(),
            self.limits.into_into_dart().into_dart(),
            self.focal_length_mm.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::exposure_limits::AutoExposureReadoutInput
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::exposure_limits::AutoExposureReadoutInput>
    for crate::capture::exposure_limits::AutoExposureReadoutInput
{
    fn into_into_dart(self) -> crate::capture::exposure_limits::AutoExposureReadoutInput {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart
    for crate::color_science::auto_geometry_and_dust::AutoGeometrySuggestion
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.horizon_roll_deg.into_into_dart().into_dart(),
            self.keystone_pitch.into_into_dart().into_dart(),
            self.confidence.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::auto_geometry_and_dust::AutoGeometrySuggestion
{
}
impl
    flutter_rust_bridge::IntoIntoDart<
        crate::color_science::auto_geometry_and_dust::AutoGeometrySuggestion,
    > for crate::color_science::auto_geometry_and_dust::AutoGeometrySuggestion
{
    fn into_into_dart(
        self,
    ) -> crate::color_science::auto_geometry_and_dust::AutoGeometrySuggestion {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::edit_document::auto_solve::AutoSolveKind {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::WhiteBalance => 0.into_dart(),
            Self::Tone => 1.into_dart(),
            Self::Denoise => 2.into_dart(),
            Self::Level => 3.into_dart(),
            Self::Dust => 4.into_dart(),
            Self::NegativeDmin => 5.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::edit_document::auto_solve::AutoSolveKind
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::edit_document::auto_solve::AutoSolveKind>
    for crate::recipe::edit_document::auto_solve::AutoSolveKind
{
    fn into_into_dart(self) -> crate::recipe::edit_document::auto_solve::AutoSolveKind {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::edit_document::auto_solve::AutoSolveResult {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.kind.into_into_dart().into_dart(),
            self.temperature_k.into_into_dart().into_dart(),
            self.tint.into_into_dart().into_dart(),
            self.exposure_compensation.into_into_dart().into_dart(),
            self.highlight_rolloff.into_into_dart().into_dart(),
            self.shadow_lift.into_into_dart().into_dart(),
            self.denoise_luma.into_into_dart().into_dart(),
            self.denoise_chroma.into_into_dart().into_dart(),
            self.horizon_roll_deg.into_into_dart().into_dart(),
            self.keystone_pitch.into_into_dart().into_dart(),
            self.added_dust_spots.into_into_dart().into_dart(),
            self.negative_scan_config.into_into_dart().into_dart(),
            self.confidence.into_into_dart().into_dart(),
            self.sampled_frame_count.into_into_dart().into_dart(),
            self.summary.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::edit_document::auto_solve::AutoSolveResult
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::edit_document::auto_solve::AutoSolveResult>
    for crate::recipe::edit_document::auto_solve::AutoSolveResult
{
    fn into_into_dart(self) -> crate::recipe::edit_document::auto_solve::AutoSolveResult {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::scopes::AwbAlgorithm {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::GrayWorld => 0.into_dart(),
            Self::WeightedGrayWorld => 1.into_dart(),
            Self::WhitePatch => 2.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive for crate::scopes::AwbAlgorithm {}
impl flutter_rust_bridge::IntoIntoDart<crate::scopes::AwbAlgorithm>
    for crate::scopes::AwbAlgorithm
{
    fn into_into_dart(self) -> crate::scopes::AwbAlgorithm {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::scopes::AwbTelemetry {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.r_gain.into_into_dart().into_dart(),
            self.g_gain.into_into_dart().into_dart(),
            self.b_gain.into_into_dart().into_dart(),
            self.estimated_temperature_k.into_into_dart().into_dart(),
            self.estimated_tint.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive for crate::scopes::AwbTelemetry {}
impl flutter_rust_bridge::IntoIntoDart<crate::scopes::AwbTelemetry>
    for crate::scopes::AwbTelemetry
{
    fn into_into_dart(self) -> crate::scopes::AwbTelemetry {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::BayerRawDevelopInput {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.raw_bytes.into_into_dart().into_dart(),
            self.width.into_into_dart().into_dart(),
            self.height.into_into_dart().into_dart(),
            self.recipe.into_into_dart().into_dart(),
            self.stock_id.into_into_dart().into_dart(),
            self.format.into_into_dart().into_dart(),
            self.quality.into_into_dart().into_dart(),
            self.include_dng.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::BayerRawDevelopInput
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::BayerRawDevelopInput>
    for crate::api::BayerRawDevelopInput
{
    fn into_into_dart(self) -> crate::api::BayerRawDevelopInput {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::bleach_bypass::BleachBypassMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::None => 0.into_dart(),
            Self::Subtle25 => 1.into_dart(),
            Self::Moderate50 => 2.into_dart(),
            Self::Full100 => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::bleach_bypass::BleachBypassMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::bleach_bypass::BleachBypassMode>
    for crate::color_science::bleach_bypass::BleachBypassMode
{
    fn into_into_dart(self) -> crate::color_science::bleach_bypass::BleachBypassMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::exposure_limits::BoundedExposureResult {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.shutter_speed_s.into_into_dart().into_dart(),
            self.exposure_time_ns.into_into_dart().into_dart(),
            self.iso.into_into_dart().into_dart(),
            self.clamped_iso.into_into_dart().into_dart(),
            self.clamped_shutter.into_into_dart().into_dart(),
            self.residual_ev_offset.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::exposure_limits::BoundedExposureResult
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::exposure_limits::BoundedExposureResult>
    for crate::capture::exposure_limits::BoundedExposureResult
{
    fn into_into_dart(self) -> crate::capture::exposure_limits::BoundedExposureResult {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::ssot_camera::CameraLensRoutingCandidate {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.camera_id.into_into_dart().into_dart(),
            self.equivalent_focal_mm.into_into_dart().into_dart(),
            self.effective_megapixels.into_into_dart().into_dart(),
            self.min_focus_distance_diopters
                .into_into_dart()
                .into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_camera::CameraLensRoutingCandidate
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::ssot_camera::CameraLensRoutingCandidate>
    for crate::api::ssot_camera::CameraLensRoutingCandidate
{
    fn into_into_dart(self) -> crate::api::ssot_camera::CameraLensRoutingCandidate {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::capture::CaptureDeliveryOptions {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.format.into_into_dart().into_dart(),
            self.quality.into_into_dart().into_dart(),
            self.capture_timestamp.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::capture::CaptureDeliveryOptions
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::capture::CaptureDeliveryOptions>
    for crate::api::capture::CaptureDeliveryOptions
{
    fn into_into_dart(self) -> crate::api::capture::CaptureDeliveryOptions {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::error::CaptureError {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.kind.into_into_dart().into_dart(),
            self.detail.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::error::CaptureError
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::error::CaptureError>
    for crate::capture::error::CaptureError
{
    fn into_into_dart(self) -> crate::capture::error::CaptureError {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::error::CaptureErrorKind {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::InvalidInput => 0.into_dart(),
            Self::Io => 1.into_dart(),
            Self::Decode => 2.into_dart(),
            Self::UnsupportedFormat => 3.into_dart(),
            Self::UnsupportedCfa => 4.into_dart(),
            Self::DimensionMismatch => 5.into_dart(),
            Self::CfaMismatch => 6.into_dart(),
            Self::Develop => 7.into_dart(),
            Self::Encode => 8.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::error::CaptureErrorKind
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::error::CaptureErrorKind>
    for crate::capture::error::CaptureErrorKind
{
    fn into_into_dart(self) -> crate::capture::error::CaptureErrorKind {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::finishing::CaptureFinishing {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.framing.into_into_dart().into_dart(),
            self.orientation.into_into_dart().into_dart(),
            self.output.into_into_dart().into_dart(),
            self.gps.into_into_dart().into_dart(),
            self.preview_exposure_match.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::finishing::CaptureFinishing
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::finishing::CaptureFinishing>
    for crate::capture::finishing::CaptureFinishing
{
    fn into_into_dart(self) -> crate::capture::finishing::CaptureFinishing {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::orientation::CaptureOrientation {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Deg0 => 0.into_dart(),
            Self::Deg90 => 1.into_dart(),
            Self::Deg180 => 2.into_dart(),
            Self::Deg270 => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::orientation::CaptureOrientation
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::orientation::CaptureOrientation>
    for crate::capture::orientation::CaptureOrientation
{
    fn into_into_dart(self) -> crate::capture::orientation::CaptureOrientation {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::capture::CaptureTier {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Raw => 0.into_dart(),
            Self::HardwareJpeg => 1.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::capture::CaptureTier
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::capture::CaptureTier>
    for crate::api::capture::CaptureTier
{
    fn into_into_dart(self) -> crate::api::capture::CaptureTier {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::exif_xmp::timestamp::CaptureTimestamp {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.unix_epoch_ms.into_into_dart().into_dart(),
            self.utc_offset_minutes.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::exif_xmp::timestamp::CaptureTimestamp
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::exif_xmp::timestamp::CaptureTimestamp>
    for crate::capture::exif_xmp::timestamp::CaptureTimestamp
{
    fn into_into_dart(self) -> crate::capture::exif_xmp::timestamp::CaptureTimestamp {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::color_curves::ChannelIsolationMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Off => 0.into_dart(),
            Self::Red => 1.into_dart(),
            Self::Green => 2.into_dart(),
            Self::Blue => 3.into_dart(),
            Self::Luminance => 4.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::color_curves::ChannelIsolationMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::color_curves::ChannelIsolationMode>
    for crate::recipe::color_curves::ChannelIsolationMode
{
    fn into_into_dart(self) -> crate::recipe::color_curves::ChannelIsolationMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::ssot_camera::CloseFocusHandoffRequest {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.is_rear_camera.into_into_dart().into_dart(),
            self.source_camera_id.into_into_dart().into_dart(),
            self.default_main_camera_id.into_into_dart().into_dart(),
            self.framed_focal_mm_override.into_into_dart().into_dart(),
            self.candidates.into_into_dart().into_dart(),
            self.focus_distance_m.into_into_dart().into_dart(),
            self.sensor_diopters.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_camera::CloseFocusHandoffRequest
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::ssot_camera::CloseFocusHandoffRequest>
    for crate::api::ssot_camera::CloseFocusHandoffRequest
{
    fn into_into_dart(self) -> crate::api::ssot_camera::CloseFocusHandoffRequest {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::ssot_camera::CloseFocusHandoffResult {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.target_camera_id.into_into_dart().into_dart(),
            self.target_equivalent_focal_mm.into_into_dart().into_dart(),
            self.crop_factor.into_into_dart().into_dart(),
            self.exit_distance_m.into_into_dart().into_dart(),
            self.is_tele_close_focus.into_into_dart().into_dart(),
            self.min_trigger_diopters.into_into_dart().into_dart(),
            self.should_enter.into_into_dart().into_dart(),
            self.should_exit.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_camera::CloseFocusHandoffResult
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::ssot_camera::CloseFocusHandoffResult>
    for crate::api::ssot_camera::CloseFocusHandoffResult
{
    fn into_into_dart(self) -> crate::api::ssot_camera::CloseFocusHandoffResult {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::grading_extensions::ColorBalanceThreeWay {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.shadow_luma.into_into_dart().into_dart(),
            self.midtone_hue_deg.into_into_dart().into_dart(),
            self.midtone_saturation.into_into_dart().into_dart(),
            self.midtone_luma.into_into_dart().into_dart(),
            self.highlight_luma.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::grading_extensions::ColorBalanceThreeWay
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::grading_extensions::ColorBalanceThreeWay>
    for crate::recipe::grading_extensions::ColorBalanceThreeWay
{
    fn into_into_dart(self) -> crate::recipe::grading_extensions::ColorBalanceThreeWay {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::color_curves::ColorCurvesConfig {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.master_luma.into_into_dart().into_dart(),
            self.red.into_into_dart().into_dart(),
            self.green.into_into_dart().into_dart(),
            self.blue.into_into_dart().into_dart(),
            self.chroma_by_luma.into_into_dart().into_dart(),
            self.chroma_by_chroma.into_into_dart().into_dart(),
            self.guided_oklab_chroma_smooth.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::color_curves::ColorCurvesConfig
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::color_curves::ColorCurvesConfig>
    for crate::recipe::color_curves::ColorCurvesConfig
{
    fn into_into_dart(self) -> crate::recipe::color_curves::ColorCurvesConfig {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::capture::CompositeFramesRequest {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.frames.into_into_dart().into_dart(),
            self.blend_mode.into_into_dart().into_dart(),
            self.auto_ev.into_into_dart().into_dart(),
            self.recipe.into_into_dart().into_dart(),
            self.stock_id.into_into_dart().into_dart(),
            self.format.into_into_dart().into_dart(),
            self.quality.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::capture::CompositeFramesRequest
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::capture::CompositeFramesRequest>
    for crate::api::capture::CompositeFramesRequest
{
    fn into_into_dart(self) -> crate::api::capture::CompositeFramesRequest {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::cross_processing::CrossProcessMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::None => 0.into_dart(),
            Self::E6InC41 => 1.into_dart(),
            Self::C41InE6 => 2.into_dart(),
            Self::ColorChrome => 3.into_dart(),
            Self::ColorChromeBlue => 4.into_dart(),
            Self::LumaSkinPro => 5.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::cross_processing::CrossProcessMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::cross_processing::CrossProcessMode>
    for crate::color_science::cross_processing::CrossProcessMode
{
    fn into_into_dart(self) -> crate::color_science::cross_processing::CrossProcessMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::lut_3d::CustomLutSummary {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.title.into_into_dart().into_dart(),
            self.dimension.into_into_dart().into_dart(),
            self.lattice_points.into_into_dart().into_dart(),
            self.domain_min.into_into_dart().into_dart(),
            self.domain_max.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::lut_3d::CustomLutSummary
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::lut_3d::CustomLutSummary>
    for crate::color_science::lut_3d::CustomLutSummary
{
    fn into_into_dart(self) -> crate::color_science::lut_3d::CustomLutSummary {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::toning::DarkroomToner {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::None => 0.into_dart(),
            Self::Selenium => 1.into_dart(),
            Self::Sepia => 2.into_dart(),
            Self::Cyanotype => 3.into_dart(),
            Self::PlatinumPalladium => 4.into_dart(),
            Self::GoldChloride => 5.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::toning::DarkroomToner
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::toning::DarkroomToner>
    for crate::color_science::toning::DarkroomToner
{
    fn into_into_dart(self) -> crate::color_science::toning::DarkroomToner {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::video::DecodedRgbBmpFrame {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.rgb_bytes.into_into_dart().into_dart(),
            self.width.into_into_dart().into_dart(),
            self.height.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::video::DecodedRgbBmpFrame
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::video::DecodedRgbBmpFrame>
    for crate::api::video::DecodedRgbBmpFrame
{
    fn into_into_dart(self) -> crate::api::video::DecodedRgbBmpFrame {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::optics_and_emulsion::DehazeMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::LocalContrast => 0.into_dart(),
            Self::DarkChannelGuided => 1.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::optics_and_emulsion::DehazeMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::optics_and_emulsion::DehazeMode>
    for crate::recipe::optics_and_emulsion::DehazeMode
{
    fn into_into_dart(self) -> crate::recipe::optics_and_emulsion::DehazeMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::capture::DeliveredCaptureFile {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.developed.into_into_dart().into_dart(),
            self.delivery_format.into_into_dart().into_dart(),
            self.capture_timestamp.into_into_dart().into_dart(),
            self.source_dng_archival.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::capture::DeliveredCaptureFile
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::capture::DeliveredCaptureFile>
    for crate::api::capture::DeliveredCaptureFile
{
    fn into_into_dart(self) -> crate::api::capture::DeliveredCaptureFile {
        self
    }
}
