use super::*;

// Section: rust2dart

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
impl flutter_rust_bridge::IntoDart for crate::presets::CustomLutSummary {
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
    for crate::presets::CustomLutSummary
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::presets::CustomLutSummary>
    for crate::presets::CustomLutSummary
{
    fn into_into_dart(self) -> crate::presets::CustomLutSummary {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::capture::DevelopedCaptureFile {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.output_jpeg_path.into_into_dart().into_dart(),
            self.output_dng_path.into_into_dart().into_dart(),
            self.preview_jpeg_bytes.into_into_dart().into_dart(),
            self.ungraded_preview_jpeg_bytes
                .into_into_dart()
                .into_dart(),
            self.tier.into_into_dart().into_dart(),
            self.plan.into_into_dart().into_dart(),
            self.manifest.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::capture::DevelopedCaptureFile
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::capture::DevelopedCaptureFile>
    for crate::api::capture::DevelopedCaptureFile
{
    fn into_into_dart(self) -> crate::api::capture::DevelopedCaptureFile {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::manifest::DevelopedFrameManifest {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.format_version.into_into_dart().into_dart(),
            self.width.into_into_dart().into_dart(),
            self.height.into_into_dart().into_dart(),
            self.execution_backend.into_into_dart().into_dart(),
            self.processing_time_ms.into_into_dart().into_dart(),
            self.scopes.into_into_dart().into_dart(),
            self.raw_metadata.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::manifest::DevelopedFrameManifest
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::manifest::DevelopedFrameManifest>
    for crate::api::manifest::DevelopedFrameManifest
{
    fn into_into_dart(self) -> crate::api::manifest::DevelopedFrameManifest {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::DevelopedPhotoResult {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.width.into_into_dart().into_dart(),
            self.height.into_into_dart().into_dart(),
            self.jpeg_bytes.into_into_dart().into_dart(),
            self.preview_bmp_bytes.into_into_dart().into_dart(),
            self.ungraded_bmp_bytes.into_into_dart().into_dart(),
            self.dng_bytes.into_into_dart().into_dart(),
            self.scopes.into_into_dart().into_dart(),
            self.execution_backend.into_into_dart().into_dart(),
            self.processing_time_ms.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::DevelopedPhotoResult
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::DevelopedPhotoResult>
    for crate::api::DevelopedPhotoResult
{
    fn into_into_dart(self) -> crate::api::DevelopedPhotoResult {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::EngineStatusInfo {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.engine_version.into_into_dart().into_dart(),
            self.active_backend.into_into_dart().into_dart(),
            self.gpu_accelerated.into_into_dart().into_dart(),
            self.compiled_kernel_count.into_into_dart().into_dart(),
            self.film_stock_count.into_into_dart().into_dart(),
            self.embedded_lut_count.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive for crate::api::EngineStatusInfo {}
impl flutter_rust_bridge::IntoIntoDart<crate::api::EngineStatusInfo>
    for crate::api::EngineStatusInfo
{
    fn into_into_dart(self) -> crate::api::EngineStatusInfo {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::roll_character::FilmExpiry {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Fresh => 0.into_dart(),
            Self::Expired5y => 1.into_dart(),
            Self::Expired15y => 2.into_dart(),
            Self::Expired30y => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::roll_character::FilmExpiry
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::roll_character::FilmExpiry>
    for crate::roll_character::FilmExpiry
{
    fn into_into_dart(self) -> crate::roll_character::FilmExpiry {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::FilmRecipe {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.smart_awb.into_into_dart().into_dart(),
            self.temperature.into_into_dart().into_dart(),
            self.tint.into_into_dart().into_dart(),
            self.smart_exposure.into_into_dart().into_dart(),
            self.shadow_lift.into_into_dart().into_dart(),
            self.highlight_rolloff.into_into_dart().into_dart(),
            self.saturation.into_into_dart().into_dart(),
            self.contrast.into_into_dart().into_dart(),
            self.clarity.into_into_dart().into_dart(),
            self.sharpening.into_into_dart().into_dart(),
            self.denoise_chroma.into_into_dart().into_dart(),
            self.denoise_luma.into_into_dart().into_dart(),
            self.face_priority_weight.into_into_dart().into_dart(),
            self.vignette_amount.into_into_dart().into_dart(),
            self.hdr_intensity.into_into_dart().into_dart(),
            self.curves_midpoint.into_into_dart().into_dart(),
            self.light_leak_intensity.into_into_dart().into_dart(),
            self.halation_amount.into_into_dart().into_dart(),
            self.grain_amount.into_into_dart().into_dart(),
            self.grain_roughness.into_into_dart().into_dart(),
            self.grain_color_correlation.into_into_dart().into_dart(),
            self.chromatic_aberration_amount
                .into_into_dart()
                .into_dart(),
            self.lens_distortion_amount.into_into_dart().into_dart(),
            self.iso.into_into_dart().into_dart(),
            self.exposure_time_ns.into_into_dart().into_dart(),
            self.exposure_compensation.into_into_dart().into_dart(),
            self.film_stock.into_into_dart().into_dart(),
            self.color_matrix.into_into_dart().into_dart(),
            self.name.into_into_dart().into_dart(),
            self.author.into_into_dart().into_dart(),
            self.description.into_into_dart().into_dart(),
            self.peaking_sensitivity.into_into_dart().into_dart(),
            self.peaking_color.into_into_dart().into_dart(),
            self.zebra_stripes_enabled.into_into_dart().into_dart(),
            self.false_color_enabled.into_into_dart().into_dart(),
            self.waveform_enabled.into_into_dart().into_dart(),
            self.curves_toe_r.into_into_dart().into_dart(),
            self.curves_toe_g.into_into_dart().into_dart(),
            self.curves_toe_b.into_into_dart().into_dart(),
            self.curves_shoulder_r.into_into_dart().into_dart(),
            self.curves_shoulder_g.into_into_dart().into_dart(),
            self.curves_shoulder_b.into_into_dart().into_dart(),
            self.hsl_sat_reds.into_into_dart().into_dart(),
            self.hsl_sat_oranges.into_into_dart().into_dart(),
            self.hsl_sat_yellows.into_into_dart().into_dart(),
            self.hsl_sat_greens.into_into_dart().into_dart(),
            self.hsl_sat_cyans.into_into_dart().into_dart(),
            self.hsl_sat_blues.into_into_dart().into_dart(),
            self.hsl_sat_purples.into_into_dart().into_dart(),
            self.hsl_sat_magentas.into_into_dart().into_dart(),
            self.hsl_lum_reds.into_into_dart().into_dart(),
            self.hsl_lum_oranges.into_into_dart().into_dart(),
            self.hsl_lum_yellows.into_into_dart().into_dart(),
            self.hsl_lum_greens.into_into_dart().into_dart(),
            self.hsl_lum_cyans.into_into_dart().into_dart(),
            self.hsl_lum_blues.into_into_dart().into_dart(),
            self.hsl_lum_purples.into_into_dart().into_dart(),
            self.hsl_lum_magentas.into_into_dart().into_dart(),
            self.split_shadow_hue.into_into_dart().into_dart(),
            self.split_shadow_saturation.into_into_dart().into_dart(),
            self.split_highlight_hue.into_into_dart().into_dart(),
            self.split_highlight_saturation.into_into_dart().into_dart(),
            self.split_balance.into_into_dart().into_dart(),
            self.time.into_into_dart().into_dart(),
            self.log_mode.into_into_dart().into_dart(),
            self.tonemap_mode.into_into_dart().into_dart(),
            self.black_level.into_into_dart().into_dart(),
            self.is_raw.into_into_dart().into_dart(),
            self.color_space.into_into_dart().into_dart(),
            self.dpc_threshold.into_into_dart().into_dart(),
            self.gic_threshold.into_into_dart().into_dart(),
            self.lens_shading_r.into_into_dart().into_dart(),
            self.lens_shading_g.into_into_dart().into_dart(),
            self.lens_shading_b.into_into_dart().into_dart(),
            self.local_tonemap_strength.into_into_dart().into_dart(),
            self.mono_contrast_filter.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive for crate::recipe::FilmRecipe {}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::FilmRecipe> for crate::recipe::FilmRecipe {
    fn into_into_dart(self) -> crate::recipe::FilmRecipe {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::presets::FilmStockCategory {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::StandardNeutral => 0.into_dart(),
            Self::ColorNegative => 1.into_dart(),
            Self::SlideChrome => 2.into_dart(),
            Self::BlackAndWhite => 3.into_dart(),
            Self::InstantPrint => 4.into_dart(),
            Self::CinemaTungsten => 5.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::presets::FilmStockCategory
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::presets::FilmStockCategory>
    for crate::presets::FilmStockCategory
{
    fn into_into_dart(self) -> crate::presets::FilmStockCategory {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::presets::FilmStockId {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Standard => 0.into_dart(),
            Self::FadedNewsprint => 1.into_dart(),
            Self::SundayMorning => 2.into_dart(),
            Self::IronAndSilver => 3.into_dart(),
            Self::NostalgicSun => 4.into_dart(),
            Self::Vivid400 => 5.into_dart(),
            Self::Golden200 => 6.into_dart(),
            Self::ClassicBw => 7.into_dart(),
            Self::Kodachrome64 => 8.into_dart(),
            Self::Cinestill800T => 9.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive for crate::presets::FilmStockId {}
impl flutter_rust_bridge::IntoIntoDart<crate::presets::FilmStockId>
    for crate::presets::FilmStockId
{
    fn into_into_dart(self) -> crate::presets::FilmStockId {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::presets::FilmStockPreset {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.id.into_into_dart().into_dart(),
            self.slug.into_into_dart().into_dart(),
            self.name.into_into_dart().into_dart(),
            self.code.into_into_dart().into_dart(),
            self.tagline.into_into_dart().into_dart(),
            self.category.into_into_dart().into_dart(),
            self.iso_native.into_into_dart().into_dart(),
            self.characteristic_summary.into_into_dart().into_dart(),
            self.accent_hex.into_into_dart().into_dart(),
            self.lut_asset_name.into_into_dart().into_dart(),
            self.recipe.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::presets::FilmStockPreset
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::presets::FilmStockPreset>
    for crate::presets::FilmStockPreset
{
    fn into_into_dart(self) -> crate::presets::FilmStockPreset {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::finishing::FinishingPlan {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.stored_size.into_into_dart().into_dart(),
            self.display_crop.into_into_dart().into_dart(),
            self.sensor_crop.into_into_dart().into_dart(),
            self.orientation.into_into_dart().into_dart(),
            self.output_size.into_into_dart().into_dart(),
            self.preview_size.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::finishing::FinishingPlan
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::finishing::FinishingPlan>
    for crate::capture::finishing::FinishingPlan
{
    fn into_into_dart(self) -> crate::capture::finishing::FinishingPlan {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::scopes::FrameScopes {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.luma_histogram.into_into_dart().into_dart(),
            self.red_histogram.into_into_dart().into_dart(),
            self.green_histogram.into_into_dart().into_dart(),
            self.blue_histogram.into_into_dart().into_dart(),
            self.waveform_columns.into_into_dart().into_dart(),
            self.shadow_clipping_ratio.into_into_dart().into_dart(),
            self.highlight_clipping_ratio.into_into_dart().into_dart(),
            self.mean_luma_ire.into_into_dart().into_dart(),
            self.dynamic_range_stops.into_into_dart().into_dart(),
            self.focus_sharpness_score.into_into_dart().into_dart(),
            self.estimated_temperature_k.into_into_dart().into_dart(),
            self.estimated_tint.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive for crate::scopes::FrameScopes {}
impl flutter_rust_bridge::IntoIntoDart<crate::scopes::FrameScopes> for crate::scopes::FrameScopes {
    fn into_into_dart(self) -> crate::scopes::FrameScopes {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::finishing::FramingSpec {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.crop_factor.into_into_dart().into_dart(),
            self.aspect.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::finishing::FramingSpec
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::finishing::FramingSpec>
    for crate::capture::finishing::FramingSpec
{
    fn into_into_dart(self) -> crate::capture::finishing::FramingSpec {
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
impl flutter_rust_bridge::IntoDart for crate::api::manifest::ManifestCodecError {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.kind.into_into_dart().into_dart(),
            self.detail.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::manifest::ManifestCodecError
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::manifest::ManifestCodecError>
    for crate::api::manifest::ManifestCodecError
{
    fn into_into_dart(self) -> crate::api::manifest::ManifestCodecError {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::manifest::ManifestCodecErrorKind {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::MalformedJson => 0.into_dart(),
            Self::MissingFormatVersion => 1.into_dart(),
            Self::UnsupportedFormatVersion => 2.into_dart(),
            Self::InvalidSchema => 3.into_dart(),
            Self::InvalidManifest => 4.into_dart(),
            Self::EncodeFailed => 5.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::manifest::ManifestCodecErrorKind
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::manifest::ManifestCodecErrorKind>
    for crate::api::manifest::ManifestCodecErrorKind
{
    fn into_into_dart(self) -> crate::api::manifest::ManifestCodecErrorKind {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::MonoContrastFilter {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::None => 0.into_dart(),
            Self::Yellow => 1.into_dart(),
            Self::Orange => 2.into_dart(),
            Self::Red => 3.into_dart(),
            Self::Green => 4.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::MonoContrastFilter
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::MonoContrastFilter>
    for crate::recipe::MonoContrastFilter
{
    fn into_into_dart(self) -> crate::recipe::MonoContrastFilter {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::finishing::OutputResolution {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Native => 0.into_dart(),
            Self::Mp24 => 1.into_dart(),
            Self::Mp16 => 2.into_dart(),
            Self::Mp12 => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::finishing::OutputResolution
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::finishing::OutputResolution>
    for crate::capture::finishing::OutputResolution
{
    fn into_into_dart(self) -> crate::capture::finishing::OutputResolution {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::lens::PhysicalCamera {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.camera_id.into_into_dart().into_dart(),
            self.focal_length_mm.into_into_dart().into_dart(),
            self.sensor_width_mm.into_into_dart().into_dart(),
            self.sensor_height_mm.into_into_dart().into_dart(),
            self.pixel_width.into_into_dart().into_dart(),
            self.pixel_height.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::lens::PhysicalCamera
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::lens::PhysicalCamera>
    for crate::capture::lens::PhysicalCamera
{
    fn into_into_dart(self) -> crate::capture::lens::PhysicalCamera {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::transform::PixelRect {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.x.into_into_dart().into_dart(),
            self.y.into_into_dart().into_dart(),
            self.width.into_into_dart().into_dart(),
            self.height.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::transform::PixelRect
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::transform::PixelRect>
    for crate::capture::transform::PixelRect
{
    fn into_into_dart(self) -> crate::capture::transform::PixelRect {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::transform::PixelSize {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.width.into_into_dart().into_dart(),
            self.height.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::transform::PixelSize
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::transform::PixelSize>
    for crate::capture::transform::PixelSize
{
    fn into_into_dart(self) -> crate::capture::transform::PixelSize {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::view_transform::PreviewFit {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Cover => 0.into_dart(),
            Self::Contain => 1.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::view_transform::PreviewFit
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::view_transform::PreviewFit>
    for crate::capture::view_transform::PreviewFit
{
    fn into_into_dart(self) -> crate::capture::view_transform::PreviewFit {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::roll_character::PushPull {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Pull1 => 0.into_dart(),
            Self::BoxSpeed => 1.into_dart(),
            Self::Push1 => 2.into_dart(),
            Self::Push2 => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::roll_character::PushPull
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::roll_character::PushPull>
    for crate::roll_character::PushPull
{
    fn into_into_dart(self) -> crate::roll_character::PushPull {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::RawMetadataInfo {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.make.into_into_dart().into_dart(),
            self.model.into_into_dart().into_dart(),
            self.width.into_into_dart().into_dart(),
            self.height.into_into_dart().into_dart(),
            self.cfa_pattern.into_into_dart().into_dart(),
            self.wb_coeffs.into_into_dart().into_dart(),
            self.black_levels.into_into_dart().into_dart(),
            self.white_levels.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive for crate::api::RawMetadataInfo {}
impl flutter_rust_bridge::IntoIntoDart<crate::api::RawMetadataInfo>
    for crate::api::RawMetadataInfo
{
    fn into_into_dart(self) -> crate::api::RawMetadataInfo {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::roll_character::RollCharacter {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.batch_seed.into_into_dart().into_dart(),
            self.expiry.into_into_dart().into_dart(),
            self.push_pull.into_into_dart().into_dart(),
            self.authentic_leader.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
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
