import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../../rust/color_science/diffusion_psf.dart';
import '../../rust/color_science/spectral_filter.dart';
import '../../rust/lib.dart';
import '../../rust/recipe.dart';
import '../../rust/video_pipeline/keyframes.dart' show KeyframeEasing;
import '../constants/s79_grading_constants.dart';
import '../constants/string_constants.dart';
import '../theme/filmic_colors.dart';
import 'recipe_extensions.dart';

export '../../rust/color_science/darkroom_chemistry.dart';
export '../../rust/color_science/darkroom_chemistry/neg_scan.dart';
export '../../rust/color_science/spectral_emulsion.dart';
export '../../rust/color_science/spectral_emulsion/profiles.dart';
export '../../rust/recipe/color_curves.dart';
export '../../rust/recipe/optics_and_emulsion.dart';

/// Builds an FRB [F32Array3] from 3 channel values.
F32Array3 makeF32Array3(double r, double g, double b) =>
    F32Array3(Float32List.fromList(<double>[r, g, b]));

/// Builds an FRB [F32Array8] from 8 knot values (padded with `1.0` if shorter).
F32Array8 makeF32Array8(List<double> values) {
  final out = Float32List(S79GradingBounds.chromaCurveBandCount);
  for (var i = 0; i < S79GradingBounds.chromaCurveBandCount; i++) {
    out[i] =
        i < values.length ? values[i] : S79GradingBounds.chromaCurveNeutralMult;
  }
  return F32Array8(out);
}

/// User-facing selector combining `Off` with all 4 brand-free physical [OpticalMistProfile]s.
enum OpticalMistChoice {
  off(
    code: 'off',
    label: S79GradingStrings.opticalMistOffLabel,
    rustProfile: null,
  ),
  softMicro(
    code: 'soft_micro',
    label: S79GradingStrings.opticalMistSoftMicroLabel,
    rustProfile: OpticalMistProfile.softMicro,
  ),
  warmHalo(
    code: 'warm_halo',
    label: S79GradingStrings.opticalMistWarmHaloLabel,
    rustProfile: OpticalMistProfile.warmHalo,
  ),
  classicMist(
    code: 'classic_mist',
    label: S79GradingStrings.opticalMistClassicMistLabel,
    rustProfile: OpticalMistProfile.classicMist,
  ),
  atmosphericBloom(
    code: 'atmospheric_bloom',
    label: S79GradingStrings.opticalMistAtmosphericBloomLabel,
    rustProfile: OpticalMistProfile.atmosphericBloom,
  );

  const OpticalMistChoice({
    required this.code,
    required this.label,
    required this.rustProfile,
  });

  final String code;
  final String label;
  final OpticalMistProfile? rustProfile;

  static OpticalMistChoice fromRecipe(FilmRecipe recipe) {
    if (!recipe.opticalMistStrength.isFinite ||
        recipe.opticalMistStrength <=
            S79GradingBounds.opticalMistActiveEpsilon) {
      return OpticalMistChoice.off;
    }
    return switch (recipe.opticalMistProfile) {
      OpticalMistProfile.softMicro => OpticalMistChoice.softMicro,
      OpticalMistProfile.warmHalo => OpticalMistChoice.warmHalo,
      OpticalMistProfile.classicMist => OpticalMistChoice.classicMist,
      OpticalMistProfile.atmosphericBloom => OpticalMistChoice.atmosphericBloom,
    };
  }
}

/// Brand-free optical glass tint presets for [GraduatedNdRecipe].
enum GraduatedNdTintPreset {
  neutral(
    code: 'neutral',
    label: S79GradingStrings.gradNdTintNeutralLabel,
    r: 0.0,
    g: 0.0,
    b: 0.0,
    dotColor: null,
  ),
  warm(
    code: 'warm',
    label: S79GradingStrings.gradNdTintWarmLabel,
    r: 0.85,
    g: 0.62,
    b: 0.36,
    dotColor: Color(0xFFD89F5C),
  ),
  cool(
    code: 'cool',
    label: S79GradingStrings.gradNdTintCoolLabel,
    r: 0.38,
    g: 0.64,
    b: 0.90,
    dotColor: Color(0xFF61A3E6),
  ),
  amber(
    code: 'amber',
    label: S79GradingStrings.gradNdTintAmberLabel,
    r: 0.92,
    g: 0.56,
    b: 0.18,
    dotColor: Color(0xFFEB8F2E),
  ),
  rose(
    code: 'rose',
    label: S79GradingStrings.gradNdTintRoseLabel,
    r: 0.86,
    g: 0.44,
    b: 0.58,
    dotColor: Color(0xFFDB7094),
  );

  const GraduatedNdTintPreset({
    required this.code,
    required this.label,
    required this.r,
    required this.g,
    required this.b,
    required this.dotColor,
  });

  final String code;
  final String label;
  final double r;
  final double g;
  final double b;
  final Color? dotColor;

  F32Array3 toTintRgb() => makeF32Array3(r, g, b);

  static const double _matchEpsilon = 0.06;

  static GraduatedNdTintPreset matchTintRgb(F32Array3 rgb) {
    for (final preset in values) {
      if ((rgb[0] - preset.r).abs() <= _matchEpsilon &&
          (rgb[1] - preset.g).abs() <= _matchEpsilon &&
          (rgb[2] - preset.b).abs() <= _matchEpsilon) {
        return preset;
      }
    }
    return GraduatedNdTintPreset.neutral;
  }
}

/// Active channel target for the freeform multi-point spline tone curve editor.
enum FreeformCurveChannel {
  master(
    code: 'master',
    label: S79GradingStrings.curveChannelMasterLabel,
    strokeColor: FilmicColors.silverHalidePrimary,
  ),
  red(
    code: 'red',
    label: S79GradingStrings.curveChannelRedLabel,
    strokeColor: FilmicColors.scopeRedChannel,
  ),
  green(
    code: 'green',
    label: S79GradingStrings.curveChannelGreenLabel,
    strokeColor: FilmicColors.scopeGreenChannel,
  ),
  blue(
    code: 'blue',
    label: S79GradingStrings.curveChannelBlueLabel,
    strokeColor: FilmicColors.scopeBlueChannel,
  );

  const FreeformCurveChannel({
    required this.code,
    required this.label,
    required this.strokeColor,
  });

  final String code;
  final String label;
  final Color strokeColor;
}

/// Sub-tab selector between `Chroma by Luma` (`C/Y`) and `Chroma by Sat` (`C/C`).
enum ChromaCurveMode {
  byLuma(
    code: 'cy',
    label: S79GradingStrings.chromaByLumaLabel,
    bandLabels: S79GradingStrings.chromaByLumaBandLabels,
  ),
  bySat(
    code: 'cc',
    label: S79GradingStrings.chromaBySatLabel,
    bandLabels: S79GradingStrings.chromaBySatBandLabels,
  );

  const ChromaCurveMode({
    required this.code,
    required this.label,
    required this.bandLabels,
  });

  final String code;
  final String label;
  final List<String> bandLabels;
}

extension DehazeModePresentationX on DehazeMode {
  String get shortLabel => switch (this) {
        DehazeMode.localContrast => S79GradingStrings.dehazeModeStandardLabel,
        DehazeMode.darkChannelGuided => S79GradingStrings.dehazeModeGuidedLabel,
      };
}

extension LocalContrastModePresentationX on LocalContrastMode {
  String get shortLabel => switch (this) {
        LocalContrastMode.edgeAwarePyramid =>
          S79GradingStrings.localContrastBalancedLabel,
        LocalContrastMode.fastLocalLaplacian =>
          S79GradingStrings.localContrastLocalDetailLabel,
      };
}

extension DirCouplerModePresentationX on DirCouplerMode {
  String get shortLabel => switch (this) {
        DirCouplerMode.edgeOnly => S79GradingStrings.dirCouplerEdgeOnlyLabel,
        DirCouplerMode.fullDensityNeutralPreserving =>
          S79GradingStrings.dirCouplerFullDensityLabel,
        DirCouplerMode.asymmetricHighExposure =>
          S79GradingStrings.dirCouplerHighlightLabel,
        DirCouplerMode.positiveSlideComplement =>
          S79GradingStrings.dirCouplerSlideLabel,
      };
}

extension HalationResponseModePresentationX on HalationResponseMode {
  String get shortLabel => switch (this) {
        HalationResponseMode.additive =>
          S79GradingStrings.halationAdditiveLabel,
        HalationResponseMode.energyConserving =>
          S79GradingStrings.halationBalancedLabel,
      };
}

extension SpectralEmulsionModePresentationX on SpectralEmulsionMode {
  String get shortLabel => switch (this) {
        SpectralEmulsionMode.standard =>
          S79GradingStrings.emulsionStandardLabel,
        SpectralEmulsionMode.analyticalPrintCascade =>
          S79GradingStrings.emulsionPrintEnlargerLabel,
        SpectralEmulsionMode.spectral41BandCascade =>
          S79GradingStrings.emulsionSpectralPrintLabel,
      };
}

extension SpectralGlassFilterPresentationX on SpectralGlassFilter {
  String get shortLabel => switch (this) {
        SpectralGlassFilter.none => S79GradingStrings.glassFilterOffLabel,
        SpectralGlassFilter.wratten8Yellow =>
          S79GradingStrings.glassFilterYellowLabel,
        SpectralGlassFilter.wratten21Orange =>
          S79GradingStrings.glassFilterOrangeLabel,
        SpectralGlassFilter.wratten25Red =>
          S79GradingStrings.glassFilterRedLabel,
        SpectralGlassFilter.wratten11Green =>
          S79GradingStrings.glassFilterGreenLabel,
        SpectralGlassFilter.orthochromatic580 =>
          S79GradingStrings.glassFilterOrtho580Label,
        SpectralGlassFilter.wratten47Blue =>
          S79GradingStrings.glassFilterDeepBlueLabel,
        SpectralGlassFilter.didymiumSodiumNotch =>
          S79GradingStrings.glassFilterSodium589Label,
        SpectralGlassFilter.orthochromatic550 =>
          S79GradingStrings.glassFilterOrtho550Label,
        SpectralGlassFilter.yellowGreenFoliage =>
          S79GradingStrings.glassFilterYellowGreenLabel,
      };

  Color? get activeDotColor => switch (this) {
        SpectralGlassFilter.none => null,
        SpectralGlassFilter.wratten8Yellow => const Color(0xFFE7C94A),
        SpectralGlassFilter.wratten21Orange => const Color(0xFFE88635),
        SpectralGlassFilter.wratten25Red => const Color(0xFFD94A4A),
        SpectralGlassFilter.wratten11Green => const Color(0xFF56B86D),
        SpectralGlassFilter.orthochromatic580 => const Color(0xFF4CAEC8),
        SpectralGlassFilter.wratten47Blue => const Color(0xFF487AD9),
        SpectralGlassFilter.didymiumSodiumNotch => const Color(0xFFA77BD8),
        SpectralGlassFilter.orthochromatic550 => const Color(0xFF4FB8A0),
        SpectralGlassFilter.yellowGreenFoliage => const Color(0xFF9AC94B),
      };
}

extension SpectralFilterShapePresentationX on SpectralFilterShape {
  String get shortLabel => switch (this) {
        SpectralFilterShape.bandpass =>
          S79GradingStrings.customFilterBandpassLabel,
        SpectralFilterShape.shortpass =>
          S79GradingStrings.customFilterShortpassLabel,
        SpectralFilterShape.longpass =>
          S79GradingStrings.customFilterLongpassLabel,
        SpectralFilterShape.notch => S79GradingStrings.customFilterNotchLabel,
      };
}

extension GamutWarningSpacePresentationX on GamutWarningSpace {
  String get shortLabel => switch (this) {
        GamutWarningSpace.off => S79GradingStrings.monitoringOffLabel,
        GamutWarningSpace.rec709 => S79GradingStrings.gamutSrgbLabel,
        GamutWarningSpace.displayP3 => S79GradingStrings.gamutDisplayP3Label,
        GamutWarningSpace.rec2020 => S79GradingStrings.gamutRec2020Label,
        GamutWarningSpace.spectralLocus => S79GradingStrings.gamutSpectralLabel,
      };

  bool get isActive => this != GamutWarningSpace.off;
}

extension ChannelIsolationModePresentationX on ChannelIsolationMode {
  String get shortLabel => switch (this) {
        ChannelIsolationMode.off => S79GradingStrings.monitoringOffLabel,
        ChannelIsolationMode.red => S79GradingStrings.channelRedLabel,
        ChannelIsolationMode.green => S79GradingStrings.channelGreenLabel,
        ChannelIsolationMode.blue => S79GradingStrings.channelBlueLabel,
        ChannelIsolationMode.luminance => S79GradingStrings.channelLumaLabel,
      };

  bool get isActive => this != ChannelIsolationMode.off;
}

extension KeyframeEasingPresentationX on KeyframeEasing {
  String get shortLabel => switch (this) {
        KeyframeEasing.linear => S79GradingStrings.easingLinearLabel,
        KeyframeEasing.step => S79GradingStrings.easingStepLabel,
        KeyframeEasing.easeIn => S79GradingStrings.easingEaseInLabel,
        KeyframeEasing.easeOut => S79GradingStrings.easingEaseOutLabel,
        KeyframeEasing.smoothstep => S79GradingStrings.easingSmoothLabel,
      };

  /// Exact PascalCase wire name matching Rust `serde` serialization of `KeyframeEasing`.
  String get rustWireName => switch (this) {
        KeyframeEasing.linear => 'Linear',
        KeyframeEasing.step => 'Step',
        KeyframeEasing.easeIn => 'EaseIn',
        KeyframeEasing.easeOut => 'EaseOut',
        KeyframeEasing.smoothstep => 'Smoothstep',
      };

  static KeyframeEasing tryFromWireName(
    Object? raw, {
    KeyframeEasing fallback = KeyframeEasing.smoothstep,
  }) {
    if (raw is! String) {
      return fallback;
    }
    return switch (raw.trim().toLowerCase()) {
      'linear' => KeyframeEasing.linear,
      'step' => KeyframeEasing.step,
      'easein' || 'ease_in' || 'ease-in' => KeyframeEasing.easeIn,
      'easeout' || 'ease_out' || 'ease-out' => KeyframeEasing.easeOut,
      'smoothstep' || 'smooth' => KeyframeEasing.smoothstep,
      _ => fallback,
    };
  }
}

extension GraduatedNdRecipeCopyX on GraduatedNdRecipe {
  static GraduatedNdRecipe neutralDefault() => GraduatedNdRecipe(
        densityStops: 0.0,
        anchorX: S79GradingBounds.defaultGradNdAnchor,
        anchorY: S79GradingBounds.defaultGradNdAnchor,
        angleDeg: 0.0,
        softness: S79GradingBounds.defaultGradNdSoftness,
        tintRgb: GraduatedNdTintPreset.neutral.toTintRgb(),
      );

  bool get isActive =>
      densityStops.isFinite &&
      densityStops > S79GradingBounds.gradNdActiveEpsilon;

  GraduatedNdRecipe copyWith({
    double? densityStops,
    double? anchorX,
    double? anchorY,
    double? angleDeg,
    double? softness,
    F32Array3? tintRgb,
  }) =>
      GraduatedNdRecipe(
        densityStops: densityStops ?? this.densityStops,
        anchorX: anchorX ?? this.anchorX,
        anchorY: anchorY ?? this.anchorY,
        angleDeg: angleDeg ?? this.angleDeg,
        softness: softness ?? this.softness,
        tintRgb: tintRgb ?? this.tintRgb,
      );
}

extension LocalLaplacianConfigCopyX on LocalLaplacianConfig {
  static const LocalLaplacianConfig defaultConfig = LocalLaplacianConfig(
    detailFine: 0.0,
    detailMedium: 0.0,
    detailCoarse: 0.0,
    edgeSigma: S79GradingBounds.llapDefaultEdgeSigma,
    shadowLift: 0.0,
    highlightPull: 0.0,
  );

  LocalLaplacianConfig copyWith({
    double? detailFine,
    double? detailMedium,
    double? detailCoarse,
    double? edgeSigma,
    double? shadowLift,
    double? highlightPull,
  }) =>
      LocalLaplacianConfig(
        detailFine: detailFine ?? this.detailFine,
        detailMedium: detailMedium ?? this.detailMedium,
        detailCoarse: detailCoarse ?? this.detailCoarse,
        edgeSigma: edgeSigma ?? this.edgeSigma,
        shadowLift: shadowLift ?? this.shadowLift,
        highlightPull: highlightPull ?? this.highlightPull,
      );
}

extension SpectralCustomFilterCopyX on SpectralCustomFilter {
  static const SpectralCustomFilter defaultActive = SpectralCustomFilter(
    shape: SpectralFilterShape.notch,
    loNm: S79GradingBounds.spectralDefaultLoNm,
    hiNm: S79GradingBounds.spectralDefaultHiNm,
    loRollNm: S79GradingBounds.spectralDefaultRollNm,
    hiRollNm: S79GradingBounds.spectralDefaultRollNm,
    floor: S79GradingBounds.spectralDefaultFloor,
    strength: S79GradingBounds.spectralDefaultActiveStrength,
    compensateExposure: true,
  );

  SpectralCustomFilter copyWith({
    SpectralFilterShape? shape,
    double? loNm,
    double? hiNm,
    double? loRollNm,
    double? hiRollNm,
    double? floor,
    double? strength,
    bool? compensateExposure,
  }) =>
      SpectralCustomFilter(
        shape: shape ?? this.shape,
        loNm: loNm ?? this.loNm,
        hiNm: hiNm ?? this.hiNm,
        loRollNm: loRollNm ?? this.loRollNm,
        hiRollNm: hiRollNm ?? this.hiRollNm,
        floor: floor ?? this.floor,
        strength: strength ?? this.strength,
        compensateExposure: compensateExposure ?? this.compensateExposure,
      );
}

extension SpectralEnlargerConfigCopyX on SpectralEnlargerConfig {
  static const SpectralEnlargerConfig defaultConfig = SpectralEnlargerConfig(
    filterC: 0.0,
    filterM: 0.0,
    filterY: 0.0,
    preflashEv: S79GradingBounds.enlargerMinPreflashEv,
    printExposureEv: 0.0,
    developerExhaustion: S79GradingBounds.enlargerDefaultExhaustion,
    negativeProfile: NegativeEmulsionProfile.balancedColorNeg,
    printPaper: PrintPaperProfile.standardPrint,
    paperContrast: 1.0,
    printGlare: 0.0,
  );

  SpectralEnlargerConfig copyWith({
    double? filterC,
    double? filterM,
    double? filterY,
    double? preflashEv,
    double? printExposureEv,
    double? developerExhaustion,
    NegativeEmulsionProfile? negativeProfile,
    PrintPaperProfile? printPaper,
    double? paperContrast,
    double? printGlare,
  }) =>
      SpectralEnlargerConfig(
        filterC: filterC ?? this.filterC,
        filterM: filterM ?? this.filterM,
        filterY: filterY ?? this.filterY,
        preflashEv: preflashEv ?? this.preflashEv,
        printExposureEv: printExposureEv ?? this.printExposureEv,
        developerExhaustion: developerExhaustion ?? this.developerExhaustion,
        negativeProfile: negativeProfile ?? this.negativeProfile,
        printPaper: printPaper ?? this.printPaper,
        paperContrast: paperContrast ?? this.paperContrast,
        printGlare: printGlare ?? this.printGlare,
      );
}

extension NegativeScanConfigCopyX on NegativeScanConfig {
  static NegativeScanConfig defaultC41({bool enabled = true}) =>
      NegativeScanConfig(
        enabled: enabled,
        dminRgb: makeF32Array3(
          S79GradingBounds.negDefaultBaseR,
          S79GradingBounds.negDefaultBaseG,
          S79GradingBounds.negDefaultBaseB,
        ),
        densityOffset: 0.0,
        dMax: S79GradingBounds.negDefaultDMax,
        paperGamma: S79GradingBounds.negDefaultGamma,
        printExposure: S79GradingBounds.negDefaultPrintExposure,
        paperToe: S79GradingBounds.negDefaultToe,
        paperShoulder: S79GradingBounds.negDefaultShoulder,
      );

  /// Linear enlarger print gain expressed in photographic EV (`log2(printExposure)`).
  double get printEv {
    if (!printExposure.isFinite || printExposure <= 1e-4) {
      return S79GradingBounds.negMinPrintEv;
    }
    return (math.log(printExposure) / math.ln2).clamp(
      S79GradingBounds.negMinPrintEv,
      S79GradingBounds.negMaxPrintEv,
    );
  }

  NegativeScanConfig withPrintEv(double ev) => copyWith(
        printExposure: math
            .pow(
              2.0,
              ev.clamp(
                S79GradingBounds.negMinPrintEv,
                S79GradingBounds.negMaxPrintEv,
              ),
            )
            .toDouble(),
      );

  NegativeScanConfig copyWith({
    bool? enabled,
    F32Array3? dminRgb,
    double? densityOffset,
    double? dMax,
    double? paperGamma,
    double? printExposure,
    double? paperToe,
    double? paperShoulder,
  }) =>
      NegativeScanConfig(
        enabled: enabled ?? this.enabled,
        dminRgb: dminRgb ?? this.dminRgb,
        densityOffset: densityOffset ?? this.densityOffset,
        dMax: dMax ?? this.dMax,
        paperGamma: paperGamma ?? this.paperGamma,
        printExposure: printExposure ?? this.printExposure,
        paperToe: paperToe ?? this.paperToe,
        paperShoulder: paperShoulder ?? this.paperShoulder,
      );
}

extension ColorCurvesConfigCopyX on ColorCurvesConfig {
  static const ColorCurvesConfig empty = ColorCurvesConfig(
    guidedOklabChromaSmooth: 0.0,
  );

  static const FreeformSplineCurve identitySpline = FreeformSplineCurve(
    points: <SplineControlPoint>[
      SplineControlPoint(x: 0.0, y: 0.0),
      SplineControlPoint(x: 1.0, y: 1.0),
    ],
  );

  static List<double> neutralChromaBands() => List<double>.filled(
        S79GradingBounds.chromaCurveBandCount,
        S79GradingBounds.chromaCurveNeutralMult,
      );

  FreeformSplineCurve effectiveSplineFor(FreeformCurveChannel channel) {
    final raw = switch (channel) {
      FreeformCurveChannel.master => masterLuma,
      FreeformCurveChannel.red => red,
      FreeformCurveChannel.green => green,
      FreeformCurveChannel.blue => blue,
    };
    if (raw == null || raw.points.length < 2) {
      return identitySpline;
    }
    return raw;
  }

  ColorCurvesConfig withSplineFor(
    FreeformCurveChannel channel,
    FreeformSplineCurve? spline,
  ) =>
      switch (channel) {
        FreeformCurveChannel.master => copyWith(
            masterLuma: spline,
            clearMasterLuma: spline == null,
          ),
        FreeformCurveChannel.red => copyWith(
            red: spline,
            clearRed: spline == null,
          ),
        FreeformCurveChannel.green => copyWith(
            green: spline,
            clearGreen: spline == null,
          ),
        FreeformCurveChannel.blue => copyWith(
            blue: spline,
            clearBlue: spline == null,
          ),
      };

  List<double> effectiveChromaBands(ChromaCurveMode mode) {
    final arr = switch (mode) {
      ChromaCurveMode.byLuma => chromaByLuma,
      ChromaCurveMode.bySat => chromaByChroma,
    };
    if (arr == null) {
      return neutralChromaBands();
    }
    return List<double>.generate(
      S79GradingBounds.chromaCurveBandCount,
      (i) => arr[i],
    );
  }

  ColorCurvesConfig withChromaBand(
    ChromaCurveMode mode,
    int bandIndex,
    double multiplier,
  ) {
    final bands = effectiveChromaBands(mode);
    final clampedIdx =
        bandIndex.clamp(0, S79GradingBounds.chromaCurveBandCount - 1);
    bands[clampedIdx] = multiplier.clamp(
      S79GradingBounds.chromaCurveMinMult,
      S79GradingBounds.chromaCurveMaxMult,
    );
    final encoded = makeF32Array8(bands);
    return switch (mode) {
      ChromaCurveMode.byLuma => copyWith(chromaByLuma: encoded),
      ChromaCurveMode.bySat => copyWith(chromaByChroma: encoded),
    };
  }

  ColorCurvesConfig copyWith({
    FreeformSplineCurve? masterLuma,
    bool clearMasterLuma = false,
    FreeformSplineCurve? red,
    bool clearRed = false,
    FreeformSplineCurve? green,
    bool clearGreen = false,
    FreeformSplineCurve? blue,
    bool clearBlue = false,
    F32Array8? chromaByLuma,
    bool clearChromaByLuma = false,
    F32Array8? chromaByChroma,
    bool clearChromaByChroma = false,
    double? guidedOklabChromaSmooth,
  }) =>
      ColorCurvesConfig(
        masterLuma: clearMasterLuma ? null : (masterLuma ?? this.masterLuma),
        red: clearRed ? null : (red ?? this.red),
        green: clearGreen ? null : (green ?? this.green),
        blue: clearBlue ? null : (blue ?? this.blue),
        chromaByLuma:
            clearChromaByLuma ? null : (chromaByLuma ?? this.chromaByLuma),
        chromaByChroma: clearChromaByChroma
            ? null
            : (chromaByChroma ?? this.chromaByChroma),
        guidedOklabChromaSmooth:
            guidedOklabChromaSmooth ?? this.guidedOklabChromaSmooth,
      );
}

/// Convenience Wave S79 state accessors and mutators on [FilmRecipe].
extension FilmRecipeS79ControlsX on FilmRecipe {
  OpticalMistChoice get typedOpticalMistChoice =>
      OpticalMistChoice.fromRecipe(this);

  bool get isNegativeScanActive =>
      negativeScanInversion || (negativeScanConfig?.enabled ?? false);

  NegativeScanConfig get effectiveNegativeScanConfig =>
      negativeScanConfig ??
      NegativeScanConfigCopyX.defaultC41(enabled: negativeScanInversion);

  GraduatedNdRecipe get effectiveGraduatedNd =>
      graduatedNd ?? GraduatedNdRecipeCopyX.neutralDefault();

  LocalLaplacianConfig get effectiveLocalLaplacianConfig =>
      localLaplacianConfig ?? LocalLaplacianConfigCopyX.defaultConfig;

  SpectralEnlargerConfig get effectiveSpectralEnlargerConfig =>
      spectralEnlargerConfig ?? SpectralEnlargerConfigCopyX.defaultConfig;

  ColorCurvesConfig get effectiveColorCurves =>
      colorCurves ?? ColorCurvesConfigCopyX.empty;

  FilmRecipe withOpticalMistChoice(OpticalMistChoice choice) {
    final profile = choice.rustProfile;
    if (profile == null) {
      return copyWith(opticalMistStrength: 0.0);
    }
    final nextStrength =
        opticalMistStrength > S79GradingBounds.opticalMistActiveEpsilon
            ? opticalMistStrength
            : S79GradingBounds.defaultOpticalMistActiveStrength;
    return copyWith(
      opticalMistProfile: profile,
      opticalMistStrength: nextStrength,
    );
  }

  FilmRecipe withNegativeScanEnabled(bool enabled) {
    final nextCfg = effectiveNegativeScanConfig.copyWith(enabled: enabled);
    return copyWith(
      negativeScanInversion: enabled,
      negativeScanConfig: nextCfg,
    );
  }
}

/// Concise user-facing labels for [HighlightReconstructMode] selector pills.
extension HighlightReconstructModeLabelX on HighlightReconstructMode {
  String get shortLabel => switch (this) {
        HighlightReconstructMode.off =>
          FilmicFilmLabStrings.rawHighlightReconstructModeOff,
        HighlightReconstructMode.opposedOnly =>
          FilmicFilmLabStrings.rawHighlightReconstructModeLocal,
        HighlightReconstructMode.autoPyramid =>
          FilmicFilmLabStrings.rawHighlightReconstructModeAuto,
        HighlightReconstructMode.forcePyramid =>
          FilmicFilmLabStrings.rawHighlightReconstructModePyramid,
      };
}

/// Canonical default & copy helper for [HighlightReconstructConfig].
extension HighlightReconstructConfigCopyX on HighlightReconstructConfig {
  static const HighlightReconstructConfig defaultConfig =
      HighlightReconstructConfig(
    mode: HighlightReconstructMode.autoPyramid,
    whiteLevelScale: S79GradingBounds.hlreconDefaultUnit,
    desatStrength: S79GradingBounds.hlreconDefaultUnit,
    softness: S79GradingBounds.hlreconDefaultUnit,
  );

  HighlightReconstructConfig copyWith({
    HighlightReconstructMode? mode,
    double? whiteLevelScale,
    double? desatStrength,
    double? softness,
  }) =>
      HighlightReconstructConfig(
        mode: mode ?? this.mode,
        whiteLevelScale: whiteLevelScale ?? this.whiteLevelScale,
        desatStrength: desatStrength ?? this.desatStrength,
        softness: softness ?? this.softness,
      );
}
