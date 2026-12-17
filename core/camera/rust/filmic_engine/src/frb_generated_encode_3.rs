use super::*;

impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::lut_export::FrbLutExportRequest
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::lut_export::FrbLutExportRequest>
    for crate::api::lut_export::FrbLutExportRequest
{
    fn into_into_dart(self) -> crate::api::lut_export::FrbLutExportRequest {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::lut_export::FrbLutExportResult {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.artifacts.into_into_dart().into_dart(),
            self.qa.into_into_dart().into_dart(),
            self.summary.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::lut_export::FrbLutExportResult
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::lut_export::FrbLutExportResult>
    for crate::api::lut_export::FrbLutExportResult
{
    fn into_into_dart(self) -> crate::api::lut_export::FrbLutExportResult {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::ssot_recipe::edit_doc_api::FrbPhotoEditDocument {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.format.into_into_dart().into_dart(),
            self.file_extension.into_into_dart().into_dart(),
            self.next_modifier_id.into_into_dart().into_dart(),
            self.negative.into_into_dart().into_dart(),
            self.stock.into_into_dart().into_dart(),
            self.modifiers.into_into_dart().into_dart(),
            self.color_curves.into_into_dart().into_dart(),
            self.gamut_warning_space.into_into_dart().into_dart(),
            self.channel_isolation_mode.into_into_dart().into_dart(),
            self.dehaze_mode.into_into_dart().into_dart(),
            self.graduated_nd.into_into_dart().into_dart(),
            self.local_contrast_mode.into_into_dart().into_dart(),
            self.local_laplacian_config.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_recipe::edit_doc_api::FrbPhotoEditDocument
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::ssot_recipe::edit_doc_api::FrbPhotoEditDocument>
    for crate::api::ssot_recipe::edit_doc_api::FrbPhotoEditDocument
{
    fn into_into_dart(self) -> crate::api::ssot_recipe::edit_doc_api::FrbPhotoEditDocument {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart
    for crate::api::ssot_recipe::edit_doc_api::FrbPrintFrameVisibility
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.show_film_simulation.into_into_dart().into_dart(),
            self.show_exposure_metadata.into_into_dart().into_dart(),
            self.show_caption_label.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_recipe::edit_doc_api::FrbPrintFrameVisibility
{
}
impl
    flutter_rust_bridge::IntoIntoDart<
        crate::api::ssot_recipe::edit_doc_api::FrbPrintFrameVisibility,
    > for crate::api::ssot_recipe::edit_doc_api::FrbPrintFrameVisibility
{
    fn into_into_dart(self) -> crate::api::ssot_recipe::edit_doc_api::FrbPrintFrameVisibility {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.id.into_into_dart().into_dart(),
            self.enabled.into_into_dart().into_dart(),
            self.strength.into_into_dart().into_dart(),
            self.blend_mode.into_into_dart().into_dart(),
            self.kind.into_into_dart().into_dart(),
            self.stage_scope.into_into_dart().into_dart(),
            self.media_support.into_into_dart().into_dart(),
            self.supports_strip_to_zero.into_into_dart().into_dart(),
            self.allowed_while_roll_locked.into_into_dart().into_dart(),
            self.grain_gauge.into_into_dart().into_dart(),
            self.grain_roughness.into_into_dart().into_dart(),
            self.grain_color_correlation.into_into_dart().into_dart(),
            self.halation_bounces.into_into_dart().into_dart(),
            self.halation_response_mode.into_into_dart().into_dart(),
            self.mist_profile.into_into_dart().into_dart(),
            self.mist_scale.into_into_dart().into_dart(),
            self.mist_warmth.into_into_dart().into_dart(),
            self.spectral_glass_filter.into_into_dart().into_dart(),
            self.mono_contrast_filter.into_into_dart().into_dart(),
            self.infrared_mode.into_into_dart().into_dart(),
            self.flare_anamorphic_streak.into_into_dart().into_dart(),
            self.flare_streak_tint.into_into_dart().into_dart(),
            self.flare_ghost_intensity.into_into_dart().into_dart(),
            self.flare_spectral_dispersion.into_into_dart().into_dart(),
            self.flare_aperture_blades.into_into_dart().into_dart(),
            self.denoise_luma.into_into_dart().into_dart(),
            self.denoise_chroma.into_into_dart().into_dart(),
            self.push_pull_stops.into_into_dart().into_dart(),
            self.cross_process_mode.into_into_dart().into_dart(),
            self.bleach_bypass_mode.into_into_dart().into_dart(),
            self.paper_toner.into_into_dart().into_dart(),
            self.paper_toner_balance.into_into_dart().into_dart(),
            self.solarization_mode.into_into_dart().into_dart(),
            self.solarization_threshold.into_into_dart().into_dart(),
            self.custom_lut_title.into_into_dart().into_dart(),
            self.custom_lut_path.into_into_dart().into_dart(),
            self.print_frame_style.into_into_dart().into_dart(),
            self.print_frame_visibility.into_into_dart().into_dart(),
            self.print_frame_caption_label.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier>
    for crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier
{
    fn into_into_dart(self) -> crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart
    for crate::api::ssot_recipe::edit_doc_api::FrbSavedFilterStackDocument
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.format.into_into_dart().into_dart(),
            self.file_extension.into_into_dart().into_dart(),
            self.name.into_into_dart().into_dart(),
            self.description.into_into_dart().into_dart(),
            self.modifiers.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_recipe::edit_doc_api::FrbSavedFilterStackDocument
{
}
impl
    flutter_rust_bridge::IntoIntoDart<
        crate::api::ssot_recipe::edit_doc_api::FrbSavedFilterStackDocument,
    > for crate::api::ssot_recipe::edit_doc_api::FrbSavedFilterStackDocument
{
    fn into_into_dart(self) -> crate::api::ssot_recipe::edit_doc_api::FrbSavedFilterStackDocument {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart
    for crate::api::ssot_recipe::edit_doc_api::FrbVideoGradeKeyframe
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.time_fraction.into_into_dart().into_dart(),
            self.stock_id.into_into_dart().into_dart(),
            self.recipe.into_into_dart().into_dart(),
            self.crop_zoom.into_into_dart().into_dart(),
            self.pan_x.into_into_dart().into_dart(),
            self.pan_y.into_into_dart().into_dart(),
            self.easing.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_recipe::edit_doc_api::FrbVideoGradeKeyframe
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::ssot_recipe::edit_doc_api::FrbVideoGradeKeyframe>
    for crate::api::ssot_recipe::edit_doc_api::FrbVideoGradeKeyframe
{
    fn into_into_dart(self) -> crate::api::ssot_recipe::edit_doc_api::FrbVideoGradeKeyframe {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::FrbWindowsCameraDevice {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.friendly_name.into_into_dart().into_dart(),
            self.alternative_name.into_into_dart().into_dart(),
            self.lens_facing.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::FrbWindowsCameraDevice
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::FrbWindowsCameraDevice>
    for crate::api::FrbWindowsCameraDevice
{
    fn into_into_dart(self) -> crate::api::FrbWindowsCameraDevice {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::FrbWindowsCameraFormat {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.codec_or_pixel_format.into_into_dart().into_dart(),
            self.width.into_into_dart().into_dart(),
            self.height.into_into_dart().into_dart(),
            self.max_fps.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::FrbWindowsCameraFormat
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::FrbWindowsCameraFormat>
    for crate::api::FrbWindowsCameraFormat
{
    fn into_into_dart(self) -> crate::api::FrbWindowsCameraFormat {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::color_curves::FreeformSplineCurve {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [self.points.into_into_dart().into_dart()].into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::color_curves::FreeformSplineCurve
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::color_curves::FreeformSplineCurve>
    for crate::recipe::color_curves::FreeformSplineCurve
{
    fn into_into_dart(self) -> crate::recipe::color_curves::FreeformSplineCurve {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::color_curves::GamutWarningSpace {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Off => 0.into_dart(),
            Self::Rec709 => 1.into_dart(),
            Self::DisplayP3 => 2.into_dart(),
            Self::Rec2020 => 3.into_dart(),
            Self::SpectralLocus => 4.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::color_curves::GamutWarningSpace
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::color_curves::GamutWarningSpace>
    for crate::recipe::color_curves::GamutWarningSpace
{
    fn into_into_dart(self) -> crate::recipe::color_curves::GamutWarningSpace {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::gps::GpsCoordinates {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.latitude_deg.into_into_dart().into_dart(),
            self.longitude_deg.into_into_dart().into_dart(),
            self.altitude_m.into_into_dart().into_dart(),
            self.timestamp_utc_unix_s.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::gps::GpsCoordinates
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::gps::GpsCoordinates>
    for crate::capture::gps::GpsCoordinates
{
    fn into_into_dart(self) -> crate::capture::gps::GpsCoordinates {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::gps::GpsTaggingMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Off => 0.into_dart(),
            Self::On => 1.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::gps::GpsTaggingMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::gps::GpsTaggingMode>
    for crate::capture::gps::GpsTaggingMode
{
    fn into_into_dart(self) -> crate::capture::gps::GpsTaggingMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::optics_and_emulsion::GraduatedNdRecipe {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.density_stops.into_into_dart().into_dart(),
            self.anchor_x.into_into_dart().into_dart(),
            self.anchor_y.into_into_dart().into_dart(),
            self.angle_deg.into_into_dart().into_dart(),
            self.softness.into_into_dart().into_dart(),
            self.tint_rgb.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::optics_and_emulsion::GraduatedNdRecipe
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::optics_and_emulsion::GraduatedNdRecipe>
    for crate::recipe::optics_and_emulsion::GraduatedNdRecipe
{
    fn into_into_dart(self) -> crate::recipe::optics_and_emulsion::GraduatedNdRecipe {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::orientation::GravitySource {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Gravity => 0.into_dart(),
            Self::Accelerometer => 1.into_dart(),
            Self::Fixed => 2.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::orientation::GravitySource
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::orientation::GravitySource>
    for crate::capture::orientation::GravitySource
{
    fn into_into_dart(self) -> crate::capture::orientation::GravitySource {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::orientation::GravityVector {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.x.into_into_dart().into_dart(),
            self.y.into_into_dart().into_dart(),
            self.z.into_into_dart().into_dart(),
            self.source.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::orientation::GravityVector
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::orientation::GravityVector>
    for crate::capture::orientation::GravityVector
{
    fn into_into_dart(self) -> crate::capture::orientation::GravityVector {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::optics_and_emulsion::HalationResponseMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Additive => 0.into_dart(),
            Self::EnergyConserving => 1.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::optics_and_emulsion::HalationResponseMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::optics_and_emulsion::HalationResponseMode>
    for crate::recipe::optics_and_emulsion::HalationResponseMode
{
    fn into_into_dart(self) -> crate::recipe::optics_and_emulsion::HalationResponseMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::af_tracking::HardwareFaceRect {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.center_x_norm.into_into_dart().into_dart(),
            self.center_y_norm.into_into_dart().into_dart(),
            self.width_norm.into_into_dart().into_dart(),
            self.height_norm.into_into_dart().into_dart(),
            self.confidence.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::af_tracking::HardwareFaceRect
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::af_tracking::HardwareFaceRect>
    for crate::capture::af_tracking::HardwareFaceRect
{
    fn into_into_dart(self) -> crate::capture::af_tracking::HardwareFaceRect {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::video::HardwareLogSource {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::None => 0.into_dart(),
            Self::AppleLog => 1.into_dart(),
            Self::Hlg10 => 2.into_dart(),
            Self::FilmicLogFromRaw => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::video::HardwareLogSource
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::video::HardwareLogSource>
    for crate::api::video::HardwareLogSource
{
    fn into_into_dart(self) -> crate::api::video::HardwareLogSource {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart
    for crate::recipe::optics_and_emulsion::HighlightReconstructConfig
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.mode.into_into_dart().into_dart(),
            self.white_level_scale.into_into_dart().into_dart(),
            self.desat_strength.into_into_dart().into_dart(),
            self.softness.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::optics_and_emulsion::HighlightReconstructConfig
{
}
impl
    flutter_rust_bridge::IntoIntoDart<
        crate::recipe::optics_and_emulsion::HighlightReconstructConfig,
    > for crate::recipe::optics_and_emulsion::HighlightReconstructConfig
{
    fn into_into_dart(self) -> crate::recipe::optics_and_emulsion::HighlightReconstructConfig {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart
    for crate::recipe::optics_and_emulsion::HighlightReconstructMode
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Off => 0.into_dart(),
            Self::OpposedOnly => 1.into_dart(),
            Self::AutoPyramid => 2.into_dart(),
            Self::ForcePyramid => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::optics_and_emulsion::HighlightReconstructMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::optics_and_emulsion::HighlightReconstructMode>
    for crate::recipe::optics_and_emulsion::HighlightReconstructMode
{
    fn into_into_dart(self) -> crate::recipe::optics_and_emulsion::HighlightReconstructMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::orientation::HorizonLevelMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Unavailable => 0.into_dart(),
            Self::Horizon => 1.into_dart(),
            Self::DutchAngle => 2.into_dart(),
            Self::Plumb => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::orientation::HorizonLevelMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::orientation::HorizonLevelMode>
    for crate::capture::orientation::HorizonLevelMode
{
    fn into_into_dart(self) -> crate::capture::orientation::HorizonLevelMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::orientation::HorizonLevelState {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.orientation.into_into_dart().into_dart(),
            self.mode.into_into_dart().into_dart(),
            self.roll_degrees.into_into_dart().into_dart(),
            self.plumb_x_norm.into_into_dart().into_dart(),
            self.plumb_y_norm.into_into_dart().into_dart(),
            self.is_level.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::orientation::HorizonLevelState
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::orientation::HorizonLevelState>
    for crate::capture::orientation::HorizonLevelState
{
    fn into_into_dart(self) -> crate::capture::orientation::HorizonLevelState {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::ssot_camera::ImuOrientationState {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.initialized.into_into_dart().into_dart(),
            self.roll_deg.into_into_dart().into_dart(),
            self.pitch_deg.into_into_dart().into_dart(),
            self.gyro_motion_magnitude_rad_s
                .into_into_dart()
                .into_dart(),
            self.filtered_gravity_x.into_into_dart().into_dart(),
            self.filtered_gravity_y.into_into_dart().into_dart(),
            self.filtered_gravity_z.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_camera::ImuOrientationState
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::ssot_camera::ImuOrientationState>
    for crate::api::ssot_camera::ImuOrientationState
{
    fn into_into_dart(self) -> crate::api::ssot_camera::ImuOrientationState {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::ssot_camera::ImuSampleInput {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.accel_x.into_into_dart().into_dart(),
            self.accel_y.into_into_dart().into_dart(),
            self.accel_z.into_into_dart().into_dart(),
            self.gyro_x_rad_s.into_into_dart().into_dart(),
            self.gyro_y_rad_s.into_into_dart().into_dart(),
            self.gyro_z_rad_s.into_into_dart().into_dart(),
            self.dt_seconds.into_into_dart().into_dart(),
            self.complementary_alpha.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_camera::ImuSampleInput
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::ssot_camera::ImuSampleInput>
    for crate::api::ssot_camera::ImuSampleInput
{
    fn into_into_dart(self) -> crate::api::ssot_camera::ImuSampleInput {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::infrared::InfraredMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::None => 0.into_dart(),
            Self::AerochromeEir => 1.into_dart(),
            Self::WoodEffectBw => 2.into_dart(),
            Self::SuperColor590 => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::infrared::InfraredMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::infrared::InfraredMode>
    for crate::color_science::infrared::InfraredMode
{
    fn into_into_dart(self) -> crate::color_science::infrared::InfraredMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::video_pipeline::keyframes::KeyframeEasing {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Linear => 0.into_dart(),
            Self::Step => 1.into_dart(),
            Self::EaseIn => 2.into_dart(),
            Self::EaseOut => 3.into_dart(),
            Self::Smoothstep => 4.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::video_pipeline::keyframes::KeyframeEasing
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::video_pipeline::keyframes::KeyframeEasing>
    for crate::video_pipeline::keyframes::KeyframeEasing
{
    fn into_into_dart(self) -> crate::video_pipeline::keyframes::KeyframeEasing {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::LensCorrectionMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Auto => 0.into_dart(),
            Self::Off => 1.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::LensCorrectionMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::LensCorrectionMode>
    for crate::recipe::LensCorrectionMode
{
    fn into_into_dart(self) -> crate::recipe::LensCorrectionMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::orientation::LensFacing {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Back => 0.into_dart(),
            Self::Front => 1.into_dart(),
            Self::External => 2.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::orientation::LensFacing
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::orientation::LensFacing>
    for crate::capture::orientation::LensFacing
{
    fn into_into_dart(self) -> crate::capture::orientation::LensFacing {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::lens::LensRoute {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.physical_camera_id.into_into_dart().into_dart(),
            self.crop_factor.into_into_dart().into_dart(),
            self.equivalent_focal_mm.into_into_dart().into_dart(),
            self.effective_megapixels.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::lens::LensRoute
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::lens::LensRoute>
    for crate::capture::lens::LensRoute
{
    fn into_into_dart(self) -> crate::capture::lens::LensRoute {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::LiveViewfinderFrame {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.width.into_into_dart().into_dart(),
            self.height.into_into_dart().into_dart(),
            self.graded_bmp_bytes.into_into_dart().into_dart(),
            self.ungraded_bmp_bytes.into_into_dart().into_dart(),
            self.scopes.into_into_dart().into_dart(),
            self.execution_backend.into_into_dart().into_dart(),
            self.processing_time_ms.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::LiveViewfinderFrame
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::LiveViewfinderFrame>
    for crate::api::LiveViewfinderFrame
{
    fn into_into_dart(self) -> crate::api::LiveViewfinderFrame {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::viewfinder::LiveViewfinderFrameRequest {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.scene.into_into_dart().into_dart(),
            self.width.into_into_dart().into_dart(),
            self.height.into_into_dart().into_dart(),
            self.recipe.into_into_dart().into_dart(),
            self.stock_id.into_into_dart().into_dart(),
            self.iso.into_into_dart().into_dart(),
            self.shutter_speed_s.into_into_dart().into_dart(),
            self.focus_distance_m.into_into_dart().into_dart(),
            self.time_sec.into_into_dart().into_dart(),
            self.use_bayer_raw_pipeline.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::viewfinder::LiveViewfinderFrameRequest
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::viewfinder::LiveViewfinderFrameRequest>
    for crate::api::viewfinder::LiveViewfinderFrameRequest
{
    fn into_into_dart(self) -> crate::api::viewfinder::LiveViewfinderFrameRequest {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::local_layers::LocalAdjustmentLayer {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.enabled.into_into_dart().into_dart(),
            self.kind.into_into_dart().into_dart(),
            self.opacity.into_into_dart().into_dart(),
            self.invert.into_into_dart().into_dart(),
            self.show_mask_overlay.into_into_dart().into_dart(),
            self.feather.into_into_dart().into_dart(),
            self.selectivity.into_into_dart().into_dart(),
            self.start_x.into_into_dart().into_dart(),
            self.start_y.into_into_dart().into_dart(),
            self.end_x.into_into_dart().into_dart(),
            self.end_y.into_into_dart().into_dart(),
            self.center_x.into_into_dart().into_dart(),
            self.center_y.into_into_dart().into_dart(),
            self.radius_x.into_into_dart().into_dart(),
            self.radius_y.into_into_dart().into_dart(),
            self.luma_min.into_into_dart().into_dart(),
            self.luma_max.into_into_dart().into_dart(),
            self.seeds.into_into_dart().into_dart(),
            self.exposure_ev.into_into_dart().into_dart(),
            self.contrast.into_into_dart().into_dart(),
            self.highlights.into_into_dart().into_dart(),
            self.shadows.into_into_dart().into_dart(),
            self.temp_shift.into_into_dart().into_dart(),
            self.tint_shift.into_into_dart().into_dart(),
            self.saturation.into_into_dart().into_dart(),
            self.clarity.into_into_dart().into_dart(),
            self.dehaze.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::local_layers::LocalAdjustmentLayer
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::local_layers::LocalAdjustmentLayer>
    for crate::recipe::local_layers::LocalAdjustmentLayer
{
    fn into_into_dart(self) -> crate::recipe::local_layers::LocalAdjustmentLayer {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::optics_and_emulsion::LocalContrastMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::EdgeAwarePyramid => 0.into_dart(),
            Self::FastLocalLaplacian => 1.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::optics_and_emulsion::LocalContrastMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::optics_and_emulsion::LocalContrastMode>
    for crate::recipe::optics_and_emulsion::LocalContrastMode
{
    fn into_into_dart(self) -> crate::recipe::optics_and_emulsion::LocalContrastMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::optics_and_emulsion::LocalLaplacianConfig {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.detail_fine.into_into_dart().into_dart(),
            self.detail_medium.into_into_dart().into_dart(),
            self.detail_coarse.into_into_dart().into_dart(),
            self.edge_sigma.into_into_dart().into_dart(),
            self.shadow_lift.into_into_dart().into_dart(),
            self.highlight_pull.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::optics_and_emulsion::LocalLaplacianConfig
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::optics_and_emulsion::LocalLaplacianConfig>
    for crate::recipe::optics_and_emulsion::LocalLaplacianConfig
{
    fn into_into_dart(self) -> crate::recipe::optics_and_emulsion::LocalLaplacianConfig {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::local_layers::LocalMaskKind {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::MagicSelect => 0.into_dart(),
            Self::SkyAuto => 1.into_dart(),
            Self::SkinAuto => 2.into_dart(),
            Self::LinearGradient => 3.into_dart(),
            Self::RadialGradient => 4.into_dart(),
            Self::LumaRange => 5.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::local_layers::LocalMaskKind
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::local_layers::LocalMaskKind>
    for crate::recipe::local_layers::LocalMaskKind
{
    fn into_into_dart(self) -> crate::recipe::local_layers::LocalMaskKind {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::loupe_roi::LoupeRoiCropResult {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.width.into_into_dart().into_dart(),
            self.height.into_into_dart().into_dart(),
            self.full_width.into_into_dart().into_dart(),
            self.full_height.into_into_dart().into_dart(),
            self.bmp_bytes.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::loupe_roi::LoupeRoiCropResult
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::loupe_roi::LoupeRoiCropResult>
    for crate::api::loupe_roi::LoupeRoiCropResult
{
    fn into_into_dart(self) -> crate::api::loupe_roi::LoupeRoiCropResult {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::aces_cct::LutHeaderProfile {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Standard => 0.into_dart(),
            Self::LumixRealTimeVLog => 1.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::aces_cct::LutHeaderProfile
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::aces_cct::LutHeaderProfile>
    for crate::color_science::aces_cct::LutHeaderProfile
{
    fn into_into_dart(self) -> crate::color_science::aces_cct::LutHeaderProfile {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::aces_cct::LutInputSpace {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Srgb => 0.into_dart(),
            Self::LinearRec2020 => 1.into_dart(),
            Self::AcesCct => 2.into_dart(),
            Self::AppleLog => 3.into_dart(),
            Self::HlgBt2408 => 4.into_dart(),
            Self::SonySLog3 => 5.into_dart(),
            Self::FujiFLog2 => 6.into_dart(),
            Self::PanasonicVLog => 7.into_dart(),
            Self::ArriLogC3 => 8.into_dart(),
            Self::ArriLogC4 => 9.into_dart(),
            Self::RedLog3G10 => 10.into_dart(),
            Self::DaVinciIntermediate => 11.into_dart(),
            Self::FilmLightTLog => 12.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::aces_cct::LutInputSpace
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::aces_cct::LutInputSpace>
    for crate::color_science::aces_cct::LutInputSpace
{
    fn into_into_dart(self) -> crate::color_science::aces_cct::LutInputSpace {
        self
    }
}
