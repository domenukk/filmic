//! Command-line override structs for chemical emulsion, negative scanning, optics, curves,
//! 8-band HSL, split-toning, and RAW demosaic / highlight reconstruction.

use std::path::PathBuf;

use super::enums::{
    ChannelIsoArg, DehazeModeArg, DemosaicMethodArg, DirCouplerModeArg, FilmGaugeArg,
    GamutWarningArg, GlassFilterArg, HalationModeArg, HlreconModeArg, LensCorrectionArg,
    MistProfileArg, MonoContrastFilterArg, OutputBitDepthArg, SpectralEmulsionModeArg,
    TonemapModeArg,
};

/// Command-line overrides for 7-parameter Beer-Lambert / Cineon color-negative scan calibration.
#[derive(clap::Args, Debug, Clone, Default, PartialEq)]
pub struct NegativeScanCliArgs {
    /// Enable color-negative scan inversion (defaults to C-41 orange mask when no --neg-* params are set)
    #[arg(long = "negative-scan")]
    pub negative_scan: bool,

    /// Unexposed orange film-base + fog linear transmittance R,G,B (each in 1e-4..=1.0)
    #[arg(long = "neg-dmin", value_name = "R,G,B")]
    pub neg_dmin: Option<String>,

    /// Base fog density floor offset subtracted from `-log10(T_norm)` (0.0 to 2.0)
    #[arg(
        long = "neg-density-offset",
        alias = "neg-base-bias",
        help = "Base fog density floor offset subtracted from -log10(T_norm) (0.0 to 2.0)"
    )]
    pub neg_density_offset: Option<f32>,

    /// Negative optical density span mapping to full paper white (0.05 to 4.0)
    #[arg(long = "neg-dmax")]
    pub neg_dmax: Option<f32>,

    /// Photographic print paper contrast gamma (0.1 to 8.0)
    #[arg(long = "neg-gamma", alias = "neg-paper-gamma")]
    pub neg_gamma: Option<f32>,

    /// Enlarger linear print exposure gain (1e-4 to 16.0)
    #[arg(long = "neg-print-exposure", alias = "neg-exposure")]
    pub neg_print_exposure: Option<f32>,

    /// Smooth photographic paper `D_max` black-point toe (0.0 to 1.0)
    #[arg(
        long = "neg-paper-toe",
        alias = "neg-toe",
        help = "Smooth photographic paper D_max black-point toe (0.0 to 1.0)"
    )]
    pub neg_paper_toe: Option<f32>,

    /// Smooth photographic paper highlight shoulder soft-clip (0.0 to 2.0)
    #[arg(
        long = "neg-paper-shoulder",
        alias = "neg-soft-clip",
        alias = "neg-shoulder"
    )]
    pub neg_paper_shoulder: Option<f32>,
}

/// Command-line overrides for DIR couplers, analytical spectral emulsion/enlarger, and halation.
#[derive(clap::Args, Debug, Clone, Default, PartialEq)]
pub struct SpectralChemistryCliArgs {
    /// C-41/K-14 Development Inhibitor Releasing (DIR) coupler strength (0.0 to 1.0)
    #[arg(long = "dir-coupler")]
    pub dir_coupler: Option<f32>,

    /// DIR coupler interlayer topology (edge-only or full-density)
    #[arg(long = "dir-coupler-mode", value_enum)]
    pub dir_coupler_mode: Option<DirCouplerModeArg>,

    /// Emulsion rendering topology (standard or print-cascade)
    #[arg(long = "spectral-emulsion", value_enum)]
    pub spectral_emulsion: Option<SpectralEmulsionModeArg>,

    /// Dichroic enlarger CMY filtration densities C,M,Y (each in 0.0..=2.0)
    #[arg(long = "enlarger-cmy", value_name = "C,M,Y")]
    pub enlarger_cmy: Option<String>,

    /// Uniform optical paper preflash exposure in EV (-16.0 to 0.0; <= -15.5 disabled)
    #[arg(long = "enlarger-preflash-ev", allow_hyphen_values = true)]
    pub enlarger_preflash_ev: Option<f32>,

    /// Enlarger print exposure offset in EV (-4.0 to +4.0)
    #[arg(long = "enlarger-exposure-ev", allow_hyphen_values = true)]
    pub enlarger_exposure_ev: Option<f32>,

    /// Analytical emulsion developer exhaustion strength (0.0 to 1.0)
    #[arg(long = "enlarger-exhaustion")]
    pub enlarger_exhaustion: Option<f32>,

    /// Color-negative emulsion stock profile for print/spectral cascade
    #[arg(long = "negative-profile", value_enum)]
    pub negative_profile: Option<super::enums::NegativeProfileArg>,

    /// Darkroom print paper or direct-scan profile for print/spectral cascade
    #[arg(long = "print-paper", value_enum)]
    pub print_paper: Option<super::enums::PrintPaperArg>,

    /// Mid-gray D(0)- and D_max-locked print paper contrast morph (0.50 to 2.00)
    #[arg(long = "paper-contrast")]
    pub paper_contrast: Option<f32>,

    /// Darkroom print-paper surface glare veil fraction (0.0 to 0.06)
    #[arg(long = "print-glare")]
    pub print_glare: Option<f32>,

    /// Multi-bounce halation response topology (additive or energy-conserving)
    #[arg(long = "halation-mode", value_enum)]
    pub halation_mode: Option<HalationModeArg>,

    /// Multi-bounce halation pyramid octave count (1..=6)
    #[arg(long = "halation-bounces")]
    pub halation_bounces: Option<u32>,

    /// Smooth C1 exponential pre-halation/mist highlight expansion for SDR/clipped inputs (0.0..=1.0)
    #[arg(long = "halation-highlight-boost")]
    pub halation_highlight_boost: Option<f32>,
}

/// Command-line overrides for film gauge, grain microstructure, optics, metering, graduated ND,
/// dehaze mode, Fast Local Laplacian (`llap`), and monitoring overlays.
#[derive(clap::Args, Debug, Clone, Default, PartialEq)]
pub struct OpticsAndDetailCliArgs {
    /// Physical film gate format gauge (stock-default, super8, half-frame, 35mm, 645, 6x7, 4x5)
    #[arg(long = "film-gauge", value_enum)]
    pub film_gauge: Option<FilmGaugeArg>,

    /// Film grain clumping / roughness scale (0.0 to 2.0)
    #[arg(long = "grain-roughness")]
    pub grain_roughness: Option<f32>,

    /// Film grain RGB dye-cloud chroma correlation (0.0 = chroma, 1.0 = monochrome)
    #[arg(long = "grain-color-corr")]
    pub grain_color_corr: Option<f32>,

    /// Purple/green axial chromatic aberration defringing strength (0.0 to 1.0)
    #[arg(long = "defringe")]
    pub defringe: Option<f32>,

    /// Demosaic maze / color moire suppression strength (0.0 to 1.0)
    #[arg(long = "moire")]
    pub moire: Option<f32>,

    /// Film Sim intrinsic default exposure compensation offset in EV (-2.0 to +2.0)
    #[arg(long = "default-ev", allow_hyphen_values = true)]
    pub default_ev: Option<f32>,

    /// Film Sim Auto White Balance warmth/coolness shift in Kelvin (-2000 to +2000)
    #[arg(long = "awb-kelvin", allow_hyphen_values = true)]
    pub awb_kelvin: Option<f32>,

    /// Film Sim Auto White Balance green-magenta tint shift (-50 to +50)
    #[arg(long = "awb-tint", allow_hyphen_values = true)]
    pub awb_tint: Option<f32>,

    /// Oriented Beer-Lambert graduated ND optical density in stops (0.0 to 8.0)
    #[arg(long = "grad-nd-stops")]
    pub grad_nd_stops: Option<f32>,

    /// Oriented graduated ND clockwise rotation angle in degrees (-180.0 to +180.0)
    #[arg(long = "grad-nd-angle", allow_hyphen_values = true)]
    pub grad_nd_angle: Option<f32>,

    /// Oriented graduated ND smoothstep transition softness (0.0 to 4.0)
    #[arg(long = "grad-nd-softness")]
    pub grad_nd_softness: Option<f32>,

    /// Oriented graduated ND normalized horizon pivot X,Y (each in 0.0..=1.0)
    #[arg(long = "grad-nd-anchor", value_name = "X,Y")]
    pub grad_nd_anchor: Option<String>,

    /// Oriented graduated ND glass tint R,G,B (each in 0.0..=1.0)
    #[arg(long = "grad-nd-tint", value_name = "R,G,B")]
    pub grad_nd_tint: Option<String>,

    /// Atmospheric dehaze algorithm (local-contrast or dark-channel-guided)
    #[arg(long = "dehaze-mode", value_enum)]
    pub dehaze_mode: Option<DehazeModeArg>,

    /// Enable clean-room Fast Local Laplacian Pyramid local contrast mode
    #[arg(long = "llap")]
    pub llap: bool,

    /// Fast Local Laplacian fine octave detail gain (-1.0 to +2.0)
    #[arg(long = "llap-fine", allow_hyphen_values = true)]
    pub llap_fine: Option<f32>,

    /// Fast Local Laplacian medium octave structure gain (-1.0 to +2.0)
    #[arg(long = "llap-medium", allow_hyphen_values = true)]
    pub llap_medium: Option<f32>,

    /// Fast Local Laplacian coarse octave macro contrast gain (-1.0 to +2.0)
    #[arg(long = "llap-coarse", allow_hyphen_values = true)]
    pub llap_coarse: Option<f32>,

    /// Fast Local Laplacian log-luminance edge-stopping sigma (0.05 to 1.0)
    #[arg(long = "llap-sigma")]
    pub llap_sigma: Option<f32>,

    /// Fast Local Laplacian halo-free local shadow tone shift (-1.0 to +1.0)
    #[arg(long = "llap-shadow", allow_hyphen_values = true)]
    pub llap_shadow: Option<f32>,

    /// Fast Local Laplacian halo-free local highlight tone shift (-1.0 to +1.0)
    #[arg(long = "llap-highlight", allow_hyphen_values = true)]
    pub llap_highlight: Option<f32>,

    /// Out-of-gamut checkerboard warning overlay space
    #[arg(long = "gamut-warning", value_enum)]
    pub gamut_warning: Option<GamutWarningArg>,

    /// Monochrome RGB or luminance channel isolation overlay
    #[arg(long = "channel-iso", value_enum)]
    pub channel_iso: Option<ChannelIsoArg>,
}

/// Command-line overrides for freeform PCHIP curves, `OKLab` chroma curves, 8-band HSL, and split-toning.
#[derive(clap::Args, Debug, Clone, Default, PartialEq)]
pub struct CurvesAndColorCliArgs {
    /// Freeform master luma PCHIP curve knots x0:y0,x1:y1,... (2..=16 knots in 0.0..=1.0)
    #[arg(long = "curves-master", value_name = "X:Y,...")]
    pub curves_master: Option<String>,

    /// Freeform red channel PCHIP curve knots x0:y0,x1:y1,...
    #[arg(long = "curves-red", value_name = "X:Y,...")]
    pub curves_red: Option<String>,

    /// Freeform green channel PCHIP curve knots x0:y0,x1:y1,...
    #[arg(long = "curves-green", value_name = "X:Y,...")]
    pub curves_green: Option<String>,

    /// Freeform blue channel PCHIP curve knots x0:y0,x1:y1,...
    #[arg(long = "curves-blue", value_name = "X:Y,...")]
    pub curves_blue: Option<String>,

    /// 8-knot `OKLab` chroma-by-luma (C/Y) curve multipliers v0,...,v7 (each in 0.0..=2.0)
    #[arg(
        long = "curves-c-by-y",
        value_name = "V0,...,V7",
        help = "8-knot OKLab chroma-by-luma (C/Y) curve multipliers v0,...,v7 (each in 0.0..=2.0)"
    )]
    pub curves_c_by_y: Option<String>,

    /// 8-knot `OKLab` chroma-by-chroma (C/C) curve multipliers v0,...,v7 (each in 0.0..=2.0)
    #[arg(
        long = "curves-c-by-c",
        value_name = "V0,...,V7",
        help = "8-knot OKLab chroma-by-chroma (C/C) curve multipliers v0,...,v7 (each in 0.0..=2.0)"
    )]
    pub curves_c_by_c: Option<String>,

    /// L-guided `OKLab` (a, b) chroma pre-smoothing strength (0.0 to 1.0)
    #[arg(
        long = "guided-chroma-smooth",
        help = "L-guided OKLab (a, b) chroma pre-smoothing strength (0.0 to 1.0)"
    )]
    pub guided_chroma_smooth: Option<f32>,

    /// Repeatable 8-band OKLCH HSL adjustment band:hue,sat,luma (e.g. red:5,0.2,-0.1)
    #[arg(
        long = "hsl-band",
        value_name = "BAND:HUE,SAT,LUMA",
        allow_hyphen_values = true
    )]
    pub hsl_bands: Vec<String>,

    /// Split-toning shadow hue:saturation pair (hue 0.0..=360.0, saturation 0.0..=1.0)
    #[arg(long = "split-shadow", value_name = "HUE:SAT")]
    pub split_shadow: Option<String>,

    /// Split-toning highlight hue:saturation pair (hue 0.0..=360.0, saturation 0.0..=1.0)
    #[arg(long = "split-highlight", value_name = "HUE:SAT")]
    pub split_highlight: Option<String>,

    /// Split-toning shadow/highlight pivot balance (-1.0 to +1.0)
    #[arg(long = "split-balance", allow_hyphen_values = true)]
    pub split_balance: Option<f32>,
}

/// Command-line overrides for RAW scene-linear demosaicing and highlight reconstruction (`HlreconConfig`).
#[derive(clap::Args, Debug, Clone, Default, PartialEq)]
pub struct RawDevelopCliArgs {
    /// 2x2 Bayer RAW/DNG scene-linear demosaic algorithm (rcd, mhc, neural, half-size); 6x6 X-Trans uses directional X-Trans demosaic
    #[arg(long = "demosaic", value_enum)]
    pub demosaic: Option<DemosaicMethodArg>,

    /// RAW clipped-highlight reconstruction mode (off, opposed, auto-pyramid, force-pyramid)
    #[arg(long = "hilite-mode", value_enum)]
    pub hilite_mode: Option<HlreconModeArg>,

    /// Highlight reconstruction sensor white-level clip scale (0.50 to 1.05)
    #[arg(long = "hilite-white-scale")]
    pub hilite_white_scale: Option<f32>,

    /// Highlight reconstruction boundary CA fringe desaturation strength (0.0 to 2.0)
    #[arg(long = "hilite-desat", alias = "hilite-strength")]
    pub hilite_desat: Option<f32>,

    /// Highlight reconstruction clip-onset ramp softness multiplier (0.25 to 4.0)
    #[arg(long = "hilite-softness")]
    pub hilite_softness: Option<f32>,
}

impl RawDevelopCliArgs {
    /// Returns `true` when any non-default RAW demosaic or highlight reconstruction override is requested.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.demosaic.is_some()
            || self.hilite_mode.is_some()
            || self.hilite_white_scale.is_some()
            || self.hilite_desat.is_some()
            || self.hilite_softness.is_some()
    }
}

/// Command-line overrides for physical chemical emulsion, darkroom parameters, and XMP notes.
#[derive(clap::Args, Debug, Clone, Default, PartialEq)]
pub struct EmulsionOverrideArgs {
    /// Chemical bleach bypass silver retention mode (none, subtle, moderate, full)
    #[arg(long = "bleach-bypass")]
    pub bleach_bypass: Option<String>,

    /// Bleach bypass silver retention intensity factor (0.0 to 1.0)
    #[arg(long = "bleach-intensity")]
    pub bleach_intensity: Option<f32>,

    /// Near-infrared false-color emulsion mode (none, eir, wood-effect, supercolor)
    #[arg(long = "infrared")]
    pub infrared: Option<String>,

    /// Infrared false-color emulsion intensity (0.0 to 1.0)
    #[arg(long = "infrared-intensity")]
    pub infrared_intensity: Option<f32>,

    /// Emulsion cross-processing mode (none, e6-in-c41, c41-in-e6, color-chrome, color-chrome-blue, luma-skin-pro)
    #[arg(long = "cross-process")]
    pub cross_process: Option<String>,

    /// Sabattier pseudo-solarization mode (none, subtle, dramatic)
    #[arg(long = "solarization")]
    pub solarization: Option<String>,

    /// Sabattier pseudo-solarization effect intensity (0.0 to 1.0)
    #[arg(long = "solarization-intensity")]
    pub solarization_intensity: Option<f32>,

    /// Sabattier solarization luminance threshold (0.1 to 0.9)
    #[arg(long = "solarization-threshold")]
    pub solarization_threshold: Option<f32>,

    /// Chemical darkroom toning bath (none, selenium, sepia, cyanotype, platinum-palladium, gold)
    #[arg(long = "toner")]
    pub toner: Option<String>,

    /// Chemical darkroom toning bath intensity (0.0 to 1.0)
    #[arg(long = "toner-intensity")]
    pub toner_intensity: Option<f32>,

    /// Chemical darkroom toning balance between highlights and shadows (-1.0 to 1.0)
    #[arg(long = "toner-balance")]
    pub toner_balance: Option<f32>,

    /// Ansel Adams Zone System Hurter & Driffield characteristic gamma (0.2 to 3.0)
    #[arg(long = "zone-gamma")]
    pub zone_gamma: Option<f32>,

    /// Ansel Adams Zone System Hurter & Driffield characteristic toe compression (-1.0 to 1.0)
    #[arg(long = "zone-toe")]
    pub zone_toe: Option<f32>,

    /// Ansel Adams Zone System Hurter & Driffield characteristic shoulder rolloff (-1.0 to 1.0)
    #[arg(long = "zone-shoulder")]
    pub zone_shoulder: Option<f32>,

    /// Custom recipe explanation or shooting note embedded into output XMP metadata
    #[arg(long = "explanation", alias = "description", value_name = "TEXT")]
    pub explanation: Option<String>,

    /// Optional roll, frame, or date caption imprinted on framed photo borders
    #[arg(long = "frame-caption")]
    pub frame_caption: Option<String>,

    /// Exposure compensation override in EV stops (-6.0 to +6.0)
    #[arg(long = "exposure", allow_hyphen_values = true)]
    pub exposure: Option<f32>,

    /// Contrast multiplier override (0.2 to 2.0)
    #[arg(long = "contrast")]
    pub contrast: Option<f32>,

    /// Highlight shoulder rolloff override (0.0 to 1.0)
    #[arg(long = "highlights")]
    pub highlights: Option<f32>,

    /// Shadow lift or crush override (-1.0 to +1.0)
    #[arg(long = "shadows", allow_hyphen_values = true)]
    pub shadows: Option<f32>,

    /// Color saturation multiplier override (0.0 to 2.0)
    #[arg(long = "saturation")]
    pub saturation: Option<f32>,

    /// Enable scene-adaptive auto white balance (conflicts with --temp and --tint)
    #[arg(long = "auto-wb", conflicts_with_all = ["temp", "tint"])]
    pub auto_wb: bool,

    /// White balance color temperature in Kelvin (2000 to 12000)
    #[arg(long = "temp", alias = "temperature")]
    pub temp: Option<f32>,

    /// White balance green-magenta tint override (-100 to +100)
    #[arg(long = "tint", allow_hyphen_values = true)]
    pub tint: Option<f32>,

    /// Local midtone micro-contrast clarity override (-1.0 to +1.0)
    #[arg(long = "clarity", allow_hyphen_values = true)]
    pub clarity: Option<f32>,

    /// Contrast-adaptive output sharpening override (0.0 to 2.0)
    #[arg(long = "sharpening")]
    pub sharpening: Option<f32>,

    /// Pre-demosaic RAW capture detail deconvolution override (0.0 to 1.0)
    #[arg(long = "capture-detail")]
    pub capture_detail: Option<f32>,

    /// Luminance noise reduction strength override (0.0 to 1.0)
    #[arg(long = "denoise-luma")]
    pub denoise_luma: Option<f32>,

    /// Chrominance noise reduction strength override (0.0 to 1.0)
    #[arg(long = "denoise-chroma")]
    pub denoise_chroma: Option<f32>,

    /// Optical edge vignetting amount override (0.0 to 1.0)
    #[arg(long = "vignette")]
    pub vignette: Option<f32>,

    /// Atmospheric dehaze override (-1.0 to +1.0)
    #[arg(long = "dehaze", allow_hyphen_values = true)]
    pub dehaze: Option<f32>,

    /// Optical mist diffusion strength override (0.0 to 1.0)
    #[arg(long = "diffusion")]
    pub diffusion: Option<f32>,

    /// Local tone-mapping compression strength override (0.0 to 1.0)
    #[arg(long = "local-tone")]
    pub local_tone: Option<f32>,

    /// Automatic RAW optical lens correction mode (auto or off)
    #[arg(long = "lens-correction", value_enum)]
    pub lens_correction: Option<LensCorrectionArg>,

    /// Scene-to-display tonemapping operator (agx, aces, reinhard, or sigmoid)
    #[arg(long = "tonemap", value_enum)]
    pub tonemap: Option<TonemapModeArg>,

    /// Panchromatic monochrome optical contrast filter (none, yellow, orange, red, or green)
    #[arg(long = "mono-filter", value_enum)]
    pub mono_filter: Option<MonoContrastFilterArg>,

    /// Physical 41-band optical glass filter
    #[arg(long = "glass-filter", value_enum)]
    pub glass_filter: Option<GlassFilterArg>,

    /// Physical 9-exponential optical lens mist profile (classic-mist, soft-micro, warm-halo, or atmospheric-bloom)
    #[arg(long = "mist-profile", value_enum)]
    pub mist_profile: Option<MistProfileArg>,

    /// Optical lens mist scatter strength (0.0 to 2.0; defaults to 0.35 when --mist-profile is set)
    #[arg(long = "mist-strength")]
    pub mist_strength: Option<f32>,

    /// Strip all privacy/identifying metadata (EXIF, GPS, XMP, IPTC, COM, C2PA) via strict allowlist
    #[arg(long = "strip-metadata")]
    pub strip_metadata: bool,

    /// Horizon straightening angle in degrees (-15.0 to +15.0)
    #[arg(long = "horizon", alias = "horizon-roll", allow_hyphen_values = true)]
    pub horizon: Option<f32>,

    /// Vertical perspective keystone tilt (-0.5 to +0.5)
    #[arg(
        long = "vertical-tilt",
        alias = "keystone-pitch",
        allow_hyphen_values = true
    )]
    pub vertical_tilt: Option<f32>,

    /// Horizontal perspective keystone tilt (-0.5 to +0.5)
    #[arg(
        long = "horizontal-tilt",
        alias = "keystone-yaw",
        allow_hyphen_values = true
    )]
    pub horizontal_tilt: Option<f32>,

    /// Film grain amount override (0.0 to 1.0)
    #[arg(long = "grain")]
    pub grain: Option<f32>,

    /// Optical halation strength override (0.0 to 1.0)
    #[arg(long = "halation")]
    pub halation: Option<f32>,

    /// ISO 21496-1 specular HDR headroom in EV stops (0.0 to 2.0)
    #[arg(long = "hdr-headroom")]
    pub hdr_headroom: Option<f32>,

    /// Target output color gamut (srgb or display-p3)
    #[arg(long = "gamut", alias = "color-space")]
    pub gamut: Option<String>,

    /// Output bit depth (8 default, or 16 for 16-bit PNG/TIFF/JXL)
    #[arg(long = "bit-depth", value_enum)]
    pub bit_depth: Option<OutputBitDepthArg>,

    /// Repeatable .filmic Filter Stack (filmic-filter-stack-v1) layered in order
    #[arg(long = "filter-stack", value_name = "PATH")]
    pub filter_stacks: Vec<PathBuf>,

    /// Repeatable inline modifier spec (e.g. mist:0.25, grain:strip, push:+1.0, border:35mm)
    #[arg(long = "filter", value_name = "SPEC")]
    pub filters: Vec<String>,

    /// Preserve each photo's per-image Layer-1 edits & active Layer-3 modifiers from XMP/sidecar
    #[arg(long = "preserve-photo-layers")]
    pub preserve_photo_layers: bool,

    /// One-shot Layer-1 tone, sensor denoise, and scanned-negative auto-solver flags
    #[command(flatten)]
    pub auto_tone_sensor: super::super::filter_stack_ops::AutoDevelopToneCliArgs,

    /// One-shot Layer-1 horizon and sensor-dust auto-solver flags
    #[command(flatten)]
    pub auto_retouch: super::super::filter_stack_ops::AutoDevelopRetouchCliArgs,

    /// Color-negative scan inversion and 7-parameter Negadoctor calibration flags
    #[command(flatten)]
    pub negative_scan: NegativeScanCliArgs,

    /// DIR coupler, analytical spectral emulsion/enlarger, and multi-bounce halation flags
    #[command(flatten)]
    pub spectral_chemistry: SpectralChemistryCliArgs,

    /// Film gauge, grain microstructure, optics, graduated ND, dehaze, llap, and overlay flags
    #[command(flatten)]
    pub optics_detail: OpticsAndDetailCliArgs,

    /// Freeform PCHIP curves, `OKLab` chroma curves, 8-band HSL, and split-toning flags
    #[command(flatten)]
    pub curves_color: CurvesAndColorCliArgs,

    /// RAW scene-linear demosaic and highlight reconstruction overrides
    #[command(flatten)]
    pub raw_develop: RawDevelopCliArgs,
}
