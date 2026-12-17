use super::*;

// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::focus_zone::DepthOfFieldZone {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.near_limit_m.into_into_dart().into_dart(),
            self.far_limit_m.into_into_dart().into_dart(),
            self.hyperfocal_distance_m.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::focus_zone::DepthOfFieldZone
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::focus_zone::DepthOfFieldZone>
    for crate::capture::focus_zone::DepthOfFieldZone
{
    fn into_into_dart(self) -> crate::capture::focus_zone::DepthOfFieldZone {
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
            self.exposure_match_ev.into_into_dart().into_dart(),
            self.contrast_match_delta.into_into_dart().into_dart(),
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
            self.gps.into_into_dart().into_dart(),
            self.stack_id.into_into_dart().into_dart(),
            self.raw_owner_id.into_into_dart().into_dart(),
            self.render_ordinal.into_into_dart().into_dart(),
            self.is_raw_only.into_into_dart().into_dart(),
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
impl flutter_rust_bridge::IntoDart for crate::color_science::darkroom_chemistry::DirCouplerMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::EdgeOnly => 0.into_dart(),
            Self::FullDensityNeutralPreserving => 1.into_dart(),
            Self::AsymmetricHighExposure => 2.into_dart(),
            Self::PositiveSlideComplement => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::darkroom_chemistry::DirCouplerMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::darkroom_chemistry::DirCouplerMode>
    for crate::color_science::darkroom_chemistry::DirCouplerMode
{
    fn into_into_dart(self) -> crate::color_science::darkroom_chemistry::DirCouplerMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::dng_preview_session::DngPreviewSessionInfo {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.session_id.into_into_dart().into_dart(),
            self.width.into_into_dart().into_dart(),
            self.height.into_into_dart().into_dart(),
            self.orientation_degrees.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::dng_preview_session::DngPreviewSessionInfo
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::dng_preview_session::DngPreviewSessionInfo>
    for crate::api::dng_preview_session::DngPreviewSessionInfo
{
    fn into_into_dart(self) -> crate::api::dng_preview_session::DngPreviewSessionInfo {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::header_inspect::EncodedImageHeaderInfo {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.ext.into_into_dart().into_dart(),
            self.original_suffix.into_into_dart().into_dart(),
            self.mime_type.into_into_dart().into_dart(),
            self.width.into_into_dart().into_dart(),
            self.height.into_into_dart().into_dart(),
            self.is_jpeg.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::header_inspect::EncodedImageHeaderInfo
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::header_inspect::EncodedImageHeaderInfo>
    for crate::capture::header_inspect::EncodedImageHeaderInfo
{
    fn into_into_dart(self) -> crate::capture::header_inspect::EncodedImageHeaderInfo {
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
impl flutter_rust_bridge::IntoDart for crate::capture::exposure_limits::ExposureControlMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Auto => 0.into_dart(),
            Self::ShutterPriority => 1.into_dart(),
            Self::IsoPriority => 2.into_dart(),
            Self::Manual => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::exposure_limits::ExposureControlMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::exposure_limits::ExposureControlMode>
    for crate::capture::exposure_limits::ExposureControlMode
{
    fn into_into_dart(self) -> crate::capture::exposure_limits::ExposureControlMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::look_extract::ExtractedPhotoLook {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.recipe.into_into_dart().into_dart(),
            self.cube_lut_text.into_into_dart().into_dart(),
            self.shadow_swatch_hex.into_into_dart().into_dart(),
            self.midtone_swatch_hex.into_into_dart().into_dart(),
            self.highlight_swatch_hex.into_into_dart().into_dart(),
            self.palette_hexes.into_into_dart().into_dart(),
            self.summary.into_into_dart().into_dart(),
            self.estimated_contrast.into_into_dart().into_dart(),
            self.estimated_saturation.into_into_dart().into_dart(),
            self.estimated_grain.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::look_extract::ExtractedPhotoLook
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::look_extract::ExtractedPhotoLook>
    for crate::color_science::look_extract::ExtractedPhotoLook
{
    fn into_into_dart(self) -> crate::color_science::look_extract::ExtractedPhotoLook {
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
impl flutter_rust_bridge::IntoDart for crate::presets::FilmFormatGauge {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::StockDefault => 0.into_dart(),
            Self::Super8 => 1.into_dart(),
            Self::HalfFrame18x24 => 2.into_dart(),
            Self::FullFrame35mm => 3.into_dart(),
            Self::Medium6x45 => 4.into_dart(),
            Self::Medium6x7 => 5.into_dart(),
            Self::Large4x5 => 6.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::presets::FilmFormatGauge
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::presets::FilmFormatGauge>
    for crate::presets::FilmFormatGauge
{
    fn into_into_dart(self) -> crate::presets::FilmFormatGauge {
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
            self.overlays.into_into_dart().into_dart(),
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
            self.flare_anamorphic_streak.into_into_dart().into_dart(),
            self.flare_streak_tint.into_into_dart().into_dart(),
            self.flare_ghost_intensity.into_into_dart().into_dart(),
            self.spectral_dispersion_amount.into_into_dart().into_dart(),
            self.aperture_blades.into_into_dart().into_dart(),
            self.lens_distortion_k2.into_into_dart().into_dart(),
            self.desqueeze_ratio.into_into_dart().into_dart(),
            self.framing_mask.into_into_dart().into_dart(),
            self.framing_mask_mode.into_into_dart().into_dart(),
            self.darkroom_toner.into_into_dart().into_dart(),
            self.toner_intensity.into_into_dart().into_dart(),
            self.toner_balance.into_into_dart().into_dart(),
            self.hd_gamma.into_into_dart().into_dart(),
            self.hd_toe.into_into_dart().into_dart(),
            self.hd_shoulder.into_into_dart().into_dart(),
            self.cross_process_mode.into_into_dart().into_dart(),
            self.solarization_mode.into_into_dart().into_dart(),
            self.solarization_intensity.into_into_dart().into_dart(),
            self.solarization_threshold.into_into_dart().into_dart(),
            self.bleach_bypass_mode.into_into_dart().into_dart(),
            self.bleach_bypass_intensity.into_into_dart().into_dart(),
            self.infrared_mode.into_into_dart().into_dart(),
            self.infrared_intensity.into_into_dart().into_dart(),
            self.hsl_hue_red.into_into_dart().into_dart(),
            self.hsl_hue_orange.into_into_dart().into_dart(),
            self.hsl_hue_yellow.into_into_dart().into_dart(),
            self.hsl_hue_green.into_into_dart().into_dart(),
            self.hsl_hue_aqua.into_into_dart().into_dart(),
            self.hsl_hue_blue.into_into_dart().into_dart(),
            self.hsl_hue_purple.into_into_dart().into_dart(),
            self.hsl_hue_magenta.into_into_dart().into_dart(),
            self.film_format_gauge.into_into_dart().into_dart(),
            self.capture_sharpening.into_into_dart().into_dart(),
            self.dir_coupler_strength.into_into_dart().into_dart(),
            self.negative_scan_inversion.into_into_dart().into_dart(),
            self.horizon_roll_deg.into_into_dart().into_dart(),
            self.keystone_pitch.into_into_dart().into_dart(),
            self.keystone_yaw.into_into_dart().into_dart(),
            self.default_exposure_ev.into_into_dart().into_dart(),
            self.awb_shift_kelvin.into_into_dart().into_dart(),
            self.awb_shift_tint.into_into_dart().into_dart(),
            self.defringe_amount.into_into_dart().into_dart(),
            self.moire_suppression.into_into_dart().into_dart(),
            self.diffusion_amount.into_into_dart().into_dart(),
            self.dehaze_amount.into_into_dart().into_dart(),
            self.hdr_headroom.into_into_dart().into_dart(),
            self.lens_correction.into_into_dart().into_dart(),
            self.stock_intensity.into_into_dart().into_dart(),
            self.color_balance_three_way.into_into_dart().into_dart(),
            self.color_slices.into_into_dart().into_dart(),
            self.spot_heals.into_into_dart().into_dart(),
            self.local_layers.into_into_dart().into_dart(),
            self.optical_mist_profile.into_into_dart().into_dart(),
            self.optical_mist_strength.into_into_dart().into_dart(),
            self.optical_mist_scale.into_into_dart().into_dart(),
            self.optical_mist_warmth.into_into_dart().into_dart(),
            self.spectral_glass_filter.into_into_dart().into_dart(),
            self.spectral_custom_filter.into_into_dart().into_dart(),
            self.negative_scan_config.into_into_dart().into_dart(),
            self.dir_coupler_mode.into_into_dart().into_dart(),
            self.spectral_emulsion_mode.into_into_dart().into_dart(),
            self.spectral_enlarger_config.into_into_dart().into_dart(),
            self.halation_bounces.into_into_dart().into_dart(),
            self.halation_energy_conserving.into_into_dart().into_dart(),
            self.halation_highlight_boost.into_into_dart().into_dart(),
            self.color_curves.into_into_dart().into_dart(),
            self.gamut_warning_space.into_into_dart().into_dart(),
            self.channel_isolation_mode.into_into_dart().into_dart(),
            self.dehaze_mode.into_into_dart().into_dart(),
            self.graduated_nd.into_into_dart().into_dart(),
            self.local_contrast_mode.into_into_dart().into_dart(),
            self.local_laplacian_config.into_into_dart().into_dart(),
            self.highlight_reconstruct.into_into_dart().into_dart(),
            self.vignette_midpoint.into_into_dart().into_dart(),
            self.vignette_feather.into_into_dart().into_dart(),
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
impl flutter_rust_bridge::IntoDart for crate::recipe::edit_document::FilmSimLook {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.name.into_into_dart().into_dart(),
            self.author.into_into_dart().into_dart(),
            self.description.into_into_dart().into_dart(),
            self.film_stock.into_into_dart().into_dart(),
            self.stock_intensity.into_into_dart().into_dart(),
            self.color_matrix.into_into_dart().into_dart(),
            self.tonemap_mode.into_into_dart().into_dart(),
            self.hdr_headroom.into_into_dart().into_dart(),
            self.dir_coupler_strength.into_into_dart().into_dart(),
            self.dir_coupler_mode.into_into_dart().into_dart(),
            self.spectral_emulsion_mode.into_into_dart().into_dart(),
            self.spectral_enlarger_config.into_into_dart().into_dart(),
            self.spectral_custom_filter.into_into_dart().into_dart(),
            self.default_exposure_ev.into_into_dart().into_dart(),
            self.awb_shift_kelvin.into_into_dart().into_dart(),
            self.awb_shift_tint.into_into_dart().into_dart(),
            self.contrast.into_into_dart().into_dart(),
            self.curves_midpoint.into_into_dart().into_dart(),
            self.hd_gamma.into_into_dart().into_dart(),
            self.hd_toe.into_into_dart().into_dart(),
            self.hd_shoulder.into_into_dart().into_dart(),
            self.curves_toe_r.into_into_dart().into_dart(),
            self.curves_toe_g.into_into_dart().into_dart(),
            self.curves_toe_b.into_into_dart().into_dart(),
            self.curves_shoulder_r.into_into_dart().into_dart(),
            self.curves_shoulder_g.into_into_dart().into_dart(),
            self.curves_shoulder_b.into_into_dart().into_dart(),
            self.saturation.into_into_dart().into_dart(),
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
            self.hsl_hue_red.into_into_dart().into_dart(),
            self.hsl_hue_orange.into_into_dart().into_dart(),
            self.hsl_hue_yellow.into_into_dart().into_dart(),
            self.hsl_hue_green.into_into_dart().into_dart(),
            self.hsl_hue_aqua.into_into_dart().into_dart(),
            self.hsl_hue_blue.into_into_dart().into_dart(),
            self.hsl_hue_purple.into_into_dart().into_dart(),
            self.hsl_hue_magenta.into_into_dart().into_dart(),
            self.split_shadow_hue.into_into_dart().into_dart(),
            self.split_shadow_saturation.into_into_dart().into_dart(),
            self.split_highlight_hue.into_into_dart().into_dart(),
            self.split_highlight_saturation.into_into_dart().into_dart(),
            self.split_balance.into_into_dart().into_dart(),
            self.color_balance_three_way.into_into_dart().into_dart(),
            self.base_film_format_gauge.into_into_dart().into_dart(),
            self.base_grain_amount.into_into_dart().into_dart(),
            self.base_grain_roughness.into_into_dart().into_dart(),
            self.base_grain_color_correlation
                .into_into_dart()
                .into_dart(),
            self.base_halation_amount.into_into_dart().into_dart(),
            self.base_halation_bounces.into_into_dart().into_dart(),
            self.base_halation_energy_conserving
                .into_into_dart()
                .into_dart(),
            self.base_halation_highlight_boost
                .into_into_dart()
                .into_dart(),
            self.base_optical_mist_profile.into_into_dart().into_dart(),
            self.base_optical_mist_strength.into_into_dart().into_dart(),
            self.base_optical_mist_scale.into_into_dart().into_dart(),
            self.base_optical_mist_warmth.into_into_dart().into_dart(),
            self.base_diffusion_amount.into_into_dart().into_dart(),
            self.base_spectral_glass_filter.into_into_dart().into_dart(),
            self.base_mono_contrast_filter.into_into_dart().into_dart(),
            self.base_infrared_mode.into_into_dart().into_dart(),
            self.base_infrared_intensity.into_into_dart().into_dart(),
            self.base_light_leak_intensity.into_into_dart().into_dart(),
            self.base_vignette_amount.into_into_dart().into_dart(),
            self.base_vignette_midpoint.into_into_dart().into_dart(),
            self.base_vignette_feather.into_into_dart().into_dart(),
            self.base_flare_anamorphic_streak
                .into_into_dart()
                .into_dart(),
            self.base_flare_streak_tint.into_into_dart().into_dart(),
            self.base_flare_ghost_intensity.into_into_dart().into_dart(),
            self.base_spectral_dispersion_amount
                .into_into_dart()
                .into_dart(),
            self.base_aperture_blades.into_into_dart().into_dart(),
            self.base_clarity.into_into_dart().into_dart(),
            self.base_dehaze_amount.into_into_dart().into_dart(),
            self.base_cross_process_mode.into_into_dart().into_dart(),
            self.base_bleach_bypass_mode.into_into_dart().into_dart(),
            self.base_bleach_bypass_intensity
                .into_into_dart()
                .into_dart(),
            self.base_darkroom_toner.into_into_dart().into_dart(),
            self.base_toner_intensity.into_into_dart().into_dart(),
            self.base_toner_balance.into_into_dart().into_dart(),
            self.base_solarization_mode.into_into_dart().into_dart(),
            self.base_solarization_intensity
                .into_into_dart()
                .into_dart(),
            self.base_solarization_threshold
                .into_into_dart()
                .into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::edit_document::FilmSimLook
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::edit_document::FilmSimLook>
    for crate::recipe::edit_document::FilmSimLook
{
    fn into_into_dart(self) -> crate::recipe::edit_document::FilmSimLook {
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
            Self::CompactDigital => 6.into_dart(),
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
            Self::Chrome64 => 8.into_dart(),
            Self::Tungsten800T => 9.into_dart(),
            Self::CompactCcd => 10.into_dart(),
            Self::StreetNeg => 11.into_dart(),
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
impl flutter_rust_bridge::IntoDart
    for crate::recipe::edit_document::modifiers::FilmicDocumentFormat
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::RecipeV1 => 0.into_dart(),
            Self::EditDocV2 => 1.into_dart(),
            Self::FilterStackV1 => 2.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::edit_document::modifiers::FilmicDocumentFormat
{
}
impl
    flutter_rust_bridge::IntoIntoDart<crate::recipe::edit_document::modifiers::FilmicDocumentFormat>
    for crate::recipe::edit_document::modifiers::FilmicDocumentFormat
{
    fn into_into_dart(self) -> crate::recipe::edit_document::modifiers::FilmicDocumentFormat {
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
impl flutter_rust_bridge::IntoDart for crate::recipe::modes::FocusPeakingColor {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Red => 0.into_dart(),
            Self::Green => 1.into_dart(),
            Self::Blue => 2.into_dart(),
            Self::Yellow => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::modes::FocusPeakingColor
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::modes::FocusPeakingColor>
    for crate::recipe::modes::FocusPeakingColor
{
    fn into_into_dart(self) -> crate::recipe::modes::FocusPeakingColor {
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
            self.vectorscope_bins.into_into_dart().into_dart(),
            self.rgb_parade_bins.into_into_dart().into_dart(),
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
impl flutter_rust_bridge::IntoDart for crate::optics::types::FramingAspectRatio {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::OpenGate => 0.into_dart(),
            Self::Ratio16x9 => 1.into_dart(),
            Self::Ratio1_85x1 => 2.into_dart(),
            Self::Ratio2_35x1 => 3.into_dart(),
            Self::Ratio2_39x1 => 4.into_dart(),
            Self::Ratio2_76x1 => 5.into_dart(),
            Self::Ratio1_66x1 => 6.into_dart(),
            Self::Ratio1_375x1 => 7.into_dart(),
            Self::Ratio1x1 => 8.into_dart(),
            Self::Ratio4x5 => 9.into_dart(),
            Self::Ratio65x24 => 10.into_dart(),
            Self::Ratio3x2 => 11.into_dart(),
            Self::Ratio4x3 => 12.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::optics::types::FramingAspectRatio
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::optics::types::FramingAspectRatio>
    for crate::optics::types::FramingAspectRatio
{
    fn into_into_dart(self) -> crate::optics::types::FramingAspectRatio {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::optics::types::FramingMaskOpacity {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Solid100 => 0.into_dart(),
            Self::Matte75 => 1.into_dart(),
            Self::Matte50 => 2.into_dart(),
            Self::LinesOnly => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::optics::types::FramingMaskOpacity
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::optics::types::FramingMaskOpacity>
    for crate::optics::types::FramingMaskOpacity
{
    fn into_into_dart(self) -> crate::optics::types::FramingMaskOpacity {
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
impl flutter_rust_bridge::IntoDart for crate::api::ssot_recipe::FrbInteractiveLodKind {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Full => 0.into_dart(),
            Self::Scrubbing => 1.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_recipe::FrbInteractiveLodKind
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::ssot_recipe::FrbInteractiveLodKind>
    for crate::api::ssot_recipe::FrbInteractiveLodKind
{
    fn into_into_dart(self) -> crate::api::ssot_recipe::FrbInteractiveLodKind {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::ssot_recipe::FrbInteractiveLodMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.kind.into_into_dart().into_dart(),
            self.scrubbing_divisor.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_recipe::FrbInteractiveLodMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::ssot_recipe::FrbInteractiveLodMode>
    for crate::api::ssot_recipe::FrbInteractiveLodMode
{
    fn into_into_dart(self) -> crate::api::ssot_recipe::FrbInteractiveLodMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::lut_export::FrbLutExportArtifact {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.relative_path.into_into_dart().into_dart(),
            self.bytes.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::lut_export::FrbLutExportArtifact
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::lut_export::FrbLutExportArtifact>
    for crate::api::lut_export::FrbLutExportArtifact
{
    fn into_into_dart(self) -> crate::api::lut_export::FrbLutExportArtifact {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::lut_export::FrbLutExportFormat {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Cube => 0.into_dart(),
            Self::Autodesk3dl => 1.into_dart(),
            Self::HaldPng16 => 2.into_dart(),
            Self::OcioV2Single => 3.into_dart(),
            Self::CubeSplitNegPrint => 4.into_dart(),
            Self::OcioV2SplitNegPrint => 5.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::lut_export::FrbLutExportFormat
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::lut_export::FrbLutExportFormat>
    for crate::api::lut_export::FrbLutExportFormat
{
    fn into_into_dart(self) -> crate::api::lut_export::FrbLutExportFormat {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::lut_export::FrbLutExportQaSummary {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.dimension.into_into_dart().into_dart(),
            self.negative_jacobian_cells.into_into_dart().into_dart(),
            self.neutral_reversals.into_into_dart().into_dart(),
            self.max_second_diff.into_into_dart().into_dart(),
            self.mean_delta_e00.into_into_dart().into_dart(),
            self.p99_delta_e00.into_into_dart().into_dart(),
            self.max_delta_e00.into_into_dart().into_dart(),
            self.low_split_dimension_warning
                .into_into_dart()
                .into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::lut_export::FrbLutExportQaSummary
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::lut_export::FrbLutExportQaSummary>
    for crate::api::lut_export::FrbLutExportQaSummary
{
    fn into_into_dart(self) -> crate::api::lut_export::FrbLutExportQaSummary {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::api::lut_export::FrbLutExportRequest {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.recipe.into_into_dart().into_dart(),
            self.stock_id.into_into_dart().into_dart(),
            self.title.into_into_dart().into_dart(),
            self.file_stem.into_into_dart().into_dart(),
            self.format.into_into_dart().into_dart(),
            self.input_space.into_into_dart().into_dart(),
            self.output_space.into_into_dart().into_dart(),
            self.dimension.into_into_dart().into_dart(),
            self.hald_level.into_into_dart().into_dart(),
            self.header_profile.into_into_dart().into_dart(),
            self.sdr_headroom_stops.into_into_dart().into_dart(),
            self.run_qa.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
