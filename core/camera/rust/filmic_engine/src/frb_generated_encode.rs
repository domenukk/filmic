// Section: rust2dart

use super::*;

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

impl SseEncode for String {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Vec<u8>>::sse_encode(self.into_bytes(), serializer);
    }
}

impl SseEncode for crate::scopes::AwbAlgorithm {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::scopes::AwbAlgorithm::GrayWorld => 0,
                crate::scopes::AwbAlgorithm::WeightedGrayWorld => 1,
                crate::scopes::AwbAlgorithm::WhitePatch => 2,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::scopes::AwbTelemetry {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.r_gain, serializer);
        <f32>::sse_encode(self.g_gain, serializer);
        <f32>::sse_encode(self.b_gain, serializer);
        <f32>::sse_encode(self.estimated_temperature_k, serializer);
        <f32>::sse_encode(self.estimated_tint, serializer);
    }
}

impl SseEncode for bool {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_u8(self as _).unwrap();
    }
}

impl SseEncode for crate::presets::CustomLutSummary {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.title, serializer);
        <u32>::sse_encode(self.dimension, serializer);
        <u32>::sse_encode(self.lattice_points, serializer);
        <Vec<f32>>::sse_encode(self.domain_min, serializer);
        <Vec<f32>>::sse_encode(self.domain_max, serializer);
    }
}

impl SseEncode for crate::api::DevelopedPhotoResult {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <Vec<u8>>::sse_encode(self.jpeg_bytes, serializer);
        <Vec<u8>>::sse_encode(self.preview_bmp_bytes, serializer);
        <Vec<u8>>::sse_encode(self.ungraded_bmp_bytes, serializer);
        <Option<Vec<u8>>>::sse_encode(self.dng_bytes, serializer);
        <crate::scopes::FrameScopes>::sse_encode(self.scopes, serializer);
        <String>::sse_encode(self.execution_backend, serializer);
        <f32>::sse_encode(self.processing_time_ms, serializer);
    }
}

impl SseEncode for crate::api::EngineStatusInfo {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.engine_version, serializer);
        <String>::sse_encode(self.active_backend, serializer);
        <bool>::sse_encode(self.gpu_accelerated, serializer);
        <u32>::sse_encode(self.compiled_kernel_count, serializer);
        <u32>::sse_encode(self.film_stock_count, serializer);
        <u32>::sse_encode(self.embedded_lut_count, serializer);
    }
}

impl SseEncode for f32 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_f32::<NativeEndian>(self).unwrap();
    }
}

impl SseEncode for crate::recipe::FilmRecipe {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.smart_awb, serializer);
        <f32>::sse_encode(self.temperature, serializer);
        <f32>::sse_encode(self.tint, serializer);
        <bool>::sse_encode(self.smart_exposure, serializer);
        <f32>::sse_encode(self.shadow_lift, serializer);
        <f32>::sse_encode(self.highlight_rolloff, serializer);
        <f32>::sse_encode(self.saturation, serializer);
        <f32>::sse_encode(self.contrast, serializer);
        <f32>::sse_encode(self.clarity, serializer);
        <f32>::sse_encode(self.sharpening, serializer);
        <f32>::sse_encode(self.denoise_chroma, serializer);
        <f32>::sse_encode(self.denoise_luma, serializer);
        <f32>::sse_encode(self.face_priority_weight, serializer);
        <f32>::sse_encode(self.vignette_amount, serializer);
        <f32>::sse_encode(self.hdr_intensity, serializer);
        <f32>::sse_encode(self.curves_midpoint, serializer);
        <f32>::sse_encode(self.light_leak_intensity, serializer);
        <f32>::sse_encode(self.halation_amount, serializer);
        <f32>::sse_encode(self.grain_amount, serializer);
        <f32>::sse_encode(self.grain_roughness, serializer);
        <f32>::sse_encode(self.grain_color_correlation, serializer);
        <f32>::sse_encode(self.chromatic_aberration_amount, serializer);
        <f32>::sse_encode(self.lens_distortion_amount, serializer);
        <u32>::sse_encode(self.iso, serializer);
        <u64>::sse_encode(self.exposure_time_ns, serializer);
        <f32>::sse_encode(self.exposure_compensation, serializer);
        <String>::sse_encode(self.film_stock, serializer);
        <Vec<f32>>::sse_encode(self.color_matrix, serializer);
        <String>::sse_encode(self.name, serializer);
        <String>::sse_encode(self.author, serializer);
        <String>::sse_encode(self.description, serializer);
        <f32>::sse_encode(self.peaking_sensitivity, serializer);
        <i32>::sse_encode(self.peaking_color, serializer);
        <bool>::sse_encode(self.zebra_stripes_enabled, serializer);
        <bool>::sse_encode(self.false_color_enabled, serializer);
        <bool>::sse_encode(self.waveform_enabled, serializer);
        <f32>::sse_encode(self.curves_toe_r, serializer);
        <f32>::sse_encode(self.curves_toe_g, serializer);
        <f32>::sse_encode(self.curves_toe_b, serializer);
        <f32>::sse_encode(self.curves_shoulder_r, serializer);
        <f32>::sse_encode(self.curves_shoulder_g, serializer);
        <f32>::sse_encode(self.curves_shoulder_b, serializer);
        <f32>::sse_encode(self.hsl_sat_reds, serializer);
        <f32>::sse_encode(self.hsl_sat_oranges, serializer);
        <f32>::sse_encode(self.hsl_sat_yellows, serializer);
        <f32>::sse_encode(self.hsl_sat_greens, serializer);
        <f32>::sse_encode(self.hsl_sat_cyans, serializer);
        <f32>::sse_encode(self.hsl_sat_blues, serializer);
        <f32>::sse_encode(self.hsl_sat_purples, serializer);
        <f32>::sse_encode(self.hsl_sat_magentas, serializer);
        <f32>::sse_encode(self.hsl_lum_reds, serializer);
        <f32>::sse_encode(self.hsl_lum_oranges, serializer);
        <f32>::sse_encode(self.hsl_lum_yellows, serializer);
        <f32>::sse_encode(self.hsl_lum_greens, serializer);
        <f32>::sse_encode(self.hsl_lum_cyans, serializer);
        <f32>::sse_encode(self.hsl_lum_blues, serializer);
        <f32>::sse_encode(self.hsl_lum_purples, serializer);
        <f32>::sse_encode(self.hsl_lum_magentas, serializer);
        <f32>::sse_encode(self.split_shadow_hue, serializer);
        <f32>::sse_encode(self.split_shadow_saturation, serializer);
        <f32>::sse_encode(self.split_highlight_hue, serializer);
        <f32>::sse_encode(self.split_highlight_saturation, serializer);
        <f32>::sse_encode(self.split_balance, serializer);
        <f32>::sse_encode(self.time, serializer);
        <i32>::sse_encode(self.log_mode, serializer);
        <i32>::sse_encode(self.tonemap_mode, serializer);
        <f32>::sse_encode(self.black_level, serializer);
        <i32>::sse_encode(self.is_raw, serializer);
        <String>::sse_encode(self.color_space, serializer);
        <f32>::sse_encode(self.dpc_threshold, serializer);
        <f32>::sse_encode(self.gic_threshold, serializer);
        <f32>::sse_encode(self.lens_shading_r, serializer);
        <f32>::sse_encode(self.lens_shading_g, serializer);
        <f32>::sse_encode(self.lens_shading_b, serializer);
        <f32>::sse_encode(self.local_tonemap_strength, serializer);
    }
}

impl SseEncode for crate::presets::FilmStockCategory {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::presets::FilmStockCategory::StandardNeutral => 0,
                crate::presets::FilmStockCategory::ColorNegative => 1,
                crate::presets::FilmStockCategory::SlideChrome => 2,
                crate::presets::FilmStockCategory::BlackAndWhite => 3,
                crate::presets::FilmStockCategory::InstantPrint => 4,
                crate::presets::FilmStockCategory::CinemaTungsten => 5,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::presets::FilmStockId {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::presets::FilmStockId::Standard => 0,
                crate::presets::FilmStockId::FadedNewsprint => 1,
                crate::presets::FilmStockId::SundayMorning => 2,
                crate::presets::FilmStockId::IronAndSilver => 3,
                crate::presets::FilmStockId::NostalgicSun => 4,
                crate::presets::FilmStockId::Vivid400 => 5,
                crate::presets::FilmStockId::Golden200 => 6,
                crate::presets::FilmStockId::ClassicBw => 7,
                crate::presets::FilmStockId::Kodachrome64 => 8,
                crate::presets::FilmStockId::Cinestill800T => 9,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::presets::FilmStockPreset {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::presets::FilmStockId>::sse_encode(self.id, serializer);
        <String>::sse_encode(self.slug, serializer);
        <String>::sse_encode(self.name, serializer);
        <String>::sse_encode(self.code, serializer);
        <String>::sse_encode(self.tagline, serializer);
        <crate::presets::FilmStockCategory>::sse_encode(self.category, serializer);
        <u32>::sse_encode(self.iso_native, serializer);
        <String>::sse_encode(self.characteristic_summary, serializer);
        <u32>::sse_encode(self.accent_hex, serializer);
        <Option<String>>::sse_encode(self.lut_asset_name, serializer);
        <crate::recipe::FilmRecipe>::sse_encode(self.recipe, serializer);
    }
}

impl SseEncode for crate::scopes::FrameScopes {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Vec<u32>>::sse_encode(self.luma_histogram, serializer);
        <Vec<u32>>::sse_encode(self.red_histogram, serializer);
        <Vec<u32>>::sse_encode(self.green_histogram, serializer);
        <Vec<u32>>::sse_encode(self.blue_histogram, serializer);
        <Vec<crate::scopes::WaveformColumn>>::sse_encode(self.waveform_columns, serializer);
        <f32>::sse_encode(self.shadow_clipping_ratio, serializer);
        <f32>::sse_encode(self.highlight_clipping_ratio, serializer);
        <f32>::sse_encode(self.mean_luma_ire, serializer);
        <f32>::sse_encode(self.dynamic_range_stops, serializer);
        <f32>::sse_encode(self.focus_sharpness_score, serializer);
        <f32>::sse_encode(self.estimated_temperature_k, serializer);
        <f32>::sse_encode(self.estimated_tint, serializer);
    }
}

impl SseEncode for i32 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_i32::<NativeEndian>(self).unwrap();
    }
}

impl SseEncode for Vec<crate::presets::FilmStockPreset> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::presets::FilmStockPreset>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<Vec<u8>> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <Vec<u8>>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<f32> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <f32>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<u16> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <u16>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<u32> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <u32>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<u8> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <u8>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<crate::scopes::WaveformColumn> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::scopes::WaveformColumn>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for crate::api::LiveViewfinderFrame {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <Vec<u8>>::sse_encode(self.graded_bmp_bytes, serializer);
        <Vec<u8>>::sse_encode(self.ungraded_bmp_bytes, serializer);
        <crate::scopes::FrameScopes>::sse_encode(self.scopes, serializer);
        <String>::sse_encode(self.execution_backend, serializer);
        <f32>::sse_encode(self.processing_time_ms, serializer);
    }
}

impl SseEncode for Option<String> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <String>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::presets::FilmStockId> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::presets::FilmStockId>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<Vec<u8>> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <Vec<u8>>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for crate::api::RawMetadataInfo {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.make, serializer);
        <String>::sse_encode(self.model, serializer);
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <String>::sse_encode(self.cfa_pattern, serializer);
        <Vec<f32>>::sse_encode(self.wb_coeffs, serializer);
        <Vec<u16>>::sse_encode(self.black_levels, serializer);
        <Vec<u16>>::sse_encode(self.white_levels, serializer);
    }
}

impl SseEncode for crate::scopes::SyntheticScenePreset {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::scopes::SyntheticScenePreset::ColorCheckerStudio => 0,
                crate::scopes::SyntheticScenePreset::NeonNightStreet => 1,
                crate::scopes::SyntheticScenePreset::GoldenHourPortrait => 2,
                crate::scopes::SyntheticScenePreset::HighContrastArchitecture => 3,
                crate::scopes::SyntheticScenePreset::MonochromeStillLife => 4,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::presets::ToneCurveSamples {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Vec<f32>>::sse_encode(self.x_axis, serializer);
        <Vec<f32>>::sse_encode(self.master_luma, serializer);
        <Vec<f32>>::sse_encode(self.red, serializer);
        <Vec<f32>>::sse_encode(self.green, serializer);
        <Vec<f32>>::sse_encode(self.blue, serializer);
    }
}

impl SseEncode for u16 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_u16::<NativeEndian>(self).unwrap();
    }
}

impl SseEncode for u32 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_u32::<NativeEndian>(self).unwrap();
    }
}

impl SseEncode for u64 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_u64::<NativeEndian>(self).unwrap();
    }
}

impl SseEncode for u8 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_u8(self).unwrap();
    }
}

impl SseEncode for () {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {}
}

impl SseEncode for crate::scopes::WaveformColumn {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.x_norm, serializer);
        <f32>::sse_encode(self.min_ire, serializer);
        <f32>::sse_encode(self.p10_ire, serializer);
        <f32>::sse_encode(self.median_ire, serializer);
        <f32>::sse_encode(self.p90_ire, serializer);
        <f32>::sse_encode(self.max_ire, serializer);
        <f32>::sse_encode(self.mean_r_ire, serializer);
        <f32>::sse_encode(self.mean_g_ire, serializer);
        <f32>::sse_encode(self.mean_b_ire, serializer);
    }
}

#[cfg(not(target_family = "wasm"))]
mod io {
    // This file is automatically generated, so please do not edit it.
    // @generated by `flutter_rust_bridge`@ 2.8.0.

    // Section: imports

    use flutter_rust_bridge::{
        Handler, IntoIntoDart,
        for_generated::{
            Lifetimeable, Lockable,
            byteorder::{NativeEndian, ReadBytesExt, WriteBytesExt},
            transform_result_dco,
        },
    };

    use super::*;

    // Section: boilerplate

    flutter_rust_bridge::frb_generated_boilerplate_io!();
}
#[cfg(not(target_family = "wasm"))]
pub use io::*;

/// cbindgen:ignore
#[cfg(target_family = "wasm")]
mod web {
    // This file is automatically generated, so please do not edit it.
    // @generated by `flutter_rust_bridge`@ 2.8.0.

    // Section: imports

    use flutter_rust_bridge::{
        Handler, IntoIntoDart,
        for_generated::{
            Lifetimeable, Lockable,
            byteorder::{NativeEndian, ReadBytesExt, WriteBytesExt},
            transform_result_dco, wasm_bindgen,
            wasm_bindgen::prelude::*,
        },
    };

    use super::*;

    // Section: boilerplate

    flutter_rust_bridge::frb_generated_boilerplate_web!();
}
#[cfg(target_family = "wasm")]
pub use web::*;
