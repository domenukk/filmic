use super::*;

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

impl SseEncode for String {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Vec<u8>>::sse_encode(self.into_bytes(), serializer);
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
            },
            serializer,
        );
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

impl SseEncode for crate::capture::error::CaptureError {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::capture::error::CaptureErrorKind>::sse_encode(self.kind, serializer);
        <String>::sse_encode(self.detail, serializer);
    }
}

impl SseEncode for crate::capture::error::CaptureErrorKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::error::CaptureErrorKind::InvalidInput => 0,
                crate::capture::error::CaptureErrorKind::Io => 1,
                crate::capture::error::CaptureErrorKind::Decode => 2,
                crate::capture::error::CaptureErrorKind::UnsupportedFormat => 3,
                crate::capture::error::CaptureErrorKind::UnsupportedCfa => 4,
                crate::capture::error::CaptureErrorKind::DimensionMismatch => 5,
                crate::capture::error::CaptureErrorKind::CfaMismatch => 6,
                crate::capture::error::CaptureErrorKind::Develop => 7,
                crate::capture::error::CaptureErrorKind::Encode => 8,
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::finishing::CaptureFinishing {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::capture::finishing::FramingSpec>::sse_encode(self.framing, serializer);
        <crate::capture::transform::TiffOrientation>::sse_encode(self.orientation, serializer);
        <crate::capture::finishing::OutputResolution>::sse_encode(self.output, serializer);
    }
}

impl SseEncode for crate::capture::orientation::CaptureOrientation {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::orientation::CaptureOrientation::Deg0 => 0,
                crate::capture::orientation::CaptureOrientation::Deg90 => 1,
                crate::capture::orientation::CaptureOrientation::Deg180 => 2,
                crate::capture::orientation::CaptureOrientation::Deg270 => 3,
            },
            serializer,
        );
    }
}

impl SseEncode for crate::api::capture::CaptureTier {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::api::capture::CaptureTier::Raw => 0,
                crate::api::capture::CaptureTier::HardwareJpeg => 1,
            },
            serializer,
        );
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

impl SseEncode for crate::api::capture::DevelopedCaptureFile {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.output_jpeg_path, serializer);
        <Option<String>>::sse_encode(self.output_dng_path, serializer);
        <Vec<u8>>::sse_encode(self.preview_jpeg_bytes, serializer);
        <Vec<u8>>::sse_encode(self.ungraded_preview_jpeg_bytes, serializer);
        <crate::api::capture::CaptureTier>::sse_encode(self.tier, serializer);
        <crate::capture::finishing::FinishingPlan>::sse_encode(self.plan, serializer);
        <crate::api::manifest::DevelopedFrameManifest>::sse_encode(self.manifest, serializer);
    }
}

impl SseEncode for crate::api::manifest::DevelopedFrameManifest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.format_version, serializer);
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <String>::sse_encode(self.execution_backend, serializer);
        <f32>::sse_encode(self.processing_time_ms, serializer);
        <crate::scopes::FrameScopes>::sse_encode(self.scopes, serializer);
        <Option<crate::api::RawMetadataInfo>>::sse_encode(self.raw_metadata, serializer);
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

impl SseEncode for crate::roll_character::FilmExpiry {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::roll_character::FilmExpiry::Fresh => 0,
                crate::roll_character::FilmExpiry::Expired5y => 1,
                crate::roll_character::FilmExpiry::Expired15y => 2,
                crate::roll_character::FilmExpiry::Expired30y => 3,
            },
            serializer,
        );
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
        <crate::recipe::MonoContrastFilter>::sse_encode(self.mono_contrast_filter, serializer);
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

impl SseEncode for crate::capture::finishing::FinishingPlan {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::capture::transform::PixelSize>::sse_encode(self.stored_size, serializer);
        <crate::capture::transform::PixelRect>::sse_encode(self.display_crop, serializer);
        <crate::capture::transform::PixelRect>::sse_encode(self.sensor_crop, serializer);
        <crate::capture::transform::TiffOrientation>::sse_encode(self.orientation, serializer);
        <crate::capture::transform::PixelSize>::sse_encode(self.output_size, serializer);
        <crate::capture::transform::PixelSize>::sse_encode(self.preview_size, serializer);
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

impl SseEncode for crate::capture::finishing::FramingSpec {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.crop_factor, serializer);
        <crate::capture::finishing::AspectFrame>::sse_encode(self.aspect, serializer);
    }
}

impl SseEncode for crate::capture::orientation::GravitySource {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::orientation::GravitySource::Gravity => 0,
                crate::capture::orientation::GravitySource::Accelerometer => 1,
                crate::capture::orientation::GravitySource::Fixed => 2,
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::orientation::GravityVector {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.x, serializer);
        <f32>::sse_encode(self.y, serializer);
        <f32>::sse_encode(self.z, serializer);
        <crate::capture::orientation::GravitySource>::sse_encode(self.source, serializer);
    }
}

impl SseEncode for i32 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_i32::<NativeEndian>(self).unwrap();
    }
}

impl SseEncode for crate::capture::orientation::LensFacing {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::orientation::LensFacing::Back => 0,
                crate::capture::orientation::LensFacing::Front => 1,
                crate::capture::orientation::LensFacing::External => 2,
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::lens::LensRoute {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.physical_camera_id, serializer);
        <f32>::sse_encode(self.crop_factor, serializer);
        <f32>::sse_encode(self.equivalent_focal_mm, serializer);
        <f32>::sse_encode(self.effective_megapixels, serializer);
    }
}

impl SseEncode for Vec<String> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <String>::sse_encode(item, serializer);
        }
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

impl SseEncode for Vec<crate::capture::lens::PhysicalCamera> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::capture::lens::PhysicalCamera>::sse_encode(item, serializer);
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

impl SseEncode for crate::api::manifest::ManifestCodecError {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::api::manifest::ManifestCodecErrorKind>::sse_encode(self.kind, serializer);
        <String>::sse_encode(self.detail, serializer);
    }
}

impl SseEncode for crate::api::manifest::ManifestCodecErrorKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::api::manifest::ManifestCodecErrorKind::MalformedJson => 0,
                crate::api::manifest::ManifestCodecErrorKind::MissingFormatVersion => 1,
                crate::api::manifest::ManifestCodecErrorKind::UnsupportedFormatVersion => 2,
                crate::api::manifest::ManifestCodecErrorKind::InvalidSchema => 3,
                crate::api::manifest::ManifestCodecErrorKind::InvalidManifest => 4,
                crate::api::manifest::ManifestCodecErrorKind::EncodeFailed => 5,
            },
            serializer,
        );
    }
}

impl SseEncode for crate::recipe::MonoContrastFilter {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::MonoContrastFilter::None => 0,
                crate::recipe::MonoContrastFilter::Yellow => 1,
                crate::recipe::MonoContrastFilter::Orange => 2,
                crate::recipe::MonoContrastFilter::Red => 3,
                crate::recipe::MonoContrastFilter::Green => 4,
            },
            serializer,
        );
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

impl SseEncode for Option<crate::capture::lens::LensRoute> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::capture::lens::LensRoute>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::api::RawMetadataInfo> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::api::RawMetadataInfo>::sse_encode(value, serializer);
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

impl SseEncode for crate::capture::finishing::OutputResolution {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::finishing::OutputResolution::Native => 0,
                crate::capture::finishing::OutputResolution::Mp24 => 1,
                crate::capture::finishing::OutputResolution::Mp16 => 2,
                crate::capture::finishing::OutputResolution::Mp12 => 3,
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::lens::PhysicalCamera {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.camera_id, serializer);
        <f32>::sse_encode(self.focal_length_mm, serializer);
        <f32>::sse_encode(self.sensor_width_mm, serializer);
        <f32>::sse_encode(self.sensor_height_mm, serializer);
        <u32>::sse_encode(self.pixel_width, serializer);
        <u32>::sse_encode(self.pixel_height, serializer);
    }
}

impl SseEncode for crate::capture::transform::PixelRect {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.x, serializer);
        <u32>::sse_encode(self.y, serializer);
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
    }
}

impl SseEncode for crate::capture::transform::PixelSize {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
    }
}

impl SseEncode for crate::capture::view_transform::PreviewFit {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::view_transform::PreviewFit::Cover => 0,
                crate::capture::view_transform::PreviewFit::Contain => 1,
            },
            serializer,
        );
    }
}

impl SseEncode for crate::roll_character::PushPull {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::roll_character::PushPull::Pull1 => 0,
                crate::roll_character::PushPull::BoxSpeed => 1,
                crate::roll_character::PushPull::Push1 => 2,
                crate::roll_character::PushPull::Push2 => 3,
            },
            serializer,
        );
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

impl SseEncode for crate::roll_character::RollCharacter {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u64>::sse_encode(self.batch_seed, serializer);
        <crate::roll_character::FilmExpiry>::sse_encode(self.expiry, serializer);
        <crate::roll_character::PushPull>::sse_encode(self.push_pull, serializer);
        <bool>::sse_encode(self.authentic_leader, serializer);
    }
}

impl SseEncode for crate::capture::view_transform::SensorRegion {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.left, serializer);
        <u32>::sse_encode(self.top, serializer);
        <u32>::sse_encode(self.right, serializer);
        <u32>::sse_encode(self.bottom, serializer);
        <u32>::sse_encode(self.center_x, serializer);
        <u32>::sse_encode(self.center_y, serializer);
        <f32>::sse_encode(self.norm_x, serializer);
        <f32>::sse_encode(self.norm_y, serializer);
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
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::transform::TiffOrientation {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::transform::TiffOrientation::TopLeft => 0,
                crate::capture::transform::TiffOrientation::TopRight => 1,
                crate::capture::transform::TiffOrientation::BottomRight => 2,
                crate::capture::transform::TiffOrientation::BottomLeft => 3,
                crate::capture::transform::TiffOrientation::LeftTop => 4,
                crate::capture::transform::TiffOrientation::RightTop => 5,
                crate::capture::transform::TiffOrientation::RightBottom => 6,
                crate::capture::transform::TiffOrientation::LeftBottom => 7,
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

impl SseEncode for crate::capture::view_transform::ViewPoint {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.x_norm, serializer);
        <f32>::sse_encode(self.y_norm, serializer);
    }
}

impl SseEncode for crate::capture::view_transform::ViewTransform {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.viewport_width, serializer);
        <f32>::sse_encode(self.viewport_height, serializer);
        <u32>::sse_encode(self.sensor_width, serializer);
        <u32>::sse_encode(self.sensor_height, serializer);
        <crate::capture::view_transform::PreviewFit>::sse_encode(self.fit, serializer);
        <f32>::sse_encode(self.crop_factor, serializer);
        <crate::capture::finishing::AspectFrame>::sse_encode(self.aspect, serializer);
        <i32>::sse_encode(self.sensor_orientation_degrees, serializer);
        <crate::capture::orientation::LensFacing>::sse_encode(self.lens_facing, serializer);
        <crate::capture::orientation::CaptureOrientation>::sse_encode(
            self.capture_orientation,
            serializer,
        );
        <f32>::sse_encode(self.region_half_size_norm, serializer);
    }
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
