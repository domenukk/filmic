import 'dart:convert';
import 'dart:typed_data';

import '../../rust/presets.dart';
import '../../rust/recipe.dart';
import '../../rust/video_pipeline/keyframes.dart' show KeyframeEasing;
import '../../services/filmic_bridge_service.dart';
import 'camera_enums.dart' show tryParseFilmStockId;
import 'recipe_extensions.dart';

export '../../rust/video_pipeline/keyframes.dart' show KeyframeEasing;

const double _smoothstepThree = 3.0;
const double _smoothstepTwo = 2.0;
const double _endpointSnapEpsilon = 1e-3;
const double _minKeyframeSpanEpsilon = 1e-6;
const double _wheelNeutralSatEpsilon = 1e-4;
const double _fullCircleDeg = 360.0;
const double _halfCircleDeg = 180.0;
const int _colorMatrixLength = 16;

const List<double> _identityColorMatrix = <double>[
  1.0, 0.0, 0.0, 0.0, //
  0.0, 1.0, 0.0, 0.0, //
  0.0, 0.0, 1.0, 0.0, //
  0.0, 0.0, 0.0, 1.0,
];

/// Canonical JSON keys for [VideoGradeKeyframe] persistence and Rust timeline wire payloads.
abstract final class VideoGradeKeyframeJsonKeys {
  static const String timeFraction = 'time_fraction';
  static const String stockId = 'stock_id';
  static const String recipe = 'recipe';
  static const String recipeJson = 'recipe_json';
  static const String cropZoom = 'crop_zoom';
  static const String panX = 'pan_x';
  static const String panY = 'pan_y';
  static const String easing = 'easing';
  static const String videoGradeKeyframes = 'video_grade_keyframes';
  static const String videoTotalFrames = 'video_total_frames';
  static const String videoTrimStartMs = 'video_trim_start_ms';
  static const String videoTrimEndMs = 'video_trim_end_ms';
  static const String videoSourceDurationMs = 'video_source_duration_ms';
  static const String videoPlaybackSpeed = 'video_playback_speed';
  static const String videoCropZoom = 'video_crop_zoom';
  static const String videoPanX = 'video_pan_x';
  static const String videoPanY = 'video_pan_y';
}

/// Curated playback speed presets for non-destructive video retiming.
enum VideoPlaybackSpeedPreset {
  half(multiplier: 0.5, label: '0.5×'),
  threeQuarter(multiplier: 0.75, label: '0.75×'),
  normal(multiplier: 1.0, label: '1×'),
  oneAndHalf(multiplier: 1.5, label: '1.5×'),
  doubleSpeed(multiplier: 2.0, label: '2×');

  const VideoPlaybackSpeedPreset({
    required this.multiplier,
    required this.label,
  });

  static const double minSpeed = 0.25;
  static const double maxSpeed = 4.0;
  static const double defaultSpeed = 1.0;
  static const double identityEpsilon = 0.005;

  final double multiplier;
  final String label;

  /// Sanitizes an arbitrary speed value into `[0.25, 4.0]`.
  static double sanitize(double raw) =>
      raw.isFinite ? raw.clamp(minSpeed, maxSpeed) : defaultSpeed;

  /// True when [raw] differs perceptibly from `1.0×`.
  static bool isCustom(double raw) =>
      (sanitize(raw) - defaultSpeed).abs() > identityEpsilon;

  /// Matches [speed] to a preset within [identityEpsilon], or `null` if custom.
  static VideoPlaybackSpeedPreset? matchPreset(double speed) {
    final clean = sanitize(speed);
    for (final preset in values) {
      if ((preset.multiplier - clean).abs() <= identityEpsilon) {
        return preset;
      }
    }
    return null;
  }
}

/// Non-destructive crop & pan reframe transform matching Rust `VideoFrameReframe`.
final class VideoFrameReframe {
  const VideoFrameReframe({
    this.cropZoom = minZoom,
    this.panX = 0.0,
    this.panY = 0.0,
  });

  static const double minZoom = 1.0;
  static const double maxZoom = 2.0;
  static const double maxPan = 1.0;
  static const double identityZoomEpsilon = 5e-4;
  static const double panCompareEpsilon = 1e-3;
  static const VideoFrameReframe identity = VideoFrameReframe();

  final double cropZoom;
  final double panX;
  final double panY;

  VideoFrameReframe get sanitized => VideoFrameReframe(
    cropZoom: cropZoom.isFinite ? cropZoom.clamp(minZoom, maxZoom) : minZoom,
    panX: panX.isFinite ? panX.clamp(-maxPan, maxPan) : 0.0,
    panY: panY.isFinite ? panY.clamp(-maxPan, maxPan) : 0.0,
  );

  bool get isIdentity =>
      (sanitized.cropZoom - minZoom).abs() <= identityZoomEpsilon;

  /// True when either zoom or normalized pan anchor differs from [identity].
  bool get hasAnyOffset {
    final clean = sanitized;
    return (clean.cropZoom - minZoom).abs() > identityZoomEpsilon ||
        clean.panX.abs() > panCompareEpsilon ||
        clean.panY.abs() > panCompareEpsilon;
  }

  bool approximatelyEquals(VideoFrameReframe other) {
    final a = sanitized;
    final b = other.sanitized;
    return (a.cropZoom - b.cropZoom).abs() <= identityZoomEpsilon &&
        (a.panX - b.panX).abs() <= panCompareEpsilon &&
        (a.panY - b.panY).abs() <= panCompareEpsilon;
  }

  /// Interpolates between [a] and [b] using [easing] (delegating curve evaluation
  /// to the Rust FRB SSOT when initialized).
  static VideoFrameReframe interpolate(
    VideoFrameReframe a,
    VideoFrameReframe b,
    double rawT, {
    KeyframeEasing easing = KeyframeEasing.smoothstep,
  }) {
    final ca = a.sanitized;
    final cb = b.sanitized;
    final t = evaluateKeyframeEasingValue(easing, rawT);
    return VideoFrameReframe(
      cropZoom: _lerp(ca.cropZoom, cb.cropZoom, t),
      panX: _lerp(ca.panX, cb.panX, t),
      panY: _lerp(ca.panY, cb.panY, t),
    ).sanitized;
  }
}

/// One timed film look + reframe keyframe pinned along a video clip's normalized timeline (`[0.0, 1.0]`).
final class VideoGradeKeyframe {
  const VideoGradeKeyframe({
    required this.timeFraction,
    required this.stockId,
    required this.recipe,
    this.cropZoom = VideoFrameReframe.minZoom,
    this.panX = 0.0,
    this.panY = 0.0,
    this.easing = KeyframeEasing.smoothstep,
  });

  /// Normalized clip timestamp in `[0.0, 1.0]` (`0.0` = start, `1.0` = end).
  final double timeFraction;

  /// Film stock active at this keyframe.
  final FilmStockId stockId;

  /// Full grading recipe pinned at [timeFraction].
  final FilmRecipe recipe;

  /// Non-destructive crop zoom factor in `[1.0, 2.0]` pinned at this keyframe.
  final double cropZoom;

  /// Horizontal pan anchor in `[-1.0, 1.0]` pinned at this keyframe.
  final double panX;

  /// Vertical pan anchor in `[-1.0, 1.0]` pinned at this keyframe.
  final double panY;

  /// Interpolation easing applied across the span starting at this keyframe.
  final KeyframeEasing easing;

  VideoFrameReframe get reframe =>
      VideoFrameReframe(cropZoom: cropZoom, panX: panX, panY: panY).sanitized;

  double get clampedFraction =>
      timeFraction.isFinite ? timeFraction.clamp(0.0, 1.0) : 0.0;

  Map<String, Object?> toPersistenceJson({
    required String Function(FilmRecipe) encodeRecipe,
  }) {
    final rf = reframe;
    return <String, Object?>{
      VideoGradeKeyframeJsonKeys.timeFraction: clampedFraction,
      VideoGradeKeyframeJsonKeys.stockId: stockId.name,
      VideoGradeKeyframeJsonKeys.recipeJson: encodeRecipe(recipe),
      VideoGradeKeyframeJsonKeys.easing: easing.rustWireName,
      if (rf.hasAnyOffset) ...<String, Object?>{
        VideoGradeKeyframeJsonKeys.cropZoom: rf.cropZoom,
        VideoGradeKeyframeJsonKeys.panX: rf.panX,
        VideoGradeKeyframeJsonKeys.panY: rf.panY,
      },
    };
  }

  static VideoGradeKeyframe? tryFromPersistenceJson(
    Object? raw, {
    required FilmRecipe Function(String) decodeRecipe,
  }) {
    if (raw is! Map<Object?, Object?>) {
      return null;
    }
    final fracRaw = raw[VideoGradeKeyframeJsonKeys.timeFraction];
    final stockRaw = raw[VideoGradeKeyframeJsonKeys.stockId];
    final recipeRaw = raw[VideoGradeKeyframeJsonKeys.recipeJson];
    if (fracRaw is! num || stockRaw is! String || recipeRaw is! String) {
      return null;
    }
    final stockId = tryParseFilmStockId(stockRaw);
    if (stockId == null) {
      return null;
    }
    final zoomRaw = raw[VideoGradeKeyframeJsonKeys.cropZoom];
    final panXRaw = raw[VideoGradeKeyframeJsonKeys.panX];
    final panYRaw = raw[VideoGradeKeyframeJsonKeys.panY];
    final easing = KeyframeEasingPresentationX.tryFromWireName(
      raw[VideoGradeKeyframeJsonKeys.easing],
      fallback: KeyframeEasing.smoothstep,
    );
    final rf = VideoFrameReframe(
      cropZoom: zoomRaw is num ? zoomRaw.toDouble() : VideoFrameReframe.minZoom,
      panX: panXRaw is num ? panXRaw.toDouble() : 0.0,
      panY: panYRaw is num ? panYRaw.toDouble() : 0.0,
    ).sanitized;
    try {
      return VideoGradeKeyframe(
        timeFraction: fracRaw.toDouble().clamp(0.0, 1.0),
        stockId: stockId,
        recipe: decodeRecipe(recipeRaw),
        cropZoom: rf.cropZoom,
        panX: rf.panX,
        panY: rf.panY,
        easing: easing,
      );
    } on Object {
      return null;
    }
  }
}

/// Evaluates [easing] at normalized transition fraction [rawT] in `[0.0, 1.0]`,
/// delegating directly to the Rust FRB SSOT (`evaluateKeyframeEasing`) whenever
/// the native engine is initialized.
double evaluateKeyframeEasingValue(KeyframeEasing easing, double rawT) {
  if (FilmicBridgeService.isInitialized) {
    return const FilmicBridgeService().evaluateKeyframeEasing(
      easing: easing,
      t: rawT,
    );
  }
  return _evaluateEasingFallback(easing, rawT);
}

double _evaluateEasingFallback(KeyframeEasing easing, double rawT) {
  if (!rawT.isFinite) {
    return 0.0;
  }
  final t = rawT.clamp(0.0, 1.0);
  return switch (easing) {
    KeyframeEasing.linear => t,
    KeyframeEasing.step => t >= 1.0 ? 1.0 : 0.0,
    KeyframeEasing.easeIn => t * t * t,
    KeyframeEasing.easeOut => () {
      final inv = 1.0 - t;
      return 1.0 - inv * inv * inv;
    }(),
    KeyframeEasing.smoothstep =>
      t * t * (_smoothstepThree - _smoothstepTwo * t),
  };
}

/// Cubic Hermite smoothstep $s(t) = t^2(3 - 2t)$ clamped to `[0.0, 1.0]`.
double smoothstepUnit(double rawT) =>
    evaluateKeyframeEasingValue(KeyframeEasing.smoothstep, rawT);

double _lerp(double a, double b, double t) => a + (b - a) * t;

double _lerpHueDeg(double a, double b, double t) {
  final na = ((a % _fullCircleDeg) + _fullCircleDeg) % _fullCircleDeg;
  final nb = ((b % _fullCircleDeg) + _fullCircleDeg) % _fullCircleDeg;
  var delta = nb - na;
  if (delta > _halfCircleDeg) {
    delta -= _fullCircleDeg;
  } else if (delta < -_halfCircleDeg) {
    delta += _fullCircleDeg;
  }
  return (((na + delta * t) % _fullCircleDeg) + _fullCircleDeg) %
      _fullCircleDeg;
}

Float32List _lerpColorMatrix(List<double> a, List<double> b, double t) {
  final ma = a.length == _colorMatrixLength ? a : _identityColorMatrix;
  final mb = b.length == _colorMatrixLength ? b : _identityColorMatrix;
  final out = Float32List(_colorMatrixLength);
  for (var i = 0; i < _colorMatrixLength; i++) {
    out[i] = _lerp(ma[i], mb[i], t);
  }
  return out;
}

double _normalizeHueDeg(double deg) =>
    ((deg % _fullCircleDeg) + _fullCircleDeg) % _fullCircleDeg;

double _lerpWheelHueDeg(
  double hueA,
  double satA,
  double hueB,
  double satB,
  double t,
) {
  final aActive = satA.isFinite && satA > _wheelNeutralSatEpsilon;
  final bActive = satB.isFinite && satB > _wheelNeutralSatEpsilon;
  if (!aActive && bActive) {
    return _normalizeHueDeg(hueB);
  }
  if (aActive && !bActive) {
    return _normalizeHueDeg(hueA);
  }
  return _lerpHueDeg(hueA, hueB, t);
}

ColorBalanceThreeWay _lerpColorBalanceThreeWay(
  ColorBalanceThreeWay a,
  ColorBalanceThreeWay b,
  double t,
) => ColorBalanceThreeWay(
  shadowLuma: _lerp(a.shadowLuma, b.shadowLuma, t),
  midtoneHueDeg: _lerpWheelHueDeg(
    a.midtoneHueDeg,
    a.midtoneSaturation,
    b.midtoneHueDeg,
    b.midtoneSaturation,
    t,
  ),
  midtoneSaturation: _lerp(a.midtoneSaturation, b.midtoneSaturation, t),
  midtoneLuma: _lerp(a.midtoneLuma, b.midtoneLuma, t),
  highlightLuma: _lerp(a.highlightLuma, b.highlightLuma, t),
);

/// Interpolates two [FilmRecipe] snapshots using [easing], delegating directly
/// to the Rust FRB SSOT (`lerpFilmRecipeWithEasing`) whenever initialized.
FilmRecipe interpolateVideoRecipeWithEasing(
  FilmRecipe a,
  FilmRecipe b,
  double rawT,
  KeyframeEasing easing,
) {
  if (FilmicBridgeService.isInitialized) {
    return const FilmicBridgeService().lerpFilmRecipeWithEasing(
      from: a,
      to: b,
      t: rawT,
      easing: easing,
    );
  }
  final t = _evaluateEasingFallback(easing, rawT);
  if (t <= _endpointSnapEpsilon) {
    return a;
  }
  if (t >= 1.0 - _endpointSnapEpsilon) {
    return b;
  }
  final base = t < 0.5 ? a : b;
  final preserveStock = a.filmStock == b.filmStock;
  return base.copyWith(
    filmStock: preserveStock ? a.filmStock : null,
    clearFilmStock: !preserveStock,
    temperature: _lerp(a.temperature, b.temperature, t),
    tint: _lerp(a.tint, b.tint, t),
    awbShiftKelvin: _lerp(a.awbShiftKelvin, b.awbShiftKelvin, t),
    awbShiftTint: _lerp(a.awbShiftTint, b.awbShiftTint, t),
    exposureCompensation: _lerp(
      a.exposureCompensation,
      b.exposureCompensation,
      t,
    ),
    defaultExposureEv: _lerp(a.defaultExposureEv, b.defaultExposureEv, t),
    shadowLift: _lerp(a.shadowLift, b.shadowLift, t),
    highlightRolloff: _lerp(a.highlightRolloff, b.highlightRolloff, t),
    saturation: _lerp(a.saturation, b.saturation, t),
    contrast: _lerp(a.contrast, b.contrast, t),
    clarity: _lerp(a.clarity, b.clarity, t),
    sharpening: _lerp(a.sharpening, b.sharpening, t),
    denoiseChroma: _lerp(a.denoiseChroma, b.denoiseChroma, t),
    denoiseLuma: _lerp(a.denoiseLuma, b.denoiseLuma, t),
    facePriorityWeight: _lerp(a.facePriorityWeight, b.facePriorityWeight, t),
    vignetteAmount: _lerp(a.vignetteAmount, b.vignetteAmount, t),
    vignetteMidpoint: _lerp(a.vignetteMidpoint, b.vignetteMidpoint, t),
    vignetteFeather: _lerp(a.vignetteFeather, b.vignetteFeather, t),
    hdrIntensity: _lerp(a.hdrIntensity, b.hdrIntensity, t),
    curvesMidpoint: _lerp(a.curvesMidpoint, b.curvesMidpoint, t),
    curvesToeR: _lerp(a.curvesToeR, b.curvesToeR, t),
    curvesToeG: _lerp(a.curvesToeG, b.curvesToeG, t),
    curvesToeB: _lerp(a.curvesToeB, b.curvesToeB, t),
    curvesShoulderR: _lerp(a.curvesShoulderR, b.curvesShoulderR, t),
    curvesShoulderG: _lerp(a.curvesShoulderG, b.curvesShoulderG, t),
    curvesShoulderB: _lerp(a.curvesShoulderB, b.curvesShoulderB, t),
    hdGamma: _lerp(a.hdGamma, b.hdGamma, t),
    hdToe: _lerp(a.hdToe, b.hdToe, t),
    hdShoulder: _lerp(a.hdShoulder, b.hdShoulder, t),
    lightLeakIntensity: _lerp(a.lightLeakIntensity, b.lightLeakIntensity, t),
    halationAmount: _lerp(a.halationAmount, b.halationAmount, t),
    grainAmount: _lerp(a.grainAmount, b.grainAmount, t),
    grainRoughness: _lerp(a.grainRoughness, b.grainRoughness, t),
    grainColorCorrelation: _lerp(
      a.grainColorCorrelation,
      b.grainColorCorrelation,
      t,
    ),
    chromaticAberrationAmount: _lerp(
      a.chromaticAberrationAmount,
      b.chromaticAberrationAmount,
      t,
    ),
    colorMatrix: _lerpColorMatrix(a.colorMatrix, b.colorMatrix, t),
    hslSatReds: _lerp(a.hslSatReds, b.hslSatReds, t),
    hslSatOranges: _lerp(a.hslSatOranges, b.hslSatOranges, t),
    hslSatYellows: _lerp(a.hslSatYellows, b.hslSatYellows, t),
    hslSatGreens: _lerp(a.hslSatGreens, b.hslSatGreens, t),
    hslSatCyans: _lerp(a.hslSatCyans, b.hslSatCyans, t),
    hslSatBlues: _lerp(a.hslSatBlues, b.hslSatBlues, t),
    hslSatPurples: _lerp(a.hslSatPurples, b.hslSatPurples, t),
    hslSatMagentas: _lerp(a.hslSatMagentas, b.hslSatMagentas, t),
    hslLumReds: _lerp(a.hslLumReds, b.hslLumReds, t),
    hslLumOranges: _lerp(a.hslLumOranges, b.hslLumOranges, t),
    hslLumYellows: _lerp(a.hslLumYellows, b.hslLumYellows, t),
    hslLumGreens: _lerp(a.hslLumGreens, b.hslLumGreens, t),
    hslLumCyans: _lerp(a.hslLumCyans, b.hslLumCyans, t),
    hslLumBlues: _lerp(a.hslLumBlues, b.hslLumBlues, t),
    hslLumPurples: _lerp(a.hslLumPurples, b.hslLumPurples, t),
    hslLumMagentas: _lerp(a.hslLumMagentas, b.hslLumMagentas, t),
    hslHueRed: _lerp(a.hslHueRed, b.hslHueRed, t),
    hslHueOrange: _lerp(a.hslHueOrange, b.hslHueOrange, t),
    hslHueYellow: _lerp(a.hslHueYellow, b.hslHueYellow, t),
    hslHueGreen: _lerp(a.hslHueGreen, b.hslHueGreen, t),
    hslHueAqua: _lerp(a.hslHueAqua, b.hslHueAqua, t),
    hslHueBlue: _lerp(a.hslHueBlue, b.hslHueBlue, t),
    hslHuePurple: _lerp(a.hslHuePurple, b.hslHuePurple, t),
    hslHueMagenta: _lerp(a.hslHueMagenta, b.hslHueMagenta, t),
    splitShadowHue: _lerpHueDeg(a.splitShadowHue, b.splitShadowHue, t),
    splitShadowSaturation: _lerp(
      a.splitShadowSaturation,
      b.splitShadowSaturation,
      t,
    ),
    splitHighlightHue: _lerpHueDeg(a.splitHighlightHue, b.splitHighlightHue, t),
    splitHighlightSaturation: _lerp(
      a.splitHighlightSaturation,
      b.splitHighlightSaturation,
      t,
    ),
    splitBalance: _lerp(a.splitBalance, b.splitBalance, t),
    blackLevel: _lerp(a.blackLevel, b.blackLevel, t),
    dpcThreshold: _lerp(a.dpcThreshold, b.dpcThreshold, t),
    gicThreshold: _lerp(a.gicThreshold, b.gicThreshold, t),
    lensShadingR: _lerp(a.lensShadingR, b.lensShadingR, t),
    lensShadingG: _lerp(a.lensShadingG, b.lensShadingG, t),
    lensShadingB: _lerp(a.lensShadingB, b.lensShadingB, t),
    localTonemapStrength: _lerp(
      a.localTonemapStrength,
      b.localTonemapStrength,
      t,
    ),
    flareAnamorphicStreak: _lerp(
      a.flareAnamorphicStreak,
      b.flareAnamorphicStreak,
      t,
    ),
    flareGhostIntensity: _lerp(a.flareGhostIntensity, b.flareGhostIntensity, t),
    spectralDispersionAmount: _lerp(
      a.spectralDispersionAmount,
      b.spectralDispersionAmount,
      t,
    ),
    tonerIntensity: _lerp(a.tonerIntensity, b.tonerIntensity, t),
    tonerBalance: _lerp(a.tonerBalance, b.tonerBalance, t),
    bleachBypassIntensity: _lerp(
      a.bleachBypassIntensity,
      b.bleachBypassIntensity,
      t,
    ),
    infraredIntensity: _lerp(a.infraredIntensity, b.infraredIntensity, t),
    solarizationThreshold: _lerp(
      a.solarizationThreshold,
      b.solarizationThreshold,
      t,
    ),
    solarizationIntensity: _lerp(
      a.solarizationIntensity,
      b.solarizationIntensity,
      t,
    ),
    captureSharpening: _lerp(a.captureSharpening, b.captureSharpening, t),
    dirCouplerStrength: _lerp(a.dirCouplerStrength, b.dirCouplerStrength, t),
    defringeAmount: _lerp(a.defringeAmount, b.defringeAmount, t),
    moireSuppression: _lerp(a.moireSuppression, b.moireSuppression, t),
    diffusionAmount: _lerp(a.diffusionAmount, b.diffusionAmount, t),
    dehazeAmount: _lerp(a.dehazeAmount, b.dehazeAmount, t),
    hdrHeadroom: _lerp(a.hdrHeadroom, b.hdrHeadroom, t),
    lensDistortionAmount: _lerp(
      a.lensDistortionAmount,
      b.lensDistortionAmount,
      t,
    ),
    lensDistortionK2: _lerp(a.lensDistortionK2, b.lensDistortionK2, t),
    horizonRollDeg: _lerp(a.horizonRollDeg, b.horizonRollDeg, t),
    keystonePitch: _lerp(a.keystonePitch, b.keystonePitch, t),
    keystoneYaw: _lerp(a.keystoneYaw, b.keystoneYaw, t),
    stockIntensity: _lerp(a.stockIntensity, b.stockIntensity, t),
    opticalMistStrength: _lerp(a.opticalMistStrength, b.opticalMistStrength, t),
    opticalMistScale: _lerp(a.opticalMistScale, b.opticalMistScale, t),
    opticalMistWarmth: _lerp(a.opticalMistWarmth, b.opticalMistWarmth, t),
    colorBalanceThreeWay: _lerpColorBalanceThreeWay(
      a.colorBalanceThreeWay,
      b.colorBalanceThreeWay,
      t,
    ),
    highlightReconstruct: HighlightReconstructConfig(
      mode: t < 0.5 ? a.highlightReconstruct.mode : b.highlightReconstruct.mode,
      whiteLevelScale: _lerp(
        a.highlightReconstruct.whiteLevelScale,
        b.highlightReconstruct.whiteLevelScale,
        t,
      ),
      desatStrength: _lerp(
        a.highlightReconstruct.desatStrength,
        b.highlightReconstruct.desatStrength,
        t,
      ),
      softness: _lerp(
        a.highlightReconstruct.softness,
        b.highlightReconstruct.softness,
        t,
      ),
    ),
  );
}

/// Smoothly interpolates two [FilmRecipe] snapshots using cubic smoothstep easing,
/// delegating directly to the Rust FRB SSOT (`lerpFilmRecipeWithEasing`).
FilmRecipe interpolateVideoRecipe(FilmRecipe a, FilmRecipe b, double rawT) =>
    interpolateVideoRecipeWithEasing(a, b, rawT, KeyframeEasing.smoothstep);

/// Canonical alias for [interpolateVideoRecipe] matching Rust `lerp_film_recipe`.
FilmRecipe lerpFilmRecipe(FilmRecipe a, FilmRecipe b, double rawT) =>
    interpolateVideoRecipe(a, b, rawT);

/// Evaluates `(cropZoom, panX, panY)` across [keyframes] at normalized [fraction]
/// (`[0.0, 1.0]`) respecting each span's [KeyframeEasing], falling back to
/// [fallback] when empty or when a single identity keyframe leaves static reframe active.
VideoFrameReframe evaluateVideoReframeAt(
  List<VideoGradeKeyframe> keyframes,
  double fraction, {
  required VideoFrameReframe fallback,
}) {
  final cleanFallback = fallback.sanitized;
  if (keyframes.isEmpty) {
    return cleanFallback;
  }
  final t = fraction.isFinite ? fraction.clamp(0.0, 1.0) : 0.0;
  final sorted = List<VideoGradeKeyframe>.of(keyframes)
    ..sort((a, b) => a.clampedFraction.compareTo(b.clampedFraction));
  final VideoFrameReframe kfReframe;
  if (sorted.length == 1 || t <= sorted.first.clampedFraction) {
    kfReframe = sorted.first.reframe;
  } else if (t >= sorted.last.clampedFraction) {
    kfReframe = sorted.last.reframe;
  } else {
    VideoFrameReframe resolved = sorted.last.reframe;
    for (var i = 0; i < sorted.length - 1; i++) {
      final left = sorted[i];
      final right = sorted[i + 1];
      final t0 = left.clampedFraction;
      final t1 = right.clampedFraction;
      if (t <= t1) {
        final span = t1 - t0;
        resolved = span <= _minKeyframeSpanEpsilon
            ? right.reframe
            : VideoFrameReframe.interpolate(
                left.reframe,
                right.reframe,
                ((t - t0) / span).clamp(0.0, 1.0),
                easing: left.easing,
              );
        break;
      }
    }
    kfReframe = resolved;
  }
  if (keyframes.length >= 2 || !kfReframe.isIdentity) {
    return kfReframe;
  }
  return cleanFallback;
}

/// Evaluates sorted [keyframes] at normalized clip position [timeFraction] (`[0.0, 1.0]`).
({FilmRecipe recipe, FilmStockId? stockId, VideoFrameReframe reframe})?
evaluateVideoGradeTimeline(
  List<VideoGradeKeyframe> keyframes,
  double timeFraction,
) {
  if (keyframes.isEmpty) {
    return null;
  }
  final t = timeFraction.isFinite ? timeFraction.clamp(0.0, 1.0) : 0.0;
  final sorted = List<VideoGradeKeyframe>.of(keyframes)
    ..sort((a, b) => a.clampedFraction.compareTo(b.clampedFraction));
  final first = sorted.first;
  if (sorted.length == 1 || t <= first.clampedFraction) {
    return (
      recipe: first.recipe,
      stockId: first.stockId,
      reframe: first.reframe,
    );
  }
  final last = sorted.last;
  if (t >= last.clampedFraction) {
    return (recipe: last.recipe, stockId: last.stockId, reframe: last.reframe);
  }
  for (var i = 0; i < sorted.length - 1; i++) {
    final left = sorted[i];
    final right = sorted[i + 1];
    final t0 = left.clampedFraction;
    final t1 = right.clampedFraction;
    if (t <= t1) {
      final span = t1 - t0;
      if (span <= _minKeyframeSpanEpsilon) {
        return (
          recipe: right.recipe,
          stockId: right.stockId,
          reframe: right.reframe,
        );
      }
      final localT = ((t - t0) / span).clamp(0.0, 1.0);
      final easedT = evaluateKeyframeEasingValue(left.easing, localT);
      final blended = interpolateVideoRecipeWithEasing(
        left.recipe,
        right.recipe,
        localT,
        left.easing,
      );
      final blendedReframe = VideoFrameReframe.interpolate(
        left.reframe,
        right.reframe,
        localT,
        easing: left.easing,
      );
      final FilmStockId? resolvedStock;
      if (easedT <= _endpointSnapEpsilon) {
        resolvedStock = left.stockId;
      } else if (easedT >= 1.0 - _endpointSnapEpsilon) {
        resolvedStock = right.stockId;
      } else if (left.stockId == right.stockId) {
        resolvedStock = left.stockId;
      } else {
        resolvedStock = null;
      }
      return (recipe: blended, stockId: resolvedStock, reframe: blendedReframe);
    }
  }
  return (recipe: last.recipe, stockId: last.stockId, reframe: last.reframe);
}

String _rustStockName(FilmStockId id) => switch (id) {
  FilmStockId.standard => 'Standard',
  FilmStockId.nostalgicSun => 'NostalgicSun',
  FilmStockId.golden200 => 'Golden200',
  FilmStockId.streetNeg => 'StreetNeg',
  FilmStockId.vivid400 => 'Vivid400',
  FilmStockId.chrome64 => 'Chrome64',
  FilmStockId.sundayMorning => 'SundayMorning',
  FilmStockId.tungsten800T => 'Tungsten800T',
  FilmStockId.compactCcd => 'CompactCcd',
  FilmStockId.ironAndSilver => 'IronAndSilver',
  FilmStockId.classicBw => 'ClassicBw',
  FilmStockId.fadedNewsprint => 'FadedNewsprint',
};

/// Encodes [baseRecipeJson] with optional Rust-readable `video_grade_keyframes`,
/// `video_total_frames`, non-destructive trim bounds, playback speed, and static
/// crop/pan reframe when set.
String encodeVideoDevelopRecipeJson({
  required String baseRecipeJson,
  required List<VideoGradeKeyframe> keyframes,
  required int totalFrames,
  required String Function(FilmRecipe) encodeRecipe,
  int? trimStartMs,
  int? trimEndMs,
  int? sourceDurationMs,
  double playbackSpeed = VideoPlaybackSpeedPreset.defaultSpeed,
  VideoFrameReframe staticReframe = VideoFrameReframe.identity,
}) {
  final hasKeyframes = keyframes.length >= 2;
  final hasSingleReframeKeyframe =
      keyframes.length == 1 && keyframes.first.reframe.hasAnyOffset;
  final hasTrim =
      (trimStartMs != null && trimStartMs > 0) ||
      (trimEndMs != null && trimEndMs > 0);
  final hasSpeed = VideoPlaybackSpeedPreset.isCustom(playbackSpeed);
  final cleanReframe = staticReframe.sanitized;
  final hasStaticReframe = !cleanReframe.isIdentity;
  if (!hasKeyframes &&
      !hasSingleReframeKeyframe &&
      !hasTrim &&
      !hasSpeed &&
      !hasStaticReframe) {
    return baseRecipeJson;
  }
  final decoded = jsonDecode(baseRecipeJson);
  if (decoded is! Map<String, Object?>) {
    return baseRecipeJson;
  }
  final merged = Map<String, Object?>.of(decoded)
    ..[VideoGradeKeyframeJsonKeys.videoTotalFrames] = totalFrames < 2
        ? 2
        : totalFrames;
  if (hasKeyframes || hasSingleReframeKeyframe) {
    final sorted = List<VideoGradeKeyframe>.of(keyframes)
      ..sort((a, b) => a.clampedFraction.compareTo(b.clampedFraction));
    merged[VideoGradeKeyframeJsonKeys.videoGradeKeyframes] =
        <Map<String, Object?>>[
          for (final kf in sorted)
            <String, Object?>{
              VideoGradeKeyframeJsonKeys.timeFraction: kf.clampedFraction,
              VideoGradeKeyframeJsonKeys.stockId: _rustStockName(kf.stockId),
              VideoGradeKeyframeJsonKeys.recipe: jsonDecode(
                encodeRecipe(kf.recipe),
              ),
              VideoGradeKeyframeJsonKeys.easing: kf.easing.rustWireName,
              if (kf.reframe.hasAnyOffset) ...<String, Object?>{
                VideoGradeKeyframeJsonKeys.cropZoom: kf.reframe.cropZoom,
                VideoGradeKeyframeJsonKeys.panX: kf.reframe.panX,
                VideoGradeKeyframeJsonKeys.panY: kf.reframe.panY,
              },
            },
        ];
  }
  if (trimStartMs != null && trimStartMs > 0) {
    merged[VideoGradeKeyframeJsonKeys.videoTrimStartMs] = trimStartMs;
  }
  if (trimEndMs != null && trimEndMs > 0) {
    merged[VideoGradeKeyframeJsonKeys.videoTrimEndMs] = trimEndMs;
  }
  if (sourceDurationMs != null && sourceDurationMs > 0) {
    merged[VideoGradeKeyframeJsonKeys.videoSourceDurationMs] = sourceDurationMs;
  }
  if (hasSpeed) {
    merged[VideoGradeKeyframeJsonKeys.videoPlaybackSpeed] =
        VideoPlaybackSpeedPreset.sanitize(playbackSpeed);
  }
  if (hasStaticReframe) {
    merged[VideoGradeKeyframeJsonKeys.videoCropZoom] = cleanReframe.cropZoom;
    merged[VideoGradeKeyframeJsonKeys.videoPanX] = cleanReframe.panX;
    merged[VideoGradeKeyframeJsonKeys.videoPanY] = cleanReframe.panY;
  }
  return jsonEncode(merged);
}

/// Normalized timeline proximity within which a playhead parks on a `◆` keyframe or trim bound.
const double videoTimelineMarkerSnapTolerance = 0.03;

/// Minimum non-destructive cut-in / cut-out span preserved on trimmed video clips (`200 ms`).
const int minVideoTrimSpanMs = 200;

/// Returns index of the pinned `◆` keyframe within [videoTimelineMarkerSnapTolerance] of [fraction], or `-1`.
int findPinnedVideoKeyframeIndex(
  List<VideoGradeKeyframe> keyframes,
  double fraction,
) {
  final target = fraction.isFinite ? fraction.clamp(0.0, 1.0) : 0.0;
  var bestIdx = -1;
  var bestDist = videoTimelineMarkerSnapTolerance;
  for (var i = 0; i < keyframes.length; i++) {
    final dist = (keyframes[i].clampedFraction - target).abs();
    if (dist <= bestDist) {
      bestDist = dist;
      bestIdx = i;
    }
  }
  return bestIdx;
}

/// Toggles a `◆` keyframe at [fraction], capturing [stockId], [recipe], [reframe], and [easing].
List<VideoGradeKeyframe> togglePinnedVideoKeyframe({
  required List<VideoGradeKeyframe> keyframes,
  required double fraction,
  required FilmStockId stockId,
  required FilmRecipe recipe,
  required VideoFrameReframe reframe,
  KeyframeEasing easing = KeyframeEasing.smoothstep,
}) {
  final idx = findPinnedVideoKeyframeIndex(keyframes, fraction);
  final next = List<VideoGradeKeyframe>.of(keyframes);
  if (idx >= 0) {
    next.removeAt(idx);
    return next;
  }
  final rf = reframe.sanitized;
  return next
    ..add(
      VideoGradeKeyframe(
        timeFraction: fraction.isFinite ? fraction.clamp(0.0, 1.0) : 0.0,
        stockId: stockId,
        recipe: recipe,
        cropZoom: rf.cropZoom,
        panX: rf.panX,
        panY: rf.panY,
        easing: easing,
      ),
    )
    ..sort((a, b) => a.clampedFraction.compareTo(b.clampedFraction));
}

/// Updates the [KeyframeEasing] on the pinned `◆` keyframe at [fraction] in-place.
List<VideoGradeKeyframe>? setPinnedVideoKeyframeEasing({
  required List<VideoGradeKeyframe> keyframes,
  required double fraction,
  required KeyframeEasing easing,
}) {
  final idx = findPinnedVideoKeyframeIndex(keyframes, fraction);
  if (idx < 0) {
    return null;
  }
  final existing = keyframes[idx];
  if (existing.easing == easing) {
    return null;
  }
  return List<VideoGradeKeyframe>.of(keyframes)
    ..[idx] = VideoGradeKeyframe(
      timeFraction: existing.timeFraction,
      stockId: existing.stockId,
      recipe: existing.recipe,
      cropZoom: existing.cropZoom,
      panX: existing.panX,
      panY: existing.panY,
      easing: easing,
    );
}

/// Updates the pinned `◆` keyframe at [fraction] in-place when [recipe] or [stockId] changed.
List<VideoGradeKeyframe>? syncPinnedVideoKeyframeLook({
  required List<VideoGradeKeyframe> keyframes,
  required double fraction,
  required FilmStockId stockId,
  required FilmRecipe recipe,
}) {
  final idx = findPinnedVideoKeyframeIndex(keyframes, fraction);
  if (idx < 0) {
    return null;
  }
  final existing = keyframes[idx];
  if (existing.stockId == stockId && existing.recipe == recipe) {
    return null;
  }
  return List<VideoGradeKeyframe>.of(keyframes)
    ..[idx] = VideoGradeKeyframe(
      timeFraction: existing.timeFraction,
      stockId: stockId,
      recipe: recipe,
      cropZoom: existing.cropZoom,
      panX: existing.panX,
      panY: existing.panY,
      easing: existing.easing,
    );
}

/// Updates the pinned `◆` keyframe at [fraction] in-place with [reframe].
List<VideoGradeKeyframe>? syncPinnedVideoKeyframeReframe({
  required List<VideoGradeKeyframe> keyframes,
  required double fraction,
  required VideoFrameReframe reframe,
}) {
  final idx = findPinnedVideoKeyframeIndex(keyframes, fraction);
  if (idx < 0) {
    return null;
  }
  final rf = reframe.sanitized;
  final existing = keyframes[idx];
  return List<VideoGradeKeyframe>.of(keyframes)
    ..[idx] = VideoGradeKeyframe(
      timeFraction: existing.timeFraction,
      stockId: existing.stockId,
      recipe: existing.recipe,
      cropZoom: rf.cropZoom,
      panX: rf.panX,
      panY: rf.panY,
      easing: existing.easing,
    );
}

/// Clamps requested non-destructive cut-in milliseconds against [totalMs] and [trimEndMs].
/// Returns `null` when cut-in should clear back to `0`.
int? resolveVideoTrimStartMs({
  required int? requestedStartMs,
  required int totalMs,
  required int? trimEndMs,
}) {
  if (requestedStartMs == null ||
      requestedStartMs <= 0 ||
      totalMs <= minVideoTrimSpanMs) {
    return null;
  }
  final upper = ((trimEndMs ?? totalMs) - minVideoTrimSpanMs).clamp(
    0,
    totalMs - minVideoTrimSpanMs,
  );
  final clamped = requestedStartMs.clamp(0, upper);
  return clamped <= 0 ? null : clamped;
}

/// Clamps requested non-destructive cut-out milliseconds against [totalMs] and [trimStartMs].
/// Returns `null` when cut-out should clear back to [totalMs].
int? resolveVideoTrimEndMs({
  required int? requestedEndMs,
  required int totalMs,
  required int? trimStartMs,
}) {
  if (requestedEndMs == null ||
      requestedEndMs >= totalMs ||
      totalMs <= minVideoTrimSpanMs) {
    return null;
  }
  final lower = ((trimStartMs ?? 0) + minVideoTrimSpanMs).clamp(
    minVideoTrimSpanMs,
    totalMs,
  );
  final clamped = requestedEndMs.clamp(lower, totalMs);
  return clamped >= totalMs ? null : clamped;
}
