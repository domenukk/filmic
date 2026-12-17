use super::*;

impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::roll_character::RollCharacter
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::roll_character::RollCharacter>
    for crate::roll_character::RollCharacter
{
    fn into_into_dart(self) -> crate::roll_character::RollCharacter {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::advanced_color::SampledPhotoColor {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.srgb_r.into_into_dart().into_dart(),
            self.srgb_g.into_into_dart().into_dart(),
            self.srgb_b.into_into_dart().into_dart(),
            self.hex.into_into_dart().into_dart(),
            self.oklch_l.into_into_dart().into_dart(),
            self.oklch_c.into_into_dart().into_dart(),
            self.oklch_h_deg.into_into_dart().into_dart(),
            self.suggested_temperature_k.into_into_dart().into_dart(),
            self.suggested_tint.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::advanced_color::SampledPhotoColor
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::advanced_color::SampledPhotoColor>
    for crate::color_science::advanced_color::SampledPhotoColor
{
    fn into_into_dart(self) -> crate::color_science::advanced_color::SampledPhotoColor {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::exposure_limits::SensorExposureCapabilities {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.min_shutter_s.into_into_dart().into_dart(),
            self.max_shutter_s.into_into_dart().into_dart(),
            self.min_iso.into_into_dart().into_dart(),
            self.max_iso.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::exposure_limits::SensorExposureCapabilities
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::exposure_limits::SensorExposureCapabilities>
    for crate::capture::exposure_limits::SensorExposureCapabilities
{
    fn into_into_dart(self) -> crate::capture::exposure_limits::SensorExposureCapabilities {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::modes::SensorLogMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::LinearScene => 0.into_dart(),
            Self::FilmicLog2 => 1.into_dart(),
            Self::AcesCct => 2.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::modes::SensorLogMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::modes::SensorLogMode>
    for crate::recipe::modes::SensorLogMode
{
    fn into_into_dart(self) -> crate::recipe::modes::SensorLogMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::view_transform::SensorRegion {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.left.into_into_dart().into_dart(),
            self.top.into_into_dart().into_dart(),
            self.right.into_into_dart().into_dart(),
            self.bottom.into_into_dart().into_dart(),
            self.center_x.into_into_dart().into_dart(),
            self.center_y.into_into_dart().into_dart(),
            self.norm_x.into_into_dart().into_dart(),
            self.norm_y.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::view_transform::SensorRegion
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::view_transform::SensorRegion>
    for crate::capture::view_transform::SensorRegion
{
    fn into_into_dart(self) -> crate::capture::view_transform::SensorRegion {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::solarization::SolarizationMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::None => 0.into_dart(),
            Self::Subtle => 1.into_dart(),
            Self::Dramatic => 2.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::solarization::SolarizationMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::solarization::SolarizationMode>
    for crate::color_science::solarization::SolarizationMode
{
    fn into_into_dart(self) -> crate::color_science::solarization::SolarizationMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::spectral_filter::SpectralCustomFilter {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.shape.into_into_dart().into_dart(),
            self.lo_nm.into_into_dart().into_dart(),
            self.hi_nm.into_into_dart().into_dart(),
            self.lo_roll_nm.into_into_dart().into_dart(),
            self.hi_roll_nm.into_into_dart().into_dart(),
            self.floor.into_into_dart().into_dart(),
            self.strength.into_into_dart().into_dart(),
            self.compensate_exposure.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::spectral_filter::SpectralCustomFilter
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::spectral_filter::SpectralCustomFilter>
    for crate::color_science::spectral_filter::SpectralCustomFilter
{
    fn into_into_dart(self) -> crate::color_science::spectral_filter::SpectralCustomFilter {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart
    for crate::color_science::spectral_emulsion::SpectralEmulsionMode
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Standard => 0.into_dart(),
            Self::AnalyticalPrintCascade => 1.into_dart(),
            Self::Spectral41BandCascade => 2.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::spectral_emulsion::SpectralEmulsionMode
{
}
impl
    flutter_rust_bridge::IntoIntoDart<crate::color_science::spectral_emulsion::SpectralEmulsionMode>
    for crate::color_science::spectral_emulsion::SpectralEmulsionMode
{
    fn into_into_dart(self) -> crate::color_science::spectral_emulsion::SpectralEmulsionMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart
    for crate::color_science::spectral_emulsion::SpectralEnlargerConfig
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.filter_c.into_into_dart().into_dart(),
            self.filter_m.into_into_dart().into_dart(),
            self.filter_y.into_into_dart().into_dart(),
            self.preflash_ev.into_into_dart().into_dart(),
            self.print_exposure_ev.into_into_dart().into_dart(),
            self.developer_exhaustion.into_into_dart().into_dart(),
            self.negative_profile.into_into_dart().into_dart(),
            self.print_paper.into_into_dart().into_dart(),
            self.paper_contrast.into_into_dart().into_dart(),
            self.print_glare.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::spectral_emulsion::SpectralEnlargerConfig
{
}
impl
    flutter_rust_bridge::IntoIntoDart<
        crate::color_science::spectral_emulsion::SpectralEnlargerConfig,
    > for crate::color_science::spectral_emulsion::SpectralEnlargerConfig
{
    fn into_into_dart(self) -> crate::color_science::spectral_emulsion::SpectralEnlargerConfig {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::spectral_filter::SpectralFilterShape {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Bandpass => 0.into_dart(),
            Self::Shortpass => 1.into_dart(),
            Self::Longpass => 2.into_dart(),
            Self::Notch => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::spectral_filter::SpectralFilterShape
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::spectral_filter::SpectralFilterShape>
    for crate::color_science::spectral_filter::SpectralFilterShape
{
    fn into_into_dart(self) -> crate::color_science::spectral_filter::SpectralFilterShape {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::spectral_filter::SpectralGlassFilter {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::None => 0.into_dart(),
            Self::Wratten8Yellow => 1.into_dart(),
            Self::Wratten21Orange => 2.into_dart(),
            Self::Wratten25Red => 3.into_dart(),
            Self::Wratten11Green => 4.into_dart(),
            Self::Orthochromatic580 => 5.into_dart(),
            Self::Wratten47Blue => 6.into_dart(),
            Self::DidymiumSodiumNotch => 7.into_dart(),
            Self::Orthochromatic550 => 8.into_dart(),
            Self::YellowGreenFoliage => 9.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::spectral_filter::SpectralGlassFilter
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::spectral_filter::SpectralGlassFilter>
    for crate::color_science::spectral_filter::SpectralGlassFilter
{
    fn into_into_dart(self) -> crate::color_science::spectral_filter::SpectralGlassFilter {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::color_curves::SplineControlPoint {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.x.into_into_dart().into_dart(),
            self.y.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::color_curves::SplineControlPoint
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::color_curves::SplineControlPoint>
    for crate::recipe::color_curves::SplineControlPoint
{
    fn into_into_dart(self) -> crate::recipe::color_curves::SplineControlPoint {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::grading_extensions::SpotHealMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Heal => 0.into_dart(),
            Self::Clone => 1.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::grading_extensions::SpotHealMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::grading_extensions::SpotHealMode>
    for crate::recipe::grading_extensions::SpotHealMode
{
    fn into_into_dart(self) -> crate::recipe::grading_extensions::SpotHealMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::spot_heal::SpotHealOffsetSuggestion {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.source_dx.into_into_dart().into_dart(),
            self.source_dy.into_into_dart().into_dart(),
            self.match_error.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::spot_heal::SpotHealOffsetSuggestion
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::spot_heal::SpotHealOffsetSuggestion>
    for crate::color_science::spot_heal::SpotHealOffsetSuggestion
{
    fn into_into_dart(self) -> crate::color_science::spot_heal::SpotHealOffsetSuggestion {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::grading_extensions::SpotHealStroke {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.start_x.into_into_dart().into_dart(),
            self.start_y.into_into_dart().into_dart(),
            self.end_x.into_into_dart().into_dart(),
            self.end_y.into_into_dart().into_dart(),
            self.radius.into_into_dart().into_dart(),
            self.feather.into_into_dart().into_dart(),
            self.source_dx.into_into_dart().into_dart(),
            self.source_dy.into_into_dart().into_dart(),
            self.opacity.into_into_dart().into_dart(),
            self.mode.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::grading_extensions::SpotHealStroke
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::grading_extensions::SpotHealStroke>
    for crate::recipe::grading_extensions::SpotHealStroke
{
    fn into_into_dart(self) -> crate::recipe::grading_extensions::SpotHealStroke {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::exposure_limits::StabilizedExposureReadout {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.display_iso.into_into_dart().into_dart(),
            self.display_shutter_s.into_into_dart().into_dart(),
            self.iso_changed.into_into_dart().into_dart(),
            self.shutter_changed.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::exposure_limits::StabilizedExposureReadout
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::exposure_limits::StabilizedExposureReadout>
    for crate::capture::exposure_limits::StabilizedExposureReadout
{
    fn into_into_dart(self) -> crate::capture::exposure_limits::StabilizedExposureReadout {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::qr::thumbnails::StockCatalogThumbnail {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.stock_id.into_into_dart().into_dart(),
            self.key.into_into_dart().into_dart(),
            self.bmp_bytes.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::qr::thumbnails::StockCatalogThumbnail
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::qr::thumbnails::StockCatalogThumbnail>
    for crate::capture::qr::thumbnails::StockCatalogThumbnail
{
    fn into_into_dart(self) -> crate::capture::qr::thumbnails::StockCatalogThumbnail {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::scopes::SyntheticScenePreset {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::ColorCheckerStudio => 0.into_dart(),
            Self::NeonNightStreet => 1.into_dart(),
            Self::GoldenHourPortrait => 2.into_dart(),
            Self::HighContrastArchitecture => 3.into_dart(),
            Self::MonochromeStillLife => 4.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::scopes::SyntheticScenePreset
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::scopes::SyntheticScenePreset>
    for crate::scopes::SyntheticScenePreset
{
    fn into_into_dart(self) -> crate::scopes::SyntheticScenePreset {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::grading_extensions::TargetedColorSlice {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.target_hue_deg.into_into_dart().into_dart(),
            self.target_chroma.into_into_dart().into_dart(),
            self.target_lightness.into_into_dart().into_dart(),
            self.smoothness_deg.into_into_dart().into_dart(),
            self.hue_shift_deg.into_into_dart().into_dart(),
            self.saturation_delta.into_into_dart().into_dart(),
            self.lightness_delta.into_into_dart().into_dart(),
            self.uniformity.into_into_dart().into_dart(),
            self.isolate_range_preview.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::grading_extensions::TargetedColorSlice
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::grading_extensions::TargetedColorSlice>
    for crate::recipe::grading_extensions::TargetedColorSlice
{
    fn into_into_dart(self) -> crate::recipe::grading_extensions::TargetedColorSlice {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::ssot_camera::ThinLensDofResult {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.near_limit_m.into_into_dart().into_dart(),
            self.far_limit_m.into_into_dart().into_dart(),
            self.hyperfocal_distance_m.into_into_dart().into_dart(),
            self.circle_of_confusion_mm.into_into_dart().into_dart(),
            self.is_far_infinite.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_camera::ThinLensDofResult
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::ssot_camera::ThinLensDofResult>
    for crate::api::ssot_camera::ThinLensDofResult
{
    fn into_into_dart(self) -> crate::api::ssot_camera::ThinLensDofResult {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::transform::TiffOrientation {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::TopLeft => 0.into_dart(),
            Self::TopRight => 1.into_dart(),
            Self::BottomRight => 2.into_dart(),
            Self::BottomLeft => 3.into_dart(),
            Self::LeftTop => 4.into_dart(),
            Self::RightTop => 5.into_dart(),
            Self::RightBottom => 6.into_dart(),
            Self::LeftBottom => 7.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::transform::TiffOrientation
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::transform::TiffOrientation>
    for crate::capture::transform::TiffOrientation
{
    fn into_into_dart(self) -> crate::capture::transform::TiffOrientation {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::presets::ToneCurveSamples {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.x_axis.into_into_dart().into_dart(),
            self.master_luma.into_into_dart().into_dart(),
            self.red.into_into_dart().into_dart(),
            self.green.into_into_dart().into_dart(),
            self.blue.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::presets::ToneCurveSamples
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::presets::ToneCurveSamples>
    for crate::presets::ToneCurveSamples
{
    fn into_into_dart(self) -> crate::presets::ToneCurveSamples {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::modes::TonemapMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::AgX => 0.into_dart(),
            Self::Aces => 1.into_dart(),
            Self::Reinhard => 2.into_dart(),
            Self::Sigmoid => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::modes::TonemapMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::modes::TonemapMode>
    for crate::recipe::modes::TonemapMode
{
    fn into_into_dart(self) -> crate::recipe::modes::TonemapMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::af_tracking::TrackedSubjectKind {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::None => 0.into_dart(),
            Self::Face => 1.into_dart(),
            Self::Object => 2.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::af_tracking::TrackedSubjectKind
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::af_tracking::TrackedSubjectKind>
    for crate::capture::af_tracking::TrackedSubjectKind
{
    fn into_into_dart(self) -> crate::capture::af_tracking::TrackedSubjectKind {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::view_transform::ViewPoint {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.x_norm.into_into_dart().into_dart(),
            self.y_norm.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::view_transform::ViewPoint
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::view_transform::ViewPoint>
    for crate::capture::view_transform::ViewPoint
{
    fn into_into_dart(self) -> crate::capture::view_transform::ViewPoint {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::view_transform::ViewTransform {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.viewport_width.into_into_dart().into_dart(),
            self.viewport_height.into_into_dart().into_dart(),
            self.sensor_width.into_into_dart().into_dart(),
            self.sensor_height.into_into_dart().into_dart(),
            self.fit.into_into_dart().into_dart(),
            self.crop_factor.into_into_dart().into_dart(),
            self.aspect.into_into_dart().into_dart(),
            self.sensor_orientation_degrees.into_into_dart().into_dart(),
            self.lens_facing.into_into_dart().into_dart(),
            self.capture_orientation.into_into_dart().into_dart(),
            self.region_half_size_norm.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::view_transform::ViewTransform
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::view_transform::ViewTransform>
    for crate::capture::view_transform::ViewTransform
{
    fn into_into_dart(self) -> crate::capture::view_transform::ViewTransform {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::scopes::WaveformColumn {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.x_norm.into_into_dart().into_dart(),
            self.min_ire.into_into_dart().into_dart(),
            self.p10_ire.into_into_dart().into_dart(),
            self.median_ire.into_into_dart().into_dart(),
            self.p90_ire.into_into_dart().into_dart(),
            self.max_ire.into_into_dart().into_dart(),
            self.mean_r_ire.into_into_dart().into_dart(),
            self.mean_g_ire.into_into_dart().into_dart(),
            self.mean_b_ire.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive for crate::scopes::WaveformColumn {}
impl flutter_rust_bridge::IntoIntoDart<crate::scopes::WaveformColumn>
    for crate::scopes::WaveformColumn
{
    fn into_into_dart(self) -> crate::scopes::WaveformColumn {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::ssot_camera::WebAutoExposureAction {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::NoChange => 0.into_dart(),
            Self::ApplyManual => 1.into_dart(),
            Self::ReleaseContinuous => 2.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_camera::WebAutoExposureAction
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::ssot_camera::WebAutoExposureAction>
    for crate::api::ssot_camera::WebAutoExposureAction
{
    fn into_into_dart(self) -> crate::api::ssot_camera::WebAutoExposureAction {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::ssot_camera::WebAutoExposureDecision {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.action.into_into_dart().into_dart(),
            self.next_bounded_active.into_into_dart().into_dart(),
            self.unclamped_metered_exposure_ns
                .into_into_dart()
                .into_dart(),
            self.unclamped_metered_iso.into_into_dart().into_dart(),
            self.target_exposure_ns.into_into_dart().into_dart(),
            self.target_iso.into_into_dart().into_dart(),
            self.next_reference_converged_luma_y
                .into_into_dart()
                .into_dart(),
            self.can_release_to_continuous.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_camera::WebAutoExposureDecision
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::ssot_camera::WebAutoExposureDecision>
    for crate::api::ssot_camera::WebAutoExposureDecision
{
    fn into_into_dart(self) -> crate::api::ssot_camera::WebAutoExposureDecision {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::ssot_camera::WebAutoExposureInput {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.limits.into_into_dart().into_dart(),
            self.effective_focal_length_mm.into_into_dart().into_dart(),
            self.sensor_min_exposure_ns.into_into_dart().into_dart(),
            self.sensor_max_exposure_ns.into_into_dart().into_dart(),
            self.sensor_min_iso.into_into_dart().into_dart(),
            self.sensor_max_iso.into_into_dart().into_dart(),
            self.bounded_active.into_into_dart().into_dart(),
            self.metered_exposure_ns.into_into_dart().into_dart(),
            self.metered_iso.into_into_dart().into_dart(),
            self.applied_clamped_exposure_ns
                .into_into_dart()
                .into_dart(),
            self.applied_clamped_iso.into_into_dart().into_dart(),
            self.reference_converged_luma_y.into_into_dart().into_dart(),
            self.measured_luma_y.into_into_dart().into_dart(),
            self.hysteresis_ratio.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_camera::WebAutoExposureInput
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::ssot_camera::WebAutoExposureInput>
    for crate::api::ssot_camera::WebAutoExposureInput
{
    fn into_into_dart(self) -> crate::api::ssot_camera::WebAutoExposureInput {
        self
    }
}

impl SseEncode for String {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Vec<u8>>::sse_encode(self.into_bytes(), serializer);
    }
}

impl SseEncode for crate::api::viewfinder::AfSubjectLockRequest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <crate::capture::af_tracking::AfTrackingMode>::sse_encode(self.mode, serializer);
        <f32>::sse_encode(self.center_x_norm, serializer);
        <f32>::sse_encode(self.center_y_norm, serializer);
        <f32>::sse_encode(self.width_norm, serializer);
        <f32>::sse_encode(self.height_norm, serializer);
    }
}

impl SseEncode for crate::capture::af_tracking::AfTrackingMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::af_tracking::AfTrackingMode::Off => 0,
                crate::capture::af_tracking::AfTrackingMode::FacePriority => 1,
                crate::capture::af_tracking::AfTrackingMode::ObjectTracking => 2,
                crate::capture::af_tracking::AfTrackingMode::FaceAndObject => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::af_tracking::AfTrackingRequest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::capture::af_tracking::AfTrackingMode>::sse_encode(self.mode, serializer);
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <Vec<crate::capture::af_tracking::HardwareFaceRect>>::sse_encode(
            self.hardware_faces,
            serializer,
        );
        <bool>::sse_encode(self.has_anchor_point, serializer);
        <f32>::sse_encode(self.anchor_x_norm, serializer);
        <f32>::sse_encode(self.anchor_y_norm, serializer);
        <bool>::sse_encode(self.has_previous_track, serializer);
        <f32>::sse_encode(self.prev_center_x_norm, serializer);
        <f32>::sse_encode(self.prev_center_y_norm, serializer);
        <f32>::sse_encode(self.prev_width_norm, serializer);
        <f32>::sse_encode(self.prev_height_norm, serializer);
    }
}

impl SseEncode for crate::capture::af_tracking::AfTrackingUpdate {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::capture::af_tracking::AfTrackingMode>::sse_encode(self.mode, serializer);
        <crate::capture::af_tracking::TrackedSubjectKind>::sse_encode(
            self.subject_kind,
            serializer,
        );
        <bool>::sse_encode(self.tracking_locked, serializer);
        <f32>::sse_encode(self.center_x_norm, serializer);
        <f32>::sse_encode(self.center_y_norm, serializer);
        <f32>::sse_encode(self.width_norm, serializer);
        <f32>::sse_encode(self.height_norm, serializer);
        <f32>::sse_encode(self.confidence, serializer);
        <f32>::sse_encode(self.estimated_distance_m, serializer);
    }
}

impl SseEncode for crate::optics::types::AnamorphicCoating {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::optics::types::AnamorphicCoating::CookeBlue => 0,
                crate::optics::types::AnamorphicCoating::VintageAmber => 1,
                crate::optics::types::AnamorphicCoating::MagentaSciFi => 2,
                crate::optics::types::AnamorphicCoating::NeutralWhite => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::optics::types::AnamorphicDesqueeze {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::optics::types::AnamorphicDesqueeze::Spherical1_0x => 0,
                crate::optics::types::AnamorphicDesqueeze::Desqueeze1_25x => 1,
                crate::optics::types::AnamorphicDesqueeze::Desqueeze1_33x => 2,
                crate::optics::types::AnamorphicDesqueeze::Desqueeze1_50x => 3,
                crate::optics::types::AnamorphicDesqueeze::Desqueeze1_60x => 4,
                crate::optics::types::AnamorphicDesqueeze::Desqueeze1_80x => 5,
                crate::optics::types::AnamorphicDesqueeze::Desqueeze2_00x => 6,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::optics::types::ApertureBladeCount {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::optics::types::ApertureBladeCount::Circular => 0,
                crate::optics::types::ApertureBladeCount::Five => 1,
                crate::optics::types::ApertureBladeCount::Six => 2,
                crate::optics::types::ApertureBladeCount::Seven => 3,
                crate::optics::types::ApertureBladeCount::Eight => 4,
                crate::optics::types::ApertureBladeCount::Nine => 5,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::pipeline::dng::archival::ArchivalDngOutcome {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::pipeline::dng::archival::ArchivalDngOutcome::Compressed => 0,
                crate::pipeline::dng::archival::ArchivalDngOutcome::AlreadyCompressed => 1,
                crate::pipeline::dng::archival::ArchivalDngOutcome::NotApplicable => 2,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::pipeline::dng::archival::ArchivalDngReport {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::pipeline::dng::archival::ArchivalDngOutcome>::sse_encode(self.outcome, serializer);
        <u64>::sse_encode(self.original_bytes, serializer);
        <u64>::sse_encode(self.archived_bytes, serializer);
    }
}

impl SseEncode for crate::capture::finishing::AspectFrame {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::finishing::AspectFrame::Native => 0,
                crate::capture::finishing::AspectFrame::Ratio3x2 => 1,
                crate::capture::finishing::AspectFrame::Ratio4x3 => 2,
                crate::capture::finishing::AspectFrame::Ratio1x1 => 3,
                crate::capture::finishing::AspectFrame::Ratio16x9 => 4,
                crate::capture::finishing::AspectFrame::Ratio65x24 => 5,
                crate::capture::finishing::AspectFrame::Ratio2_39x1 => 6,
                crate::capture::finishing::AspectFrame::Ratio1_85x1 => 7,
                crate::capture::finishing::AspectFrame::Ratio4x5 => 8,
                crate::capture::finishing::AspectFrame::Ratio2_35x1 => 9,
                crate::capture::finishing::AspectFrame::Ratio2_76x1 => 10,
                crate::capture::finishing::AspectFrame::Ratio1_66x1 => 11,
                crate::capture::finishing::AspectFrame::Ratio1_375x1 => 12,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::exposure_limits::AutoExposureLimits {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.min_iso, serializer);
        <u32>::sse_encode(self.max_iso, serializer);
        <f64>::sse_encode(self.min_shutter_speed_s, serializer);
        <f64>::sse_encode(self.max_shutter_speed_s, serializer);
        <bool>::sse_encode(self.reciprocal_focal_min_shutter, serializer);
    }
}

impl SseEncode for crate::capture::exposure_limits::AutoExposureReadoutInput {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.raw_iso, serializer);
        <f64>::sse_encode(self.raw_shutter_s, serializer);
        <u32>::sse_encode(self.prev_display_iso, serializer);
        <f64>::sse_encode(self.prev_display_shutter_s, serializer);
        <u32>::sse_encode(self.elapsed_since_iso_change_ms, serializer);
        <u32>::sse_encode(self.elapsed_since_shutter_change_ms, serializer);
        <crate::capture::exposure_limits::AutoExposureLimits>::sse_encode(self.limits, serializer);
        <f32>::sse_encode(self.focal_length_mm, serializer);
    }
}

impl SseEncode for crate::color_science::auto_geometry_and_dust::AutoGeometrySuggestion {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.horizon_roll_deg, serializer);
        <f32>::sse_encode(self.keystone_pitch, serializer);
        <f32>::sse_encode(self.confidence, serializer);
    }
}

impl SseEncode for crate::recipe::edit_document::auto_solve::AutoSolveKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::edit_document::auto_solve::AutoSolveKind::WhiteBalance => 0,
                crate::recipe::edit_document::auto_solve::AutoSolveKind::Tone => 1,
                crate::recipe::edit_document::auto_solve::AutoSolveKind::Denoise => 2,
                crate::recipe::edit_document::auto_solve::AutoSolveKind::Level => 3,
                crate::recipe::edit_document::auto_solve::AutoSolveKind::Dust => 4,
                crate::recipe::edit_document::auto_solve::AutoSolveKind::NegativeDmin => 5,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}
