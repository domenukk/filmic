import 'dart:typed_data';

import '../../rust/recipe.dart';
import 'camera_enums.dart';

/// Strongly-typed immutable copy and domain-accessor extensions on the Rust-generated [FilmRecipe].
extension FilmRecipeCopyAndTypedAccessX on FilmRecipe {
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
      TonemapCurveMode.fromId(tonemapMode);

  SensorLogMode get typedLogMode => SensorLogMode.fromId(logMode);

  OutputColorSpace get typedColorSpace =>
      OutputColorSpace.fromRustKey(colorSpace);

  FocusPeakingColor get typedPeakingColor =>
      FocusPeakingColor.fromId(peakingColor);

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
    String? filmStock,
    Float32List? colorMatrix,
    String? name,
    String? author,
    String? description,
    double? peakingSensitivity,
    int? peakingColor,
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
    int? logMode,
    int? tonemapMode,
    double? blackLevel,
    int? isRaw,
    String? colorSpace,
    double? dpcThreshold,
    double? gicThreshold,
    double? lensShadingR,
    double? lensShadingG,
    double? lensShadingB,
    double? localTonemapStrength,
    MonoContrastFilter? monoContrastFilter,
  }) {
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
      filmStock: filmStock ?? this.filmStock,
      colorMatrix: colorMatrix ?? this.colorMatrix,
      name: name ?? this.name,
      author: author ?? this.author,
      description: description ?? this.description,
      peakingSensitivity: peakingSensitivity ?? this.peakingSensitivity,
      peakingColor: peakingColor ?? this.peakingColor,
      zebraStripesEnabled: zebraStripesEnabled ?? this.zebraStripesEnabled,
      falseColorEnabled: falseColorEnabled ?? this.falseColorEnabled,
      waveformEnabled: waveformEnabled ?? this.waveformEnabled,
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
    );
  }
}
