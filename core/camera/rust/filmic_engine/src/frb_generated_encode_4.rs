use super::*;

// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::local_layers::MagicMaskSeed {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.x.into_into_dart().into_dart(),
            self.y.into_into_dart().into_dart(),
            self.is_positive.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::local_layers::MagicMaskSeed
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::local_layers::MagicMaskSeed>
    for crate::recipe::local_layers::MagicMaskSeed
{
    fn into_into_dart(self) -> crate::recipe::local_layers::MagicMaskSeed {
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
impl flutter_rust_bridge::IntoDart for crate::capture::exposure_limits::MeteredExposureInput {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.shutter_s.into_into_dart().into_dart(),
            self.iso.into_into_dart().into_dart(),
            self.focal_length_mm.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::exposure_limits::MeteredExposureInput
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::exposure_limits::MeteredExposureInput>
    for crate::capture::exposure_limits::MeteredExposureInput
{
    fn into_into_dart(self) -> crate::capture::exposure_limits::MeteredExposureInput {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::edit_document::modifiers::ModifierBlendMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::RelativeDelta => 0.into_dart(),
            Self::Override => 1.into_dart(),
            Self::StripToZero => 2.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::edit_document::modifiers::ModifierBlendMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::edit_document::modifiers::ModifierBlendMode>
    for crate::recipe::edit_document::modifiers::ModifierBlendMode
{
    fn into_into_dart(self) -> crate::recipe::edit_document::modifiers::ModifierBlendMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::edit_document::modifiers::ModifierKind {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::FilmGrain => 0.into_dart(),
            Self::Halation => 1.into_dart(),
            Self::OpticalMist => 2.into_dart(),
            Self::GlassDiffusion => 3.into_dart(),
            Self::SpectralGlass => 4.into_dart(),
            Self::MonoContrastGlass => 5.into_dart(),
            Self::Infrared => 6.into_dart(),
            Self::LightLeak => 7.into_dart(),
            Self::Vignette => 8.into_dart(),
            Self::LensFlare => 9.into_dart(),
            Self::Clarity => 10.into_dart(),
            Self::Dehaze => 11.into_dart(),
            Self::Denoise => 12.into_dart(),
            Self::PushPull => 13.into_dart(),
            Self::CrossProcess => 14.into_dart(),
            Self::BleachBypass => 15.into_dart(),
            Self::PaperToner => 16.into_dart(),
            Self::Solarization => 17.into_dart(),
            Self::CustomCubeLut => 18.into_dart(),
            Self::PrintFrame => 19.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::edit_document::modifiers::ModifierKind
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::edit_document::modifiers::ModifierKind>
    for crate::recipe::edit_document::modifiers::ModifierKind
{
    fn into_into_dart(self) -> crate::recipe::edit_document::modifiers::ModifierKind {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart
    for crate::recipe::edit_document::modifiers::ModifierMediaSupport
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::PhotoAndVideo => 0.into_dart(),
            Self::StillPhotoOnly => 1.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::edit_document::modifiers::ModifierMediaSupport
{
}
impl
    flutter_rust_bridge::IntoIntoDart<crate::recipe::edit_document::modifiers::ModifierMediaSupport>
    for crate::recipe::edit_document::modifiers::ModifierMediaSupport
{
    fn into_into_dart(self) -> crate::recipe::edit_document::modifiers::ModifierMediaSupport {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::edit_document::modifiers::ModifierStageScope {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::LensAttachment => 0.into_dart(),
            Self::LabProcess => 1.into_dart(),
            Self::TextureAndDetail => 2.into_dart(),
            Self::FinishOverlay => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::edit_document::modifiers::ModifierStageScope
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::edit_document::modifiers::ModifierStageScope>
    for crate::recipe::edit_document::modifiers::ModifierStageScope
{
    fn into_into_dart(self) -> crate::recipe::edit_document::modifiers::ModifierStageScope {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::MonitoringOverlays {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.zebra_stripes_enabled.into_into_dart().into_dart(),
            self.false_color_enabled.into_into_dart().into_dart(),
            self.waveform_enabled.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::MonitoringOverlays
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::MonitoringOverlays>
    for crate::recipe::MonitoringOverlays
{
    fn into_into_dart(self) -> crate::recipe::MonitoringOverlays {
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
impl flutter_rust_bridge::IntoDart for crate::pipeline::multi_exposure::MultiExposureBlendMode {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Additive => 0.into_dart(),
            Self::Average => 1.into_dart(),
            Self::Darken => 2.into_dart(),
            Self::Lighten => 3.into_dart(),
            Self::Screen => 4.into_dart(),
            Self::Multiply => 5.into_dart(),
            Self::Photometric => 6.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::pipeline::multi_exposure::MultiExposureBlendMode
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::pipeline::multi_exposure::MultiExposureBlendMode>
    for crate::pipeline::multi_exposure::MultiExposureBlendMode
{
    fn into_into_dart(self) -> crate::pipeline::multi_exposure::MultiExposureBlendMode {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::edit_document::NegativeDevelopState {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.iso.into_into_dart().into_dart(),
            self.exposure_time_ns.into_into_dart().into_dart(),
            self.black_level.into_into_dart().into_dart(),
            self.dpc_threshold.into_into_dart().into_dart(),
            self.gic_threshold.into_into_dart().into_dart(),
            self.highlight_reconstruct.into_into_dart().into_dart(),
            self.lens_shading_r.into_into_dart().into_dart(),
            self.lens_shading_g.into_into_dart().into_dart(),
            self.lens_shading_b.into_into_dart().into_dart(),
            self.face_priority_weight.into_into_dart().into_dart(),
            self.time.into_into_dart().into_dart(),
            self.log_mode.into_into_dart().into_dart(),
            self.is_raw.into_into_dart().into_dart(),
            self.color_space.into_into_dart().into_dart(),
            self.negative_scan_inversion.into_into_dart().into_dart(),
            self.negative_scan_config.into_into_dart().into_dart(),
            self.smart_awb.into_into_dart().into_dart(),
            self.temperature.into_into_dart().into_dart(),
            self.tint.into_into_dart().into_dart(),
            self.smart_exposure.into_into_dart().into_dart(),
            self.exposure_compensation.into_into_dart().into_dart(),
            self.shadow_lift.into_into_dart().into_dart(),
            self.highlight_rolloff.into_into_dart().into_dart(),
            self.hdr_intensity.into_into_dart().into_dart(),
            self.local_tonemap_strength.into_into_dart().into_dart(),
            self.denoise_luma.into_into_dart().into_dart(),
            self.denoise_chroma.into_into_dart().into_dart(),
            self.sharpening.into_into_dart().into_dart(),
            self.capture_sharpening.into_into_dart().into_dart(),
            self.defringe_amount.into_into_dart().into_dart(),
            self.moire_suppression.into_into_dart().into_dart(),
            self.chromatic_aberration_amount
                .into_into_dart()
                .into_dart(),
            self.lens_distortion_amount.into_into_dart().into_dart(),
            self.lens_distortion_k2.into_into_dart().into_dart(),
            self.lens_correction.into_into_dart().into_dart(),
            self.framing_mask.into_into_dart().into_dart(),
            self.framing_mask_mode.into_into_dart().into_dart(),
            self.desqueeze_ratio.into_into_dart().into_dart(),
            self.horizon_roll_deg.into_into_dart().into_dart(),
            self.keystone_pitch.into_into_dart().into_dart(),
            self.keystone_yaw.into_into_dart().into_dart(),
            self.peaking_sensitivity.into_into_dart().into_dart(),
            self.peaking_color.into_into_dart().into_dart(),
            self.overlays.into_into_dart().into_dart(),
            self.spot_heals.into_into_dart().into_dart(),
            self.local_layers.into_into_dart().into_dart(),
            self.color_slices.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::edit_document::NegativeDevelopState
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::edit_document::NegativeDevelopState>
    for crate::recipe::edit_document::NegativeDevelopState
{
    fn into_into_dart(self) -> crate::recipe::edit_document::NegativeDevelopState {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart
    for crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::BalancedColorNeg => 0.into_dart(),
            Self::PortraitSoftNeg => 1.into_dart(),
            Self::VividColorNeg => 2.into_dart(),
            Self::TungstenCineNeg => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile
{
}
impl
    flutter_rust_bridge::IntoIntoDart<
        crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile,
    > for crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile
{
    fn into_into_dart(
        self,
    ) -> crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart
    for crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.enabled.into_into_dart().into_dart(),
            self.dmin_rgb.into_into_dart().into_dart(),
            self.density_offset.into_into_dart().into_dart(),
            self.d_max.into_into_dart().into_dart(),
            self.paper_gamma.into_into_dart().into_dart(),
            self.print_exposure.into_into_dart().into_dart(),
            self.paper_toe.into_into_dart().into_dart(),
            self.paper_shoulder.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig
{
}
impl
    flutter_rust_bridge::IntoIntoDart<
        crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig,
    > for crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig
{
    fn into_into_dart(
        self,
    ) -> crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::diffusion_psf::OpticalMistProfile {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::ClassicMist => 0.into_dart(),
            Self::SoftMicro => 1.into_dart(),
            Self::WarmHalo => 2.into_dart(),
            Self::AtmosphericBloom => 3.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::diffusion_psf::OpticalMistProfile
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::diffusion_psf::OpticalMistProfile>
    for crate::color_science::diffusion_psf::OpticalMistProfile
{
    fn into_into_dart(self) -> crate::color_science::diffusion_psf::OpticalMistProfile {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::working_space::OutputColorSpace {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Srgb => 0.into_dart(),
            Self::DisplayP3 => 1.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::working_space::OutputColorSpace
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::working_space::OutputColorSpace>
    for crate::color_science::working_space::OutputColorSpace
{
    fn into_into_dart(self) -> crate::color_science::working_space::OutputColorSpace {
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
impl flutter_rust_bridge::IntoDart for crate::capture::header_inspect::ParsedPhotoExifInfo {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.make.into_into_dart().into_dart(),
            self.model.into_into_dart().into_dart(),
            self.lens_model.into_into_dart().into_dart(),
            self.aperture_f_number.into_into_dart().into_dart(),
            self.iso.into_into_dart().into_dart(),
            self.shutter_speed_s.into_into_dart().into_dart(),
            self.focal_length_mm.into_into_dart().into_dart(),
            self.focal_length_35mm_equiv.into_into_dart().into_dart(),
            self.effective_focal_length_mm.into_into_dart().into_dart(),
            self.capture_timestamp.into_into_dart().into_dart(),
            self.gps.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::header_inspect::ParsedPhotoExifInfo
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::header_inspect::ParsedPhotoExifInfo>
    for crate::capture::header_inspect::ParsedPhotoExifInfo
{
    fn into_into_dart(self) -> crate::capture::header_inspect::ParsedPhotoExifInfo {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart
    for crate::api::ssot_recipe::edit_doc_api::PhotoAutoSolveOutcome
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.document.into_into_dart().into_dart(),
            self.compiled_recipe.into_into_dart().into_dart(),
            self.result.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::ssot_recipe::edit_doc_api::PhotoAutoSolveOutcome
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::api::ssot_recipe::edit_doc_api::PhotoAutoSolveOutcome>
    for crate::api::ssot_recipe::edit_doc_api::PhotoAutoSolveOutcome
{
    fn into_into_dart(self) -> crate::api::ssot_recipe::edit_doc_api::PhotoAutoSolveOutcome {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::color_science::photo_encoder::PhotoDeliveryFormat {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Jpeg => 0.into_dart(),
            Self::Webp => 1.into_dart(),
            Self::Jxl => 2.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::photo_encoder::PhotoDeliveryFormat
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::color_science::photo_encoder::PhotoDeliveryFormat>
    for crate::color_science::photo_encoder::PhotoDeliveryFormat
{
    fn into_into_dart(self) -> crate::color_science::photo_encoder::PhotoDeliveryFormat {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::photo_frame::PhotoFrameSpec {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.style.into_into_dart().into_dart(),
            self.film_simulation.into_into_dart().into_dart(),
            self.stock_code.into_into_dart().into_dart(),
            self.focal_length_mm.into_into_dart().into_dart(),
            self.aperture_f_number.into_into_dart().into_dart(),
            self.shutter_speed_s.into_into_dart().into_dart(),
            self.iso.into_into_dart().into_dart(),
            self.caption_label.into_into_dart().into_dart(),
            self.show_film_simulation.into_into_dart().into_dart(),
            self.show_exposure_metadata.into_into_dart().into_dart(),
            self.show_caption_label.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::photo_frame::PhotoFrameSpec
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::photo_frame::PhotoFrameSpec>
    for crate::capture::photo_frame::PhotoFrameSpec
{
    fn into_into_dart(self) -> crate::capture::photo_frame::PhotoFrameSpec {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::photo_frame::PhotoFrameStyle {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::None => 0.into_dart(),
            Self::GalleryWhite => 1.into_dart(),
            Self::ObsidianMatte => 2.into_dart(),
            Self::InstantCaption => 3.into_dart(),
            Self::FilmRebate35mm => 4.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::photo_frame::PhotoFrameStyle
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::photo_frame::PhotoFrameStyle>
    for crate::capture::photo_frame::PhotoFrameStyle
{
    fn into_into_dart(self) -> crate::capture::photo_frame::PhotoFrameStyle {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart
    for crate::api::capture::metadata_edit::PhotoMetadataRestampRequest
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.make.into_into_dart().into_dart(),
            self.model.into_into_dart().into_dart(),
            self.lens_model.into_into_dart().into_dart(),
            self.shutter_speed_s.into_into_dart().into_dart(),
            self.iso.into_into_dart().into_dart(),
            self.focal_length_mm.into_into_dart().into_dart(),
            self.focal_length_35mm_equiv.into_into_dart().into_dart(),
            self.aperture_f_number.into_into_dart().into_dart(),
            self.capture_timestamp.into_into_dart().into_dart(),
            self.gps.into_into_dart().into_dart(),
            self.user_caption.into_into_dart().into_dart(),
            self.recipe.into_into_dart().into_dart(),
            self.stock_id.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::api::capture::metadata_edit::PhotoMetadataRestampRequest
{
}
impl
    flutter_rust_bridge::IntoIntoDart<
        crate::api::capture::metadata_edit::PhotoMetadataRestampRequest,
    > for crate::api::capture::metadata_edit::PhotoMetadataRestampRequest
{
    fn into_into_dart(self) -> crate::api::capture::metadata_edit::PhotoMetadataRestampRequest {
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
impl flutter_rust_bridge::IntoDart for crate::capture::finishing::PreviewExposureMatch {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.target_mean_luma_ire.into_into_dart().into_dart(),
            self.preview_recipe_offset_ev.into_into_dart().into_dart(),
            self.target_luma_std_ire.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::finishing::PreviewExposureMatch
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::finishing::PreviewExposureMatch>
    for crate::capture::finishing::PreviewExposureMatch
{
    fn into_into_dart(self) -> crate::capture::finishing::PreviewExposureMatch {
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
impl flutter_rust_bridge::IntoDart
    for crate::color_science::spectral_emulsion::profiles::PrintPaperProfile
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::StandardPrint => 0.into_dart(),
            Self::PortraitSoftPrint => 1.into_dart(),
            Self::DisplayGlossPrint => 2.into_dart(),
            Self::WarmFiberPrint => 3.into_dart(),
            Self::DirectNegativeScan => 4.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::color_science::spectral_emulsion::profiles::PrintPaperProfile
{
}
impl
    flutter_rust_bridge::IntoIntoDart<
        crate::color_science::spectral_emulsion::profiles::PrintPaperProfile,
    > for crate::color_science::spectral_emulsion::profiles::PrintPaperProfile
{
    fn into_into_dart(
        self,
    ) -> crate::color_science::spectral_emulsion::profiles::PrintPaperProfile {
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
impl flutter_rust_bridge::IntoDart for crate::capture::qr::QrMatrix {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.width.into_into_dart().into_dart(),
            self.modules.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive for crate::capture::qr::QrMatrix {}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::qr::QrMatrix>
    for crate::capture::qr::QrMatrix
{
    fn into_into_dart(self) -> crate::capture::qr::QrMatrix {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::qr::QrPayloadKind {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::FilmicRecipe => 0.into_dart(),
            Self::WebUrl => 1.into_dart(),
            Self::Mailto => 2.into_dart(),
            Self::Tel => 3.into_dart(),
            Self::PlainText => 4.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::qr::QrPayloadKind
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::qr::QrPayloadKind>
    for crate::capture::qr::QrPayloadKind
{
    fn into_into_dart(self) -> crate::capture::qr::QrPayloadKind {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::qr::QrScanDetection {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.payload.into_into_dart().into_dart(),
            self.kind.into_into_dart().into_dart(),
            self.display_label.into_into_dart().into_dart(),
            self.subtitle.into_into_dart().into_dart(),
            self.recipe_json.into_into_dart().into_dart(),
            self.bounds_norm.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::qr::QrScanDetection
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::qr::QrScanDetection>
    for crate::capture::qr::QrScanDetection
{
    fn into_into_dart(self) -> crate::capture::qr::QrScanDetection {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::scopes::RangefinderPatchState {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        [
            self.offset_norm.into_into_dart().into_dart(),
            self.current_sharpness.into_into_dart().into_dart(),
            self.peak_sharpness.into_into_dart().into_dart(),
            self.aligned.into_into_dart().into_dart(),
        ]
        .into_dart()
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::scopes::RangefinderPatchState
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::scopes::RangefinderPatchState>
    for crate::scopes::RangefinderPatchState
{
    fn into_into_dart(self) -> crate::scopes::RangefinderPatchState {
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
impl flutter_rust_bridge::IntoDart
    for crate::recipe::edit_document::selective_merge::RecipeCopyCategory
{
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::FilmStockAndColor => 0.into_dart(),
            Self::FiltersAndEffects => 1.into_dart(),
            Self::ExposureAndWb => 2.into_dart(),
            Self::DenoiseAndSharpening => 3.into_dart(),
            Self::PointColor => 4.into_dart(),
            Self::GeometryAndCrop => 5.into_dart(),
            Self::LocalMasks => 6.into_dart(),
            Self::SpotHeals => 7.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::edit_document::selective_merge::RecipeCopyCategory
{
}
impl
    flutter_rust_bridge::IntoIntoDart<
        crate::recipe::edit_document::selective_merge::RecipeCopyCategory,
    > for crate::recipe::edit_document::selective_merge::RecipeCopyCategory
{
    fn into_into_dart(self) -> crate::recipe::edit_document::selective_merge::RecipeCopyCategory {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::recipe::modes::RecipeInputDomain {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Rgb => 0.into_dart(),
            Self::Raw => 1.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::recipe::modes::RecipeInputDomain
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::recipe::modes::RecipeInputDomain>
    for crate::recipe::modes::RecipeInputDomain
{
    fn into_into_dart(self) -> crate::recipe::modes::RecipeInputDomain {
        self
    }
}
// Codec=Dco (DartCObject based), see doc to use other codecs
impl flutter_rust_bridge::IntoDart for crate::capture::qr::card::RecipeQrCardStyle {
    fn into_dart(self) -> flutter_rust_bridge::for_generated::DartAbi {
        match self {
            Self::Obsidian => 0.into_dart(),
            Self::GalleryWhite => 1.into_dart(),
            _ => unreachable!(),
        }
    }
}
impl flutter_rust_bridge::for_generated::IntoDartExceptPrimitive
    for crate::capture::qr::card::RecipeQrCardStyle
{
}
impl flutter_rust_bridge::IntoIntoDart<crate::capture::qr::card::RecipeQrCardStyle>
    for crate::capture::qr::card::RecipeQrCardStyle
{
    fn into_into_dart(self) -> crate::capture::qr::card::RecipeQrCardStyle {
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
