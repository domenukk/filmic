import 'dart:typed_data';

import '../../rust/api/ssot_recipe.dart' as rust_ssot_recipe;
import '../../rust/color_science/bleach_bypass.dart' as rust_bleach_bypass;
import '../../rust/color_science/cross_processing.dart'
    as rust_cross_processing;
import '../../rust/color_science/darkroom_chemistry.dart';
import '../../rust/color_science/darkroom_chemistry/neg_scan.dart';
import '../../rust/color_science/diffusion_psf.dart';
import '../../rust/color_science/infrared.dart' as rust_infrared;
import '../../rust/color_science/solarization.dart' as rust_solarization;
import '../../rust/color_science/spectral_emulsion.dart';
import '../../rust/color_science/spectral_filter.dart';
import '../../rust/color_science/toning.dart' as rust_toning;
import '../../rust/color_science/working_space.dart' as rust_working_space;
import '../../rust/optics/types.dart' as rust_optics;
import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../../rust/recipe/color_curves.dart';
import '../../rust/recipe/grading_extensions.dart';
import '../../rust/recipe/local_layers.dart';
import '../../rust/recipe/modes.dart' as rust_modes;
import '../../rust/recipe/optics_and_emulsion.dart';
import '../constants/app_constants.dart';
import 'camera_enums.dart';

export 'recipe_grading_extensions.dart';
export 'recipe_s57_extensions.dart';
export 'recipe_s79_extensions.dart';

const String _recipeShareTitleSeparator = ' — ';
const String _recipeShareLineBreak = '\n';

/// Strongly-typed immutable copy and domain-accessor extensions on the Rust-generated [FilmRecipe].
extension FilmRecipeCopyAndTypedAccessX on FilmRecipe {
  /// Human-readable explanation of this film simulation's emulsion and look character.
  String get explanation => description.trim();

  /// Formats a shareable text payload pairing the recipe title and [explanation]
  /// with its `filmic://` [deepLink].
  String formatShareableRecipeText(String deepLink) {
    final cleanExplanation = explanation;
    if (cleanExplanation.isEmpty) {
      return deepLink;
    }
    return '${name.trim()}$_recipeShareTitleSeparator$cleanExplanation$_recipeShareLineBreak$deepLink';
  }

  /// Reads the saturation offset (`[-1.0, 1.0]`) for a specific [HslColorBand].
  double saturationForBand(HslColorBand band) => switch (band) {
        HslColorBand.reds => hslSatReds,
        HslColorBand.oranges => hslSatOranges,
        HslColorBand.yellows => hslSatYellows,
        HslColorBand.greens => hslSatGreens,
        HslColorBand.cyans => hslSatCyans,
        HslColorBand.blues => hslSatBlues,
        HslColorBand.purples => hslSatPurples,
        HslColorBand.magentas => hslSatMagentas,
      };

  /// Reads the luminance offset (`[-1.0, 1.0]`) for a specific [HslColorBand].
  double luminanceForBand(HslColorBand band) => switch (band) {
        HslColorBand.reds => hslLumReds,
        HslColorBand.oranges => hslLumOranges,
        HslColorBand.yellows => hslLumYellows,
        HslColorBand.greens => hslLumGreens,
        HslColorBand.cyans => hslLumCyans,
        HslColorBand.blues => hslLumBlues,
        HslColorBand.purples => hslLumPurples,
        HslColorBand.magentas => hslLumMagentas,
      };

  /// Returns a copy of this [FilmRecipe] with the updated saturation for [band].
  FilmRecipe withBandSaturation(HslColorBand band, double value) =>
      switch (band) {
        HslColorBand.reds => copyWith(hslSatReds: value),
        HslColorBand.oranges => copyWith(hslSatOranges: value),
        HslColorBand.yellows => copyWith(hslSatYellows: value),
        HslColorBand.greens => copyWith(hslSatGreens: value),
        HslColorBand.cyans => copyWith(hslSatCyans: value),
        HslColorBand.blues => copyWith(hslSatBlues: value),
        HslColorBand.purples => copyWith(hslSatPurples: value),
        HslColorBand.magentas => copyWith(hslSatMagentas: value),
      };

  /// Returns a copy of this [FilmRecipe] with the updated luminance for [band].
  FilmRecipe withBandLuminance(HslColorBand band, double value) =>
      switch (band) {
        HslColorBand.reds => copyWith(hslLumReds: value),
        HslColorBand.oranges => copyWith(hslLumOranges: value),
        HslColorBand.yellows => copyWith(hslLumYellows: value),
        HslColorBand.greens => copyWith(hslLumGreens: value),
        HslColorBand.cyans => copyWith(hslLumCyans: value),
        HslColorBand.blues => copyWith(hslLumBlues: value),
        HslColorBand.purples => copyWith(hslLumPurples: value),
        HslColorBand.magentas => copyWith(hslLumMagentas: value),
      };

  TonemapCurveMode get typedTonemapMode =>
      TonemapCurveMode.fromRust(tonemapMode);

  SensorLogMode get typedLogMode => SensorLogMode.fromRust(logMode);

  OutputColorSpace get typedColorSpace => OutputColorSpace.fromRust(colorSpace);

  FocusPeakingColor get typedPeakingColor =>
      FocusPeakingColor.fromRust(peakingColor);

  FlareAnamorphicTint get typedFlareStreakTint =>
      FlareAnamorphicTint.fromRust(flareStreakTint);

  ApertureBladeCount get typedApertureBlades =>
      ApertureBladeCount.fromRust(apertureBlades);

  AnamorphicDesqueezeFactor get typedDesqueezeRatio =>
      AnamorphicDesqueezeFactor.fromRust(desqueezeRatio);

  FramingAspectRatio get typedFramingMask =>
      FramingAspectRatio.fromRust(framingMask);

  FramingMaskOpacity get typedFramingMaskMode =>
      FramingMaskOpacity.fromRust(framingMaskMode);

  ChemicalTonerType get typedDarkroomToner =>
      ChemicalTonerType.fromRust(darkroomToner);

  CrossProcessMode get typedCrossProcessMode =>
      CrossProcessMode.fromRust(crossProcessMode);

  SolarizationMode get typedSolarizationMode =>
      SolarizationMode.fromRust(solarizationMode);

  BleachBypassMode get typedBleachBypassMode =>
      BleachBypassMode.fromRust(bleachBypassMode);

  InfraredMode get typedInfraredMode => InfraredMode.fromRust(infraredMode);

  bool get zebraStripesEnabled => overlays.zebraStripesEnabled;

  bool get falseColorEnabled => overlays.falseColorEnabled;

  bool get waveformEnabled => overlays.waveformEnabled;

  /// Immutable field-level copy constructor for the FRB [FilmRecipe] data struct.
  ///
  /// Formatted with standard `dart format` (one parameter and one field assignment per line).
  FilmRecipe copyWith({
    bool? smartAwb,
    double? temperature,
    double? tint,
    bool? smartExposure,
    double? shadowLift,
    double? highlightRolloff,
    double? saturation,
    double? contrast,
    double? clarity,
    double? sharpening,
    double? denoiseChroma,
    double? denoiseLuma,
    double? facePriorityWeight,
    double? vignetteAmount,
    double? vignetteMidpoint,
    double? vignetteFeather,
    double? hdrIntensity,
    double? curvesMidpoint,
    double? lightLeakIntensity,
    double? halationAmount,
    double? grainAmount,
    double? grainRoughness,
    double? grainColorCorrelation,
    double? chromaticAberrationAmount,
    double? lensDistortionAmount,
    int? iso,
    BigInt? exposureTimeNs,
    double? exposureCompensation,
    FilmStockId? filmStock,
    bool clearFilmStock = false,
    Float32List? colorMatrix,
    String? name,
    String? author,
    String? description,
    double? peakingSensitivity,
    rust_modes.FocusPeakingColor? peakingColor,
    MonitoringOverlays? overlays,
    bool? zebraStripesEnabled,
    bool? falseColorEnabled,
    bool? waveformEnabled,
    double? curvesToeR,
    double? curvesToeG,
    double? curvesToeB,
    double? curvesShoulderR,
    double? curvesShoulderG,
    double? curvesShoulderB,
    double? hslSatReds,
    double? hslSatOranges,
    double? hslSatYellows,
    double? hslSatGreens,
    double? hslSatCyans,
    double? hslSatBlues,
    double? hslSatPurples,
    double? hslSatMagentas,
    double? hslLumReds,
    double? hslLumOranges,
    double? hslLumYellows,
    double? hslLumGreens,
    double? hslLumCyans,
    double? hslLumBlues,
    double? hslLumPurples,
    double? hslLumMagentas,
    double? splitShadowHue,
    double? splitShadowSaturation,
    double? splitHighlightHue,
    double? splitHighlightSaturation,
    double? splitBalance,
    double? time,
    rust_modes.SensorLogMode? logMode,
    rust_modes.TonemapMode? tonemapMode,
    double? blackLevel,
    rust_modes.RecipeInputDomain? isRaw,
    rust_working_space.OutputColorSpace? colorSpace,
    double? dpcThreshold,
    double? gicThreshold,
    double? lensShadingR,
    double? lensShadingG,
    double? lensShadingB,
    double? localTonemapStrength,
    MonoContrastFilter? monoContrastFilter,
    double? flareAnamorphicStreak,
    rust_optics.AnamorphicCoating? flareStreakTint,
    double? flareGhostIntensity,
    double? spectralDispersionAmount,
    rust_optics.ApertureBladeCount? apertureBlades,
    double? lensDistortionK2,
    rust_optics.AnamorphicDesqueeze? desqueezeRatio,
    rust_optics.FramingAspectRatio? framingMask,
    rust_optics.FramingMaskOpacity? framingMaskMode,
    rust_toning.DarkroomToner? darkroomToner,
    double? tonerIntensity,
    double? tonerBalance,
    double? hdGamma,
    double? hdToe,
    double? hdShoulder,
    rust_cross_processing.CrossProcessMode? crossProcessMode,
    rust_solarization.SolarizationMode? solarizationMode,
    double? solarizationIntensity,
    double? solarizationThreshold,
    rust_bleach_bypass.BleachBypassMode? bleachBypassMode,
    double? bleachBypassIntensity,
    rust_infrared.InfraredMode? infraredMode,
    double? infraredIntensity,
    double? hslHueRed,
    double? hslHueOrange,
    double? hslHueYellow,
    double? hslHueGreen,
    double? hslHueAqua,
    double? hslHueBlue,
    double? hslHuePurple,
    double? hslHueMagenta,
    FilmFormatGauge? filmFormatGauge,
    double? captureSharpening,
    double? dirCouplerStrength,
    bool? negativeScanInversion,
    double? horizonRollDeg,
    double? keystonePitch,
    double? keystoneYaw,
    double? defaultExposureEv,
    double? awbShiftKelvin,
    double? awbShiftTint,
    double? defringeAmount,
    double? moireSuppression,
    double? diffusionAmount,
    double? dehazeAmount,
    double? hdrHeadroom,
    LensCorrectionMode? lensCorrection,
    double? stockIntensity,
    ColorBalanceThreeWay? colorBalanceThreeWay,
    List<TargetedColorSlice>? colorSlices,
    List<SpotHealStroke>? spotHeals,
    List<LocalAdjustmentLayer>? localLayers,
    OpticalMistProfile? opticalMistProfile,
    double? opticalMistStrength,
    double? opticalMistScale,
    double? opticalMistWarmth,
    SpectralGlassFilter? spectralGlassFilter,
    SpectralCustomFilter? spectralCustomFilter,
    bool clearSpectralCustomFilter = false,
    NegativeScanConfig? negativeScanConfig,
    bool clearNegativeScanConfig = false,
    DirCouplerMode? dirCouplerMode,
    SpectralEmulsionMode? spectralEmulsionMode,
    SpectralEnlargerConfig? spectralEnlargerConfig,
    bool clearSpectralEnlargerConfig = false,
    int? halationBounces,
    HalationResponseMode? halationEnergyConserving,
    double? halationHighlightBoost,
    ColorCurvesConfig? colorCurves,
    bool clearColorCurves = false,
    GamutWarningSpace? gamutWarningSpace,
    ChannelIsolationMode? channelIsolationMode,
    DehazeMode? dehazeMode,
    GraduatedNdRecipe? graduatedNd,
    bool clearGraduatedNd = false,
    LocalContrastMode? localContrastMode,
    LocalLaplacianConfig? localLaplacianConfig,
    bool clearLocalLaplacianConfig = false,
    HighlightReconstructConfig? highlightReconstruct,
  }) {
    final baseOverlays = overlays ?? this.overlays;
    return FilmRecipe(
      smartAwb: smartAwb ?? this.smartAwb,
      temperature: temperature ?? this.temperature,
      tint: tint ?? this.tint,
      smartExposure: smartExposure ?? this.smartExposure,
      shadowLift: shadowLift ?? this.shadowLift,
      highlightRolloff: highlightRolloff ?? this.highlightRolloff,
      saturation: saturation ?? this.saturation,
      contrast: contrast ?? this.contrast,
      clarity: clarity ?? this.clarity,
      sharpening: sharpening ?? this.sharpening,
      denoiseChroma: denoiseChroma ?? this.denoiseChroma,
      denoiseLuma: denoiseLuma ?? this.denoiseLuma,
      facePriorityWeight: facePriorityWeight ?? this.facePriorityWeight,
      vignetteAmount: vignetteAmount ?? this.vignetteAmount,
      vignetteMidpoint: vignetteMidpoint ?? this.vignetteMidpoint,
      vignetteFeather: vignetteFeather ?? this.vignetteFeather,
      hdrIntensity: hdrIntensity ?? this.hdrIntensity,
      curvesMidpoint: curvesMidpoint ?? this.curvesMidpoint,
      lightLeakIntensity: lightLeakIntensity ?? this.lightLeakIntensity,
      halationAmount: halationAmount ?? this.halationAmount,
      grainAmount: grainAmount ?? this.grainAmount,
      grainRoughness: grainRoughness ?? this.grainRoughness,
      grainColorCorrelation:
          grainColorCorrelation ?? this.grainColorCorrelation,
      chromaticAberrationAmount:
          chromaticAberrationAmount ?? this.chromaticAberrationAmount,
      lensDistortionAmount: lensDistortionAmount ?? this.lensDistortionAmount,
      iso: iso ?? this.iso,
      exposureTimeNs: exposureTimeNs ?? this.exposureTimeNs,
      exposureCompensation: exposureCompensation ?? this.exposureCompensation,
      filmStock: clearFilmStock ? null : (filmStock ?? this.filmStock),
      colorMatrix: colorMatrix ?? this.colorMatrix,
      name: name ?? this.name,
      author: author ?? this.author,
      description: description ?? this.description,
      peakingSensitivity: peakingSensitivity ?? this.peakingSensitivity,
      peakingColor: peakingColor ?? this.peakingColor,
      overlays: MonitoringOverlays(
        zebraStripesEnabled:
            zebraStripesEnabled ?? baseOverlays.zebraStripesEnabled,
        falseColorEnabled: falseColorEnabled ?? baseOverlays.falseColorEnabled,
        waveformEnabled: waveformEnabled ?? baseOverlays.waveformEnabled,
      ),
      curvesToeR: curvesToeR ?? this.curvesToeR,
      curvesToeG: curvesToeG ?? this.curvesToeG,
      curvesToeB: curvesToeB ?? this.curvesToeB,
      curvesShoulderR: curvesShoulderR ?? this.curvesShoulderR,
      curvesShoulderG: curvesShoulderG ?? this.curvesShoulderG,
      curvesShoulderB: curvesShoulderB ?? this.curvesShoulderB,
      hslSatReds: hslSatReds ?? this.hslSatReds,
      hslSatOranges: hslSatOranges ?? this.hslSatOranges,
      hslSatYellows: hslSatYellows ?? this.hslSatYellows,
      hslSatGreens: hslSatGreens ?? this.hslSatGreens,
      hslSatCyans: hslSatCyans ?? this.hslSatCyans,
      hslSatBlues: hslSatBlues ?? this.hslSatBlues,
      hslSatPurples: hslSatPurples ?? this.hslSatPurples,
      hslSatMagentas: hslSatMagentas ?? this.hslSatMagentas,
      hslLumReds: hslLumReds ?? this.hslLumReds,
      hslLumOranges: hslLumOranges ?? this.hslLumOranges,
      hslLumYellows: hslLumYellows ?? this.hslLumYellows,
      hslLumGreens: hslLumGreens ?? this.hslLumGreens,
      hslLumCyans: hslLumCyans ?? this.hslLumCyans,
      hslLumBlues: hslLumBlues ?? this.hslLumBlues,
      hslLumPurples: hslLumPurples ?? this.hslLumPurples,
      hslLumMagentas: hslLumMagentas ?? this.hslLumMagentas,
      splitShadowHue: splitShadowHue ?? this.splitShadowHue,
      splitShadowSaturation:
          splitShadowSaturation ?? this.splitShadowSaturation,
      splitHighlightHue: splitHighlightHue ?? this.splitHighlightHue,
      splitHighlightSaturation:
          splitHighlightSaturation ?? this.splitHighlightSaturation,
      splitBalance: splitBalance ?? this.splitBalance,
      time: time ?? this.time,
      logMode: logMode ?? this.logMode,
      tonemapMode: tonemapMode ?? this.tonemapMode,
      blackLevel: blackLevel ?? this.blackLevel,
      isRaw: isRaw ?? this.isRaw,
      colorSpace: colorSpace ?? this.colorSpace,
      dpcThreshold: dpcThreshold ?? this.dpcThreshold,
      gicThreshold: gicThreshold ?? this.gicThreshold,
      lensShadingR: lensShadingR ?? this.lensShadingR,
      lensShadingG: lensShadingG ?? this.lensShadingG,
      lensShadingB: lensShadingB ?? this.lensShadingB,
      localTonemapStrength: localTonemapStrength ?? this.localTonemapStrength,
      monoContrastFilter: monoContrastFilter ?? this.monoContrastFilter,
      flareAnamorphicStreak:
          flareAnamorphicStreak ?? this.flareAnamorphicStreak,
      flareStreakTint: flareStreakTint ?? this.flareStreakTint,
      flareGhostIntensity: flareGhostIntensity ?? this.flareGhostIntensity,
      spectralDispersionAmount:
          spectralDispersionAmount ?? this.spectralDispersionAmount,
      apertureBlades: apertureBlades ?? this.apertureBlades,
      lensDistortionK2: lensDistortionK2 ?? this.lensDistortionK2,
      desqueezeRatio: desqueezeRatio ?? this.desqueezeRatio,
      framingMask: framingMask ?? this.framingMask,
      framingMaskMode: framingMaskMode ?? this.framingMaskMode,
      darkroomToner: darkroomToner ?? this.darkroomToner,
      tonerIntensity: tonerIntensity ?? this.tonerIntensity,
      tonerBalance: tonerBalance ?? this.tonerBalance,
      hdGamma: hdGamma ?? this.hdGamma,
      hdToe: hdToe ?? this.hdToe,
      hdShoulder: hdShoulder ?? this.hdShoulder,
      crossProcessMode: crossProcessMode ?? this.crossProcessMode,
      solarizationMode: solarizationMode ?? this.solarizationMode,
      solarizationIntensity:
          solarizationIntensity ?? this.solarizationIntensity,
      solarizationThreshold:
          solarizationThreshold ?? this.solarizationThreshold,
      bleachBypassMode: bleachBypassMode ?? this.bleachBypassMode,
      bleachBypassIntensity:
          bleachBypassIntensity ?? this.bleachBypassIntensity,
      infraredMode: infraredMode ?? this.infraredMode,
      infraredIntensity: infraredIntensity ?? this.infraredIntensity,
      hslHueRed: hslHueRed ?? this.hslHueRed,
      hslHueOrange: hslHueOrange ?? this.hslHueOrange,
      hslHueYellow: hslHueYellow ?? this.hslHueYellow,
      hslHueGreen: hslHueGreen ?? this.hslHueGreen,
      hslHueAqua: hslHueAqua ?? this.hslHueAqua,
      hslHueBlue: hslHueBlue ?? this.hslHueBlue,
      hslHuePurple: hslHuePurple ?? this.hslHuePurple,
      hslHueMagenta: hslHueMagenta ?? this.hslHueMagenta,
      filmFormatGauge: filmFormatGauge ?? this.filmFormatGauge,
      captureSharpening: captureSharpening ?? this.captureSharpening,
      dirCouplerStrength: dirCouplerStrength ?? this.dirCouplerStrength,
      negativeScanInversion:
          negativeScanInversion ?? this.negativeScanInversion,
      horizonRollDeg: horizonRollDeg ?? this.horizonRollDeg,
      keystonePitch: keystonePitch ?? this.keystonePitch,
      keystoneYaw: keystoneYaw ?? this.keystoneYaw,
      defaultExposureEv: defaultExposureEv ?? this.defaultExposureEv,
      awbShiftKelvin: awbShiftKelvin ?? this.awbShiftKelvin,
      awbShiftTint: awbShiftTint ?? this.awbShiftTint,
      defringeAmount: defringeAmount ?? this.defringeAmount,
      moireSuppression: moireSuppression ?? this.moireSuppression,
      diffusionAmount: diffusionAmount ?? this.diffusionAmount,
      dehazeAmount: dehazeAmount ?? this.dehazeAmount,
      hdrHeadroom: hdrHeadroom ?? this.hdrHeadroom,
      lensCorrection: lensCorrection ?? this.lensCorrection,
      stockIntensity: stockIntensity ?? this.stockIntensity,
      colorBalanceThreeWay: colorBalanceThreeWay ?? this.colorBalanceThreeWay,
      colorSlices: colorSlices ?? this.colorSlices,
      spotHeals: spotHeals ?? this.spotHeals,
      localLayers: localLayers ?? this.localLayers,
      opticalMistProfile: opticalMistProfile ?? this.opticalMistProfile,
      opticalMistStrength: opticalMistStrength ?? this.opticalMistStrength,
      opticalMistScale: opticalMistScale ?? this.opticalMistScale,
      opticalMistWarmth: opticalMistWarmth ?? this.opticalMistWarmth,
      spectralGlassFilter: spectralGlassFilter ?? this.spectralGlassFilter,
      spectralCustomFilter: clearSpectralCustomFilter
          ? null
          : (spectralCustomFilter ?? this.spectralCustomFilter),
      negativeScanConfig: clearNegativeScanConfig
          ? null
          : (negativeScanConfig ?? this.negativeScanConfig),
      dirCouplerMode: dirCouplerMode ?? this.dirCouplerMode,
      spectralEmulsionMode: spectralEmulsionMode ?? this.spectralEmulsionMode,
      spectralEnlargerConfig: clearSpectralEnlargerConfig
          ? null
          : (spectralEnlargerConfig ?? this.spectralEnlargerConfig),
      halationBounces: halationBounces ?? this.halationBounces,
      halationEnergyConserving:
          halationEnergyConserving ?? this.halationEnergyConserving,
      halationHighlightBoost:
          halationHighlightBoost ?? this.halationHighlightBoost,
      colorCurves: clearColorCurves ? null : (colorCurves ?? this.colorCurves),
      gamutWarningSpace: gamutWarningSpace ?? this.gamutWarningSpace,
      channelIsolationMode: channelIsolationMode ?? this.channelIsolationMode,
      dehazeMode: dehazeMode ?? this.dehazeMode,
      graduatedNd: clearGraduatedNd ? null : (graduatedNd ?? this.graduatedNd),
      localContrastMode: localContrastMode ?? this.localContrastMode,
      localLaplacianConfig: clearLocalLaplacianConfig
          ? null
          : (localLaplacianConfig ?? this.localLaplacianConfig),
      highlightReconstruct: highlightReconstruct ?? this.highlightReconstruct,
    );
  }

  static double _seedEffectIntensity({
    required bool isNone,
    required double currentIntensity,
    required double defaultIntensity,
  }) =>
      isNone
          ? 0.0
          : (currentIntensity > 0.0 ? currentIntensity : defaultIntensity);

  /// Returns a copy of this [FilmRecipe] with the chemical toner updated.
  ///
  /// Selecting a non-neutral toner when `tonerIntensity <= 0.0` automatically seeds
  /// [AppConstants.defaultTonerIntensity] (`0.80`) so the toner is immediately visible;
  /// selecting [ChemicalTonerType.none] resets `tonerIntensity` to `0.0`.
  FilmRecipe withChemicalToner(ChemicalTonerType toner) => copyWith(
        darkroomToner: toner.toRust(),
        tonerIntensity: _seedEffectIntensity(
          isNone: toner == ChemicalTonerType.none,
          currentIntensity: tonerIntensity,
          defaultIntensity: AppConstants.defaultTonerIntensity,
        ),
      );

  /// Returns a copy of this [FilmRecipe] with the chemical toner intensity updated.
  FilmRecipe withTonerIntensity(double intensity) =>
      copyWith(tonerIntensity: intensity);

  /// Returns a copy of this [FilmRecipe] with the chemical toner split balance updated.
  FilmRecipe withTonerBalance(double balance) =>
      copyWith(tonerBalance: balance);

  /// Returns a copy of this [FilmRecipe] with the Hurter-Driffield gamma updated.
  FilmRecipe withHdGamma(double gamma) => copyWith(hdGamma: gamma);

  /// Returns a copy of this [FilmRecipe] with the Hurter-Driffield toe softness updated.
  FilmRecipe withHdToe(double toe) => copyWith(hdToe: toe);

  /// Returns a copy of this [FilmRecipe] with the Hurter-Driffield shoulder rolloff updated.
  FilmRecipe withHdShoulder(double shoulder) => copyWith(hdShoulder: shoulder);

  /// Returns a copy of this [FilmRecipe] with the cross-process mode updated.
  FilmRecipe withCrossProcessMode(CrossProcessMode mode) =>
      copyWith(crossProcessMode: mode.toRust());

  /// Returns a copy of this [FilmRecipe] with the solarization mode updated.
  ///
  /// Selecting a non-none mode when `solarizationIntensity <= 0.0` automatically seeds
  /// [AppConstants.defaultSolarizationIntensity] (`0.50`) so Sabattier reversal is immediately visible;
  /// selecting [SolarizationMode.none] resets `solarizationIntensity` to `0.0`.
  FilmRecipe withSolarizationMode(SolarizationMode mode) => copyWith(
        solarizationMode: mode.toRust(),
        solarizationIntensity: _seedEffectIntensity(
          isNone: mode == SolarizationMode.none,
          currentIntensity: solarizationIntensity,
          defaultIntensity: AppConstants.defaultSolarizationIntensity,
        ),
      );

  /// Returns a copy of this [FilmRecipe] with the solarization intensity updated.
  FilmRecipe withSolarizationIntensity(double intensity) =>
      copyWith(solarizationIntensity: intensity);

  /// Returns a copy of this [FilmRecipe] with the solarization threshold updated.
  FilmRecipe withSolarizationThreshold(double threshold) =>
      copyWith(solarizationThreshold: threshold);

  /// Effective silver retention amount `beta` in `[0.0, 1.0]` combining
  /// [typedBleachBypassMode] and [bleachBypassIntensity], matching the Rust &
  /// WGSL kernels (`(mode.default_beta() * intensity).clamp(0.0, 1.0)`).
  double get effectiveBleachBypassBeta =>
      (typedBleachBypassMode.defaultBeta * bleachBypassIntensity)
          .clamp(0.0, 1.0);

  /// Returns a copy of this [FilmRecipe] with the bleach bypass mode updated.
  ///
  /// Seeds `bleachBypassIntensity` to [AppConstants.defaultBleachBypassIntensity]
  /// (`1.00`) when `bleachBypassIntensity <= 0.0` so `effective_beta` equals
  /// [BleachBypassMode.defaultBeta] instead of squaring it, and resets
  /// `bleachBypassIntensity` to `0.0` when [BleachBypassMode.none] is selected.
  FilmRecipe withBleachBypassMode(BleachBypassMode mode) => copyWith(
        bleachBypassMode: mode.toRust(),
        bleachBypassIntensity: _seedEffectIntensity(
          isNone: mode == BleachBypassMode.none,
          currentIntensity: bleachBypassIntensity,
          defaultIntensity: AppConstants.defaultBleachBypassIntensity,
        ),
      );

  /// Returns a copy of this [FilmRecipe] with continuous silver retention [beta]
  /// in `[0.0, 1.0]`. Values at or below [AppConstants.bleachBypassZeroEpsilon]
  /// disable bleach bypass; positive values store `(full100, beta)` so the
  /// slider readout equals actual engine retention.
  FilmRecipe withBleachBypassAmount(double beta) {
    final clamped = beta.clamp(0.0, 1.0);
    if (clamped <= AppConstants.bleachBypassZeroEpsilon) {
      return copyWith(
        bleachBypassMode: BleachBypassMode.none.toRust(),
        bleachBypassIntensity: 0.0,
      );
    }
    return copyWith(
      bleachBypassMode: BleachBypassMode.full100.toRust(),
      bleachBypassIntensity: clamped,
    );
  }

  /// Returns a copy of this [FilmRecipe] with viewfinder monitoring overlays
  /// (`zebra`, `falseColor`, `waveform`, `peakingSensitivity`) disabled for
  /// clean reference thumbnails and concept guide previews.
  FilmRecipe withoutMonitoringOverlays() => copyWith(
        zebraStripesEnabled: false,
        falseColorEnabled: false,
        waveformEnabled: false,
        peakingSensitivity: 0.0,
      );

  /// Returns a copy of this [FilmRecipe] with the bleach bypass intensity updated.
  FilmRecipe withBleachBypassIntensity(double intensity) =>
      copyWith(bleachBypassIntensity: intensity);

  /// Returns a copy of this [FilmRecipe] with the infrared mode updated.
  ///
  /// Selecting a non-none mode when `infraredIntensity <= 0.0` automatically seeds
  /// [AppConstants.defaultInfraredIntensity] (`1.00`) so the infrared emulsion is immediately visible;
  /// selecting [InfraredMode.none] resets `infraredIntensity` to `0.0`.
  FilmRecipe withInfraredMode(InfraredMode mode) => copyWith(
        infraredMode: mode.toRust(),
        infraredIntensity: _seedEffectIntensity(
          isNone: mode == InfraredMode.none,
          currentIntensity: infraredIntensity,
          defaultIntensity: AppConstants.defaultInfraredIntensity,
        ),
      );

  /// Returns a copy of this [FilmRecipe] with the infrared intensity updated.
  FilmRecipe withInfraredIntensity(double intensity) =>
      copyWith(infraredIntensity: intensity);

  /// Extracts a reusable Film Simulation recipe in Rust (`extractFilmSimRecipe`)
  /// preserving creative emulsion, curves, chemistry, HSL, split-toning, grain,
  /// noise reduction, optical character, and Film Sim WB/EV offsets while
  /// resetting shot-specific RAW recovery, sensor calibration, perspective, and
  /// monitoring overlays.
  FilmRecipe extractFilmSim({FilmRecipe? defaultNeutral}) =>
      rust_ssot_recipe.extractFilmSimRecipe(recipe: this);

  /// Applies this Film Simulation onto [rawState] in Rust
  /// (`applyFilmSimPreservingRawDevelop`), adopting all creative emulsion/look
  /// parameters and noise reduction from `this` while preserving [rawState]'s
  /// explicit per-shot exposure, white balance, dynamic range recovery, and
  /// sensor calibration.
  FilmRecipe applyFilmSimPreservingRawDevelop(FilmRecipe rawState) =>
      rust_ssot_recipe.applyFilmSimPreservingRawDevelop(
        filmSim: this,
        rawState: rawState,
      );
}
