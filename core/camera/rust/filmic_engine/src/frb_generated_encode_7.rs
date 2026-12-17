use super::*;

impl SseEncode for crate::recipe::edit_document::FilmSimLook {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.name, serializer);
        <String>::sse_encode(self.author, serializer);
        <String>::sse_encode(self.description, serializer);
        <Option<crate::presets::FilmStockId>>::sse_encode(self.film_stock, serializer);
        <f32>::sse_encode(self.stock_intensity, serializer);
        <Vec<f32>>::sse_encode(self.color_matrix, serializer);
        <crate::recipe::modes::TonemapMode>::sse_encode(self.tonemap_mode, serializer);
        <f32>::sse_encode(self.hdr_headroom, serializer);
        <f32>::sse_encode(self.dir_coupler_strength, serializer);
        <crate::color_science::darkroom_chemistry::DirCouplerMode>::sse_encode(
            self.dir_coupler_mode,
            serializer,
        );
        <crate::color_science::spectral_emulsion::SpectralEmulsionMode>::sse_encode(
            self.spectral_emulsion_mode,
            serializer,
        );
        <Option<crate::color_science::spectral_emulsion::SpectralEnlargerConfig>>::sse_encode(
            self.spectral_enlarger_config,
            serializer,
        );
        <Option<crate::color_science::spectral_filter::SpectralCustomFilter>>::sse_encode(
            self.spectral_custom_filter,
            serializer,
        );
        <f32>::sse_encode(self.default_exposure_ev, serializer);
        <f32>::sse_encode(self.awb_shift_kelvin, serializer);
        <f32>::sse_encode(self.awb_shift_tint, serializer);
        <f32>::sse_encode(self.contrast, serializer);
        <f32>::sse_encode(self.curves_midpoint, serializer);
        <f32>::sse_encode(self.hd_gamma, serializer);
        <f32>::sse_encode(self.hd_toe, serializer);
        <f32>::sse_encode(self.hd_shoulder, serializer);
        <f32>::sse_encode(self.curves_toe_r, serializer);
        <f32>::sse_encode(self.curves_toe_g, serializer);
        <f32>::sse_encode(self.curves_toe_b, serializer);
        <f32>::sse_encode(self.curves_shoulder_r, serializer);
        <f32>::sse_encode(self.curves_shoulder_g, serializer);
        <f32>::sse_encode(self.curves_shoulder_b, serializer);
        <f32>::sse_encode(self.saturation, serializer);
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
        <f32>::sse_encode(self.hsl_hue_red, serializer);
        <f32>::sse_encode(self.hsl_hue_orange, serializer);
        <f32>::sse_encode(self.hsl_hue_yellow, serializer);
        <f32>::sse_encode(self.hsl_hue_green, serializer);
        <f32>::sse_encode(self.hsl_hue_aqua, serializer);
        <f32>::sse_encode(self.hsl_hue_blue, serializer);
        <f32>::sse_encode(self.hsl_hue_purple, serializer);
        <f32>::sse_encode(self.hsl_hue_magenta, serializer);
        <f32>::sse_encode(self.split_shadow_hue, serializer);
        <f32>::sse_encode(self.split_shadow_saturation, serializer);
        <f32>::sse_encode(self.split_highlight_hue, serializer);
        <f32>::sse_encode(self.split_highlight_saturation, serializer);
        <f32>::sse_encode(self.split_balance, serializer);
        <crate::recipe::grading_extensions::ColorBalanceThreeWay>::sse_encode(
            self.color_balance_three_way,
            serializer,
        );
        <crate::presets::FilmFormatGauge>::sse_encode(self.base_film_format_gauge, serializer);
        <f32>::sse_encode(self.base_grain_amount, serializer);
        <f32>::sse_encode(self.base_grain_roughness, serializer);
        <f32>::sse_encode(self.base_grain_color_correlation, serializer);
        <f32>::sse_encode(self.base_halation_amount, serializer);
        <u32>::sse_encode(self.base_halation_bounces, serializer);
        <crate::recipe::optics_and_emulsion::HalationResponseMode>::sse_encode(
            self.base_halation_energy_conserving,
            serializer,
        );
        <f32>::sse_encode(self.base_halation_highlight_boost, serializer);
        <crate::color_science::diffusion_psf::OpticalMistProfile>::sse_encode(
            self.base_optical_mist_profile,
            serializer,
        );
        <f32>::sse_encode(self.base_optical_mist_strength, serializer);
        <f32>::sse_encode(self.base_optical_mist_scale, serializer);
        <f32>::sse_encode(self.base_optical_mist_warmth, serializer);
        <f32>::sse_encode(self.base_diffusion_amount, serializer);
        <crate::color_science::spectral_filter::SpectralGlassFilter>::sse_encode(
            self.base_spectral_glass_filter,
            serializer,
        );
        <crate::recipe::MonoContrastFilter>::sse_encode(self.base_mono_contrast_filter, serializer);
        <crate::color_science::infrared::InfraredMode>::sse_encode(
            self.base_infrared_mode,
            serializer,
        );
        <f32>::sse_encode(self.base_infrared_intensity, serializer);
        <f32>::sse_encode(self.base_light_leak_intensity, serializer);
        <f32>::sse_encode(self.base_vignette_amount, serializer);
        <f32>::sse_encode(self.base_vignette_midpoint, serializer);
        <f32>::sse_encode(self.base_vignette_feather, serializer);
        <f32>::sse_encode(self.base_flare_anamorphic_streak, serializer);
        <crate::optics::types::AnamorphicCoating>::sse_encode(
            self.base_flare_streak_tint,
            serializer,
        );
        <f32>::sse_encode(self.base_flare_ghost_intensity, serializer);
        <f32>::sse_encode(self.base_spectral_dispersion_amount, serializer);
        <crate::optics::types::ApertureBladeCount>::sse_encode(
            self.base_aperture_blades,
            serializer,
        );
        <f32>::sse_encode(self.base_clarity, serializer);
        <f32>::sse_encode(self.base_dehaze_amount, serializer);
        <crate::color_science::cross_processing::CrossProcessMode>::sse_encode(
            self.base_cross_process_mode,
            serializer,
        );
        <crate::color_science::bleach_bypass::BleachBypassMode>::sse_encode(
            self.base_bleach_bypass_mode,
            serializer,
        );
        <f32>::sse_encode(self.base_bleach_bypass_intensity, serializer);
        <crate::color_science::toning::DarkroomToner>::sse_encode(
            self.base_darkroom_toner,
            serializer,
        );
        <f32>::sse_encode(self.base_toner_intensity, serializer);
        <f32>::sse_encode(self.base_toner_balance, serializer);
        <crate::color_science::solarization::SolarizationMode>::sse_encode(
            self.base_solarization_mode,
            serializer,
        );
        <f32>::sse_encode(self.base_solarization_intensity, serializer);
        <f32>::sse_encode(self.base_solarization_threshold, serializer);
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
                crate::presets::FilmStockCategory::CompactDigital => 6,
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
                crate::presets::FilmStockId::Chrome64 => 8,
                crate::presets::FilmStockId::Tungsten800T => 9,
                crate::presets::FilmStockId::CompactCcd => 10,
                crate::presets::FilmStockId::StreetNeg => 11,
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

impl SseEncode for crate::recipe::edit_document::modifiers::FilmicDocumentFormat {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::edit_document::modifiers::FilmicDocumentFormat::RecipeV1 => 0,
                crate::recipe::edit_document::modifiers::FilmicDocumentFormat::EditDocV2 => 1,
                crate::recipe::edit_document::modifiers::FilmicDocumentFormat::FilterStackV1 => 2,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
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

impl SseEncode for crate::recipe::modes::FocusPeakingColor {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::modes::FocusPeakingColor::Red => 0,
                crate::recipe::modes::FocusPeakingColor::Green => 1,
                crate::recipe::modes::FocusPeakingColor::Blue => 2,
                crate::recipe::modes::FocusPeakingColor::Yellow => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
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
        <Vec<f32>>::sse_encode(self.vectorscope_bins, serializer);
        <Vec<f32>>::sse_encode(self.rgb_parade_bins, serializer);
    }
}

impl SseEncode for crate::optics::types::FramingAspectRatio {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::optics::types::FramingAspectRatio::OpenGate => 0,
                crate::optics::types::FramingAspectRatio::Ratio16x9 => 1,
                crate::optics::types::FramingAspectRatio::Ratio1_85x1 => 2,
                crate::optics::types::FramingAspectRatio::Ratio2_35x1 => 3,
                crate::optics::types::FramingAspectRatio::Ratio2_39x1 => 4,
                crate::optics::types::FramingAspectRatio::Ratio2_76x1 => 5,
                crate::optics::types::FramingAspectRatio::Ratio1_66x1 => 6,
                crate::optics::types::FramingAspectRatio::Ratio1_375x1 => 7,
                crate::optics::types::FramingAspectRatio::Ratio1x1 => 8,
                crate::optics::types::FramingAspectRatio::Ratio4x5 => 9,
                crate::optics::types::FramingAspectRatio::Ratio65x24 => 10,
                crate::optics::types::FramingAspectRatio::Ratio3x2 => 11,
                crate::optics::types::FramingAspectRatio::Ratio4x3 => 12,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::optics::types::FramingMaskOpacity {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::optics::types::FramingMaskOpacity::Solid100 => 0,
                crate::optics::types::FramingMaskOpacity::Matte75 => 1,
                crate::optics::types::FramingMaskOpacity::Matte50 => 2,
                crate::optics::types::FramingMaskOpacity::LinesOnly => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::finishing::FramingSpec {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.crop_factor, serializer);
        <crate::capture::finishing::AspectFrame>::sse_encode(self.aspect, serializer);
    }
}

impl SseEncode for crate::api::ssot_recipe::FrbInteractiveLodKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::api::ssot_recipe::FrbInteractiveLodKind::Full => 0,
                crate::api::ssot_recipe::FrbInteractiveLodKind::Scrubbing => 1,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::api::ssot_recipe::FrbInteractiveLodMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::api::ssot_recipe::FrbInteractiveLodKind>::sse_encode(self.kind, serializer);
        <u32>::sse_encode(self.scrubbing_divisor, serializer);
    }
}

impl SseEncode for crate::api::lut_export::FrbLutExportArtifact {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.relative_path, serializer);
        <Vec<u8>>::sse_encode(self.bytes, serializer);
    }
}

impl SseEncode for crate::api::lut_export::FrbLutExportFormat {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::api::lut_export::FrbLutExportFormat::Cube => 0,
                crate::api::lut_export::FrbLutExportFormat::Autodesk3dl => 1,
                crate::api::lut_export::FrbLutExportFormat::HaldPng16 => 2,
                crate::api::lut_export::FrbLutExportFormat::OcioV2Single => 3,
                crate::api::lut_export::FrbLutExportFormat::CubeSplitNegPrint => 4,
                crate::api::lut_export::FrbLutExportFormat::OcioV2SplitNegPrint => 5,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::api::lut_export::FrbLutExportQaSummary {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.dimension, serializer);
        <u32>::sse_encode(self.negative_jacobian_cells, serializer);
        <u32>::sse_encode(self.neutral_reversals, serializer);
        <f32>::sse_encode(self.max_second_diff, serializer);
        <f32>::sse_encode(self.mean_delta_e00, serializer);
        <f32>::sse_encode(self.p99_delta_e00, serializer);
        <f32>::sse_encode(self.max_delta_e00, serializer);
        <bool>::sse_encode(self.low_split_dimension_warning, serializer);
    }
}

impl SseEncode for crate::api::lut_export::FrbLutExportRequest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::recipe::FilmRecipe>::sse_encode(self.recipe, serializer);
        <Option<crate::presets::FilmStockId>>::sse_encode(self.stock_id, serializer);
        <String>::sse_encode(self.title, serializer);
        <String>::sse_encode(self.file_stem, serializer);
        <crate::api::lut_export::FrbLutExportFormat>::sse_encode(self.format, serializer);
        <crate::color_science::aces_cct::LutInputSpace>::sse_encode(self.input_space, serializer);
        <crate::color_science::working_space::OutputColorSpace>::sse_encode(
            self.output_space,
            serializer,
        );
        <u32>::sse_encode(self.dimension, serializer);
        <u8>::sse_encode(self.hald_level, serializer);
        <crate::color_science::aces_cct::LutHeaderProfile>::sse_encode(
            self.header_profile,
            serializer,
        );
        <Option<f32>>::sse_encode(self.sdr_headroom_stops, serializer);
        <bool>::sse_encode(self.run_qa, serializer);
    }
}

impl SseEncode for crate::api::lut_export::FrbLutExportResult {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Vec<crate::api::lut_export::FrbLutExportArtifact>>::sse_encode(self.artifacts, serializer);
        <Option<crate::api::lut_export::FrbLutExportQaSummary>>::sse_encode(self.qa, serializer);
        <String>::sse_encode(self.summary, serializer);
    }
}

impl SseEncode for crate::api::ssot_recipe::edit_doc_api::FrbPhotoEditDocument {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::recipe::edit_document::modifiers::FilmicDocumentFormat>::sse_encode(
            self.format,
            serializer,
        );
        <String>::sse_encode(self.file_extension, serializer);
        <u64>::sse_encode(self.next_modifier_id, serializer);
        <crate::recipe::edit_document::NegativeDevelopState>::sse_encode(self.negative, serializer);
        <crate::recipe::edit_document::FilmSimLook>::sse_encode(self.stock, serializer);
        <Vec<crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier>>::sse_encode(
            self.modifiers,
            serializer,
        );
        <Option<crate::recipe::color_curves::ColorCurvesConfig>>::sse_encode(
            self.color_curves,
            serializer,
        );
        <crate::recipe::color_curves::GamutWarningSpace>::sse_encode(
            self.gamut_warning_space,
            serializer,
        );
        <crate::recipe::color_curves::ChannelIsolationMode>::sse_encode(
            self.channel_isolation_mode,
            serializer,
        );
        <crate::recipe::optics_and_emulsion::DehazeMode>::sse_encode(self.dehaze_mode, serializer);
        <Option<crate::recipe::optics_and_emulsion::GraduatedNdRecipe>>::sse_encode(
            self.graduated_nd,
            serializer,
        );
        <crate::recipe::optics_and_emulsion::LocalContrastMode>::sse_encode(
            self.local_contrast_mode,
            serializer,
        );
        <Option<crate::recipe::optics_and_emulsion::LocalLaplacianConfig>>::sse_encode(
            self.local_laplacian_config,
            serializer,
        );
    }
}

impl SseEncode for crate::api::ssot_recipe::edit_doc_api::FrbPrintFrameVisibility {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.show_film_simulation, serializer);
        <bool>::sse_encode(self.show_exposure_metadata, serializer);
        <bool>::sse_encode(self.show_caption_label, serializer);
    }
}

impl SseEncode for crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u64>::sse_encode(self.id, serializer);
        <bool>::sse_encode(self.enabled, serializer);
        <f32>::sse_encode(self.strength, serializer);
        <crate::recipe::edit_document::modifiers::ModifierBlendMode>::sse_encode(
            self.blend_mode,
            serializer,
        );
        <crate::recipe::edit_document::modifiers::ModifierKind>::sse_encode(self.kind, serializer);
        <crate::recipe::edit_document::modifiers::ModifierStageScope>::sse_encode(
            self.stage_scope,
            serializer,
        );
        <crate::recipe::edit_document::modifiers::ModifierMediaSupport>::sse_encode(
            self.media_support,
            serializer,
        );
        <bool>::sse_encode(self.supports_strip_to_zero, serializer);
        <bool>::sse_encode(self.allowed_while_roll_locked, serializer);
        <crate::presets::FilmFormatGauge>::sse_encode(self.grain_gauge, serializer);
        <f32>::sse_encode(self.grain_roughness, serializer);
        <f32>::sse_encode(self.grain_color_correlation, serializer);
        <u32>::sse_encode(self.halation_bounces, serializer);
        <crate::recipe::optics_and_emulsion::HalationResponseMode>::sse_encode(
            self.halation_response_mode,
            serializer,
        );
        <crate::color_science::diffusion_psf::OpticalMistProfile>::sse_encode(
            self.mist_profile,
            serializer,
        );
        <f32>::sse_encode(self.mist_scale, serializer);
        <f32>::sse_encode(self.mist_warmth, serializer);
        <crate::color_science::spectral_filter::SpectralGlassFilter>::sse_encode(
            self.spectral_glass_filter,
            serializer,
        );
        <crate::recipe::MonoContrastFilter>::sse_encode(self.mono_contrast_filter, serializer);
        <crate::color_science::infrared::InfraredMode>::sse_encode(self.infrared_mode, serializer);
        <f32>::sse_encode(self.flare_anamorphic_streak, serializer);
        <crate::optics::types::AnamorphicCoating>::sse_encode(self.flare_streak_tint, serializer);
        <f32>::sse_encode(self.flare_ghost_intensity, serializer);
        <f32>::sse_encode(self.flare_spectral_dispersion, serializer);
        <crate::optics::types::ApertureBladeCount>::sse_encode(
            self.flare_aperture_blades,
            serializer,
        );
        <f32>::sse_encode(self.denoise_luma, serializer);
        <f32>::sse_encode(self.denoise_chroma, serializer);
        <f32>::sse_encode(self.push_pull_stops, serializer);
        <crate::color_science::cross_processing::CrossProcessMode>::sse_encode(
            self.cross_process_mode,
            serializer,
        );
        <crate::color_science::bleach_bypass::BleachBypassMode>::sse_encode(
            self.bleach_bypass_mode,
            serializer,
        );
        <crate::color_science::toning::DarkroomToner>::sse_encode(self.paper_toner, serializer);
        <f32>::sse_encode(self.paper_toner_balance, serializer);
        <crate::color_science::solarization::SolarizationMode>::sse_encode(
            self.solarization_mode,
            serializer,
        );
        <f32>::sse_encode(self.solarization_threshold, serializer);
        <String>::sse_encode(self.custom_lut_title, serializer);
        <Option<String>>::sse_encode(self.custom_lut_path, serializer);
        <crate::capture::photo_frame::PhotoFrameStyle>::sse_encode(
            self.print_frame_style,
            serializer,
        );
        <crate::api::ssot_recipe::edit_doc_api::FrbPrintFrameVisibility>::sse_encode(
            self.print_frame_visibility,
            serializer,
        );
        <String>::sse_encode(self.print_frame_caption_label, serializer);
    }
}

impl SseEncode for crate::api::ssot_recipe::edit_doc_api::FrbSavedFilterStackDocument {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::recipe::edit_document::modifiers::FilmicDocumentFormat>::sse_encode(
            self.format,
            serializer,
        );
        <String>::sse_encode(self.file_extension, serializer);
        <String>::sse_encode(self.name, serializer);
        <String>::sse_encode(self.description, serializer);
        <Vec<crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier>>::sse_encode(
            self.modifiers,
            serializer,
        );
    }
}

impl SseEncode for crate::api::ssot_recipe::edit_doc_api::FrbVideoGradeKeyframe {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.time_fraction, serializer);
        <Option<crate::presets::FilmStockId>>::sse_encode(self.stock_id, serializer);
        <crate::recipe::FilmRecipe>::sse_encode(self.recipe, serializer);
        <f32>::sse_encode(self.crop_zoom, serializer);
        <f32>::sse_encode(self.pan_x, serializer);
        <f32>::sse_encode(self.pan_y, serializer);
        <crate::video_pipeline::keyframes::KeyframeEasing>::sse_encode(self.easing, serializer);
    }
}

impl SseEncode for crate::api::FrbWindowsCameraDevice {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.friendly_name, serializer);
        <Option<String>>::sse_encode(self.alternative_name, serializer);
        <crate::capture::orientation::LensFacing>::sse_encode(self.lens_facing, serializer);
    }
}

impl SseEncode for crate::api::FrbWindowsCameraFormat {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.codec_or_pixel_format, serializer);
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <f32>::sse_encode(self.max_fps, serializer);
    }
}

impl SseEncode for crate::recipe::color_curves::FreeformSplineCurve {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Vec<crate::recipe::color_curves::SplineControlPoint>>::sse_encode(self.points, serializer);
    }
}

impl SseEncode for crate::recipe::color_curves::GamutWarningSpace {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::color_curves::GamutWarningSpace::Off => 0,
                crate::recipe::color_curves::GamutWarningSpace::Rec709 => 1,
                crate::recipe::color_curves::GamutWarningSpace::DisplayP3 => 2,
                crate::recipe::color_curves::GamutWarningSpace::Rec2020 => 3,
                crate::recipe::color_curves::GamutWarningSpace::SpectralLocus => 4,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::gps::GpsCoordinates {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f64>::sse_encode(self.latitude_deg, serializer);
        <f64>::sse_encode(self.longitude_deg, serializer);
        <Option<f64>>::sse_encode(self.altitude_m, serializer);
        <Option<u64>>::sse_encode(self.timestamp_utc_unix_s, serializer);
    }
}

impl SseEncode for crate::capture::gps::GpsTaggingMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::gps::GpsTaggingMode::Off => 0,
                crate::capture::gps::GpsTaggingMode::On => 1,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::recipe::optics_and_emulsion::GraduatedNdRecipe {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.density_stops, serializer);
        <f32>::sse_encode(self.anchor_x, serializer);
        <f32>::sse_encode(self.anchor_y, serializer);
        <f32>::sse_encode(self.angle_deg, serializer);
        <f32>::sse_encode(self.softness, serializer);
        <[f32; 3]>::sse_encode(self.tint_rgb, serializer);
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
                _ => {
                    unimplemented!("");
                }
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

impl SseEncode for crate::recipe::optics_and_emulsion::HalationResponseMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::optics_and_emulsion::HalationResponseMode::Additive => 0,
                crate::recipe::optics_and_emulsion::HalationResponseMode::EnergyConserving => 1,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::af_tracking::HardwareFaceRect {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.center_x_norm, serializer);
        <f32>::sse_encode(self.center_y_norm, serializer);
        <f32>::sse_encode(self.width_norm, serializer);
        <f32>::sse_encode(self.height_norm, serializer);
        <f32>::sse_encode(self.confidence, serializer);
    }
}

impl SseEncode for crate::api::video::HardwareLogSource {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::api::video::HardwareLogSource::None => 0,
                crate::api::video::HardwareLogSource::AppleLog => 1,
                crate::api::video::HardwareLogSource::Hlg10 => 2,
                crate::api::video::HardwareLogSource::FilmicLogFromRaw => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::recipe::optics_and_emulsion::HighlightReconstructConfig {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::recipe::optics_and_emulsion::HighlightReconstructMode>::sse_encode(
            self.mode, serializer,
        );
        <f32>::sse_encode(self.white_level_scale, serializer);
        <f32>::sse_encode(self.desat_strength, serializer);
        <f32>::sse_encode(self.softness, serializer);
    }
}

impl SseEncode for crate::recipe::optics_and_emulsion::HighlightReconstructMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::optics_and_emulsion::HighlightReconstructMode::Off => 0,
                crate::recipe::optics_and_emulsion::HighlightReconstructMode::OpposedOnly => 1,
                crate::recipe::optics_and_emulsion::HighlightReconstructMode::AutoPyramid => 2,
                crate::recipe::optics_and_emulsion::HighlightReconstructMode::ForcePyramid => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::orientation::HorizonLevelMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::orientation::HorizonLevelMode::Unavailable => 0,
                crate::capture::orientation::HorizonLevelMode::Horizon => 1,
                crate::capture::orientation::HorizonLevelMode::DutchAngle => 2,
                crate::capture::orientation::HorizonLevelMode::Plumb => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::orientation::HorizonLevelState {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::capture::orientation::CaptureOrientation>::sse_encode(self.orientation, serializer);
        <crate::capture::orientation::HorizonLevelMode>::sse_encode(self.mode, serializer);
        <f32>::sse_encode(self.roll_degrees, serializer);
        <f32>::sse_encode(self.plumb_x_norm, serializer);
        <f32>::sse_encode(self.plumb_y_norm, serializer);
        <bool>::sse_encode(self.is_level, serializer);
    }
}

impl SseEncode for i16 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_i16::<NativeEndian>(self).unwrap();
    }
}

impl SseEncode for i32 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_i32::<NativeEndian>(self).unwrap();
    }
}

impl SseEncode for i64 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_i64::<NativeEndian>(self).unwrap();
    }
}

impl SseEncode for crate::api::ssot_camera::ImuOrientationState {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.initialized, serializer);
        <f64>::sse_encode(self.roll_deg, serializer);
        <f64>::sse_encode(self.pitch_deg, serializer);
        <f64>::sse_encode(self.gyro_motion_magnitude_rad_s, serializer);
        <f64>::sse_encode(self.filtered_gravity_x, serializer);
        <f64>::sse_encode(self.filtered_gravity_y, serializer);
        <f64>::sse_encode(self.filtered_gravity_z, serializer);
    }
}

impl SseEncode for crate::api::ssot_camera::ImuSampleInput {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f64>::sse_encode(self.accel_x, serializer);
        <f64>::sse_encode(self.accel_y, serializer);
        <f64>::sse_encode(self.accel_z, serializer);
        <f64>::sse_encode(self.gyro_x_rad_s, serializer);
        <f64>::sse_encode(self.gyro_y_rad_s, serializer);
        <f64>::sse_encode(self.gyro_z_rad_s, serializer);
        <f64>::sse_encode(self.dt_seconds, serializer);
        <f64>::sse_encode(self.complementary_alpha, serializer);
    }
}

impl SseEncode for crate::color_science::infrared::InfraredMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::color_science::infrared::InfraredMode::None => 0,
                crate::color_science::infrared::InfraredMode::AerochromeEir => 1,
                crate::color_science::infrared::InfraredMode::WoodEffectBw => 2,
                crate::color_science::infrared::InfraredMode::SuperColor590 => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::video_pipeline::keyframes::KeyframeEasing {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::video_pipeline::keyframes::KeyframeEasing::Linear => 0,
                crate::video_pipeline::keyframes::KeyframeEasing::Step => 1,
                crate::video_pipeline::keyframes::KeyframeEasing::EaseIn => 2,
                crate::video_pipeline::keyframes::KeyframeEasing::EaseOut => 3,
                crate::video_pipeline::keyframes::KeyframeEasing::Smoothstep => 4,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::recipe::LensCorrectionMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::LensCorrectionMode::Auto => 0,
                crate::recipe::LensCorrectionMode::Off => 1,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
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
                _ => {
                    unimplemented!("");
                }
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

impl SseEncode for Vec<crate::api::ssot_camera::CameraLensRoutingCandidate> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::api::ssot_camera::CameraLensRoutingCandidate>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<crate::recipe::FilmRecipe> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::recipe::FilmRecipe>::sse_encode(item, serializer);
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

impl SseEncode for Vec<crate::api::lut_export::FrbLutExportArtifact> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::api::lut_export::FrbLutExportArtifact>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier>::sse_encode(
                item, serializer,
            );
        }
    }
}
