import 'dart:math' as math;
import 'dart:ui';

import '../../rust/api/ssot_camera.dart' as rust_ssot_camera;
import '../../rust/api/viewfinder.dart' as rust_viewfinder;
import '../../rust/capture/af_tracking.dart';
import '../../rust/capture/lens.dart';
import '../../rust/capture/view_transform.dart';
import '../../rust/scopes.dart';
import '../../services/hardware_camera_models.dart';
import '../constants/app_constants.dart';
import '../constants/layout_constants.dart';

export '../../rust/api/capture.dart'
    show evaluateAfSubjectTracking, mapViewPointToSensor;
export '../../rust/capture/af_tracking.dart';
export '../../rust/capture/view_transform.dart';

/// Alias accessor so `LensRoute.physicalCamera` and `LensRoute.physicalCameraId` are both available (`S3`).
extension LensRoutePhysicalCameraAliasX on LensRoute {
  String get physicalCamera => physicalCameraId;
}

/// Lens-selector stop accessors on the [LensRoute]s planned by Rust `plan_focal_stops`.
extension FocalStopX on LensRoute {
  /// 35 mm-equivalent focal framed by this stop (camera focal × digital crop).
  double get framedFocalMm => equivalentFocalMm * cropFactor;

  /// Whether this stop frames a physical camera at its native field of view rather than a
  /// digital crop.
  bool get isNativeStop => cropFactor <= 1.0 + _nativeStopCropEpsilon;

  /// Rounded focal label, e.g. `24`, or `48` for an exact `2×` crop of a
  /// `24.49mm` sensor so integer-crop labels stay exact multiples of their
  /// native lens label (`24 -> 48`, `104 -> 208`) instead of jumping off by 1mm.
  String get focalLabel {
    if (!isNativeStop && cropFactor.isFinite && cropFactor > 1.0) {
      final roundedCrop = cropFactor.round();
      if (roundedCrop >= 2 &&
          (cropFactor - roundedCrop).abs() <= _integerCropLabelEpsilon) {
        return '${equivalentFocalMm.round() * roundedCrop}';
      }
    }
    return '${framedFocalMm.round()}';
  }

  /// Formats this stop's zoom factor relative to [mainBaseFocalMm] (e.g. `.7x`, `1x`, `5x`).
  String relativeZoomLabel(double mainBaseFocalMm) {
    final denom = mainBaseFocalMm.isFinite && mainBaseFocalMm > 0.0
        ? mainBaseFocalMm
        : equivalentFocalMm;
    final ratio = denom > 0.0 ? framedFocalMm / denom : 1.0;
    return formatRelativeZoomMultiplier(ratio);
  }
}

/// Formats a camera zoom multiplier relative to the main `1x` camera without guessing `mm`:
/// sub-1x drops the leading zero (`.7x`, `.5x`), whole stops render as `1x` / `2x` / `5x`,
/// and fractional stops render with one decimal (`1.5x`, `2.5x`).
String formatRelativeZoomMultiplier(double ratio) {
  if (!ratio.isFinite || ratio <= 0.0) {
    return '1x';
  }
  final roundedTenth = (ratio * 10.0).round() / 10.0;
  if (roundedTenth < 0.95) {
    final fixed = roundedTenth.toStringAsFixed(1);
    final trimmed = fixed.startsWith('0.') ? fixed.substring(1) : fixed;
    return '${trimmed}x';
  }
  if ((ratio - ratio.roundToDouble()).abs() < 0.05) {
    return '${ratio.round()}x';
  }
  return '${roundedTenth.toStringAsFixed(1)}x';
}

const double _nativeStopCropEpsilon = 1e-3;
const double _integerCropLabelEpsilon = 1e-2;

/// Relative tolerance (`0.5%`) for matching an arbitrary focal length to a discrete planned stop.
const double continuousExactStopRelativeTolerance = 0.005;

/// Relative tolerance (`0.1%`) when comparing target focal against a camera's native focal length.
const double continuousNativeCameraMatchEpsilon = 1e-3;

/// Schmitt-trigger zoom-out hysteresis ratio (`0.96`): while already streaming a physical camera,
/// holds its native `1.0×` optics down to `96%` of its equivalent focal before switching to a wider
/// camera so finger micro-jitter near a camera boundary never oscillates between sensors.
const double continuousZoomOutHysteresisRatio = 0.96;

/// Continuous pinch-to-zoom digital crop ceiling on the longest physical camera (e.g. `120mm × 5 = 600mm`).
const double maxContinuousLongestLensCropFactor = 5.0;

/// Maximum per-sensor crop factor supported across all native preview/capture/video pipelines.
const double maxHardwareSafeCropFactor = 8.0;

/// Minimum relative focal change (`0.2%`) required before dispatching a continuous pinch update.
const double minPinchFocalChangeRatio = 0.002;

/// Uncropped sensor scale (`1.0×`).
const double _unscaledCrop = 1.0;

/// Returns whether [candidate] frames the same focal length and physical camera as [stop]
/// within [continuousExactStopRelativeTolerance].
bool isExactFocalStopMatch(LensRoute stop, LensRoute? candidate) {
  if (candidate == null ||
      stop.physicalCameraId != candidate.physicalCameraId) {
    return false;
  }
  final stopFocal = stop.framedFocalMm;
  if (stopFocal <= 0.0) {
    return false;
  }
  return (candidate.framedFocalMm - stopFocal).abs() <=
      stopFocal * continuousExactStopRelativeTolerance;
}

/// Returns the continuous `[minFocalMm, maxFocalMm]` bounds supported by [focalStops],
/// or `null` when [focalStops] is empty.
({double minFocalMm, double maxFocalMm})? continuousFocalBounds(
  List<LensRoute> focalStops,
) {
  if (focalStops.isEmpty) {
    return null;
  }
  final minFocalMm = focalStops.first.framedFocalMm;
  LensRoute longestNative = focalStops.first;
  for (final stop in focalStops) {
    if (stop.isNativeStop &&
        stop.equivalentFocalMm >= longestNative.equivalentFocalMm) {
      longestNative = stop;
    }
  }
  final maxFocalMm = math.max(
    focalStops.last.framedFocalMm,
    longestNative.equivalentFocalMm * maxContinuousLongestLensCropFactor,
  );
  return (minFocalMm: minFocalMm, maxFocalMm: maxFocalMm);
}

/// Resolves the [LensRoute] delivering [focalMm] across [focalStops] (widest first):
/// - Returns [defaultStop] when [focalMm] is `null` or non-positive.
/// - Returns the exact planned [LensRoute] stop when [focalMm] matches one within
///   [continuousExactStopRelativeTolerance] (unless [preferredCameraId] hysteresis holds a longer camera).
/// - Otherwise selects the longest native physical camera whose equivalent focal does not exceed
///   the clamped target (with [continuousZoomOutHysteresisRatio] hysteresis on [preferredCameraId])
///   and computes the exact crop factor and effective megapixels.
LensRoute? resolveContinuousLensRoute({
  required List<LensRoute> focalStops,
  required LensRoute? defaultStop,
  required double? focalMm,
  String? preferredCameraId,
  double? minAllowedFocalMm,
}) {
  final bounds = continuousFocalBounds(focalStops);
  if (bounds == null) {
    return null;
  }
  if (focalMm == null || !focalMm.isFinite || focalMm <= 0.0) {
    return defaultStop;
  }
  final effectiveMin = minAllowedFocalMm != null && minAllowedFocalMm.isFinite
      ? minAllowedFocalMm.clamp(bounds.minFocalMm, bounds.maxFocalMm)
      : bounds.minFocalMm;
  final clampedFocal = focalMm.clamp(
    effectiveMin,
    bounds.maxFocalMm,
  );

  final nativeStops = <LensRoute>[
    for (final stop in focalStops)
      if (stop.isNativeStop) stop,
  ];
  if (nativeStops.isEmpty) {
    return defaultStop ?? focalStops.first;
  }

  // Schmitt-trigger zoom-out hysteresis: if already on `preferredCameraId` (not the widest camera)
  // and `clampedFocal` dipped slightly below its native focal (within `continuousZoomOutHysteresisRatio`),
  // hold that camera's native 1.0x stop so resting fingers at a camera boundary never oscillates.
  if (preferredCameraId != null) {
    for (var i = 1; i < nativeStops.length; i++) {
      final candidate = nativeStops[i];
      if (candidate.physicalCameraId == preferredCameraId) {
        final nativeEquiv = candidate.equivalentFocalMm;
        if (clampedFocal < nativeEquiv &&
            clampedFocal >= nativeEquiv * continuousZoomOutHysteresisRatio) {
          return candidate;
        }
        break;
      }
    }
  }

  for (final stop in focalStops) {
    final stopFocal = stop.framedFocalMm;
    if (stopFocal > 0.0 &&
        (clampedFocal - stopFocal).abs() <=
            stopFocal * continuousExactStopRelativeTolerance) {
      return stop;
    }
  }

  LensRoute baseNative = nativeStops.first;
  for (final nativeStop in nativeStops) {
    if (nativeStop.equivalentFocalMm <=
        clampedFocal * (_unscaledCrop + continuousNativeCameraMatchEpsilon)) {
      baseNative = nativeStop;
    }
  }

  final rawCrop = clampedFocal / baseNative.equivalentFocalMm;
  final cropFactor = rawCrop.clamp(
    _unscaledCrop,
    maxHardwareSafeCropFactor,
  );
  if ((cropFactor - _unscaledCrop).abs() <= _nativeStopCropEpsilon) {
    return baseNative;
  }
  final effectiveMp =
      baseNative.effectiveMegapixels / (cropFactor * cropFactor);
  return LensRoute(
    physicalCameraId: baseNative.physicalCameraId,
    cropFactor: cropFactor,
    equivalentFocalMm: baseNative.equivalentFocalMm,
    effectiveMegapixels: effectiveMp,
  );
}

/// Maps an active (possibly continuous) [activeRoute] onto the anchor pill stop in [stops]
/// that represents its active camera / zoom range in `FloatingFocalLengthSelector`.
LensRoute? anchorStopForActiveRoute(
  List<LensRoute> stops,
  LensRoute? activeRoute,
) {
  if (activeRoute == null || stops.isEmpty) {
    return null;
  }
  for (final stop in stops) {
    if (isExactFocalStopMatch(stop, activeRoute)) {
      return stop;
    }
  }
  LensRoute? firstOnCamera;
  LensRoute? highestBelowOrEqualOnCamera;
  final activeFocal = activeRoute.framedFocalMm;
  for (final stop in stops) {
    if (stop.physicalCameraId != activeRoute.physicalCameraId) {
      continue;
    }
    firstOnCamera ??= stop;
    if (stop.framedFocalMm <=
        activeFocal * (_unscaledCrop + continuousExactStopRelativeTolerance)) {
      highestBelowOrEqualOnCamera = stop;
    }
  }
  if (highestBelowOrEqualOnCamera != null || firstOnCamera != null) {
    return highestBelowOrEqualOnCamera ?? firstOnCamera;
  }
  LensRoute nearest = stops.first;
  var bestLogDist = double.infinity;
  for (final stop in stops) {
    if (stop.framedFocalMm <= 0.0 || activeFocal <= 0.0) {
      continue;
    }
    final dist = math.log(stop.framedFocalMm / activeFocal).abs();
    if (dist < bestLogDist) {
      bestLogDist = dist;
      nearest = stop;
    }
  }
  return nearest;
}

/// Default full-frame 35mm circle of confusion in millimeters (`S5`).
const double defaultCircleOfConfusionMm = 0.029;

/// Default lens aperture f-number (`ƒ/1.8` on Calibration Bench) when hardware does not report aperture (`S5`, `B10`).
const double defaultApertureFNumber = AppConstants.defaultBenchApertureFNumber;

/// Conversion factor from millimeters to meters (`S5`).
const double mmPerMeter = 1000.0;

/// Minimum clamped near-focus distance in meters (`S5`).
const double minDoFNearDistanceM = 0.05;

/// Minimum clamped manual focus distance in meters (`S5`).
const double minManualFocusDistanceM = 0.1;

/// Maximum clamped manual focus distance in meters (`S5`).
const double maxManualFocusDistanceM = 100.0;

/// Focus-distance threshold in meters at or above which focus is treated as optical infinity (`∞`, `0.0 D`).
const double infinityFocusThresholdM = 99.5;

/// Minimum exposure compensation bias in EV stops (`S5`).
const double minHudExposureBiasEv = -3.0;

/// Maximum exposure compensation bias in EV stops (`S5`).
const double maxHudExposureBiasEv = 3.0;

/// Third-stop divisor for EV drag steps (`S5`).
const double evThirdStopDivisor = 3.0;

/// Pinch-in scale threshold to step to the next longer reachable focal preset (`S3`).
const double pinchStepLongerThreshold = 1.08;

/// Pinch-out scale threshold to step to the next wider reachable focal preset (`S3`).
const double pinchStepWiderThreshold = 0.92;

/// Gyro angular motion threshold (`rad/s`) for triggering the camera shake warning (`S5`).
const double gyroShakeMotionThresholdRadPerSec = 0.15;

/// Reciprocal focal multiplier (`2.0`) for the `1 / (2 * equivalentFocal)` shake rule (`S5`).
const double reciprocalFocalShakeMultiplier = 2.0;

/// Default metering box half-size as a fraction of the sensor (`S5`).
const double defaultMeteringRegionHalfSizeNorm = 0.06;

/// Minimum pinpoint metering box half-size as a fraction of the sensor when zoomed in (`S5`).
const double minMeteringRegionHalfSizeNorm = 0.015;

/// Maximum digital crop factor clamp (`16.0`) when scaling metering regions or bench coordinates (`S5`).
const double maxMeteringCropFactorClamp = 16.0;

/// Normalized bounds (`[0.30, 0.70]`) of the central rangefinder sharpness patch and central subject (`S5`).
const double centralSharpnessPatchMinNorm = 0.30;
const double centralSharpnessPatchMaxNorm = 0.70;

/// Synthetic Calibration Bench scene depth tiers and normalized foreground/midground subject bounds (`S5`).
/// Evaluates the Calibration Bench synthetic scene depth in meters (`1.2 m` foreground,
/// `2.5 m` midground, `4.5 m` background) at [normalizedPoint] for [scene] in Rust (`S5`).
double sampleSyntheticSceneDepthMeters(
  SyntheticScenePreset scene,
  Offset normalizedPoint,
) =>
    rust_viewfinder.sampleSyntheticSceneDepthM(
      scene: scene,
      uNorm: normalizedPoint.dx.clamp(0.0, 1.0),
      vNorm: normalizedPoint.dy.clamp(0.0, 1.0),
    );

/// Default fallback 35mm-equivalent focal length in millimeters when lens metadata is invalid (`S5`).
const double defaultFallbackEquivalentFocalMm = 35.0;

/// Default normalized box span (`0.22`) for initial subject-tracking bounding boxes (`S5`).
const double defaultAfTrackingBoxSpanNorm = 0.22;

/// Minimum normalized center shift (`0.008`) before dispatching a new continuous-AF region to the HAL (`S5`).
const double afTrackingHardwareDispatchDeltaThresholdNorm = 0.008;

/// Fallback minimum manual sensor exposure time in nanoseconds (`1/8000 s`) when hardware reports no range (`S5`).
const int defaultMinManualExposureTimeNs = 125000;

/// Nanoseconds per second (`1,000,000,000`) for shutter-speed conversions (`S5`).
const int nanosecondsPerSecond = 1000000000;

/// Neutral midpoint in normalized `[0.0, 1.0]` coordinates (`S5`).
const double _halfNorm = 0.5;

/// Focus distance scale display mode derived from HAL `LENS_INFO_FOCUS_DISTANCE_CALIBRATION` (`S5`).
enum FocusScaleMode {
  metric(label: 'm'),
  relative(label: 'REL');

  const FocusScaleMode({required this.label});

  final String label;

  /// Resolves [FocusScaleMode] from the hardware [FocusScaleCalibration] flag (`S5`).
  static FocusScaleMode fromCalibration(FocusScaleCalibration cal) =>
      cal == FocusScaleCalibration.uncalibrated ? relative : metric;
}

/// Focus loupe punch-in magnification while turning the `MF` dial (`S5`).
enum FocusLoupeMagnification {
  off(scale: 1.0, label: '1×'),
  x5(scale: 5.0, label: '5×'),
  x10(scale: 10.0, label: '10×');

  const FocusLoupeMagnification({
    required this.scale,
    required this.label,
  });

  final double scale;
  final String label;

  /// Toggles between `5×` and `10×` punch-in while the `MF` dial is active.
  FocusLoupeMagnification get toggledActiveMagnification =>
      this == x10 ? x5 : x10;
}

/// Thin-lens depth-of-field and hyperfocal zone calculated from real focal length,
/// aperture, and focus distance (`S5`).
final class DepthOfFieldZone {
  const DepthOfFieldZone({
    required this.nearLimitM,
    required this.farLimitM,
    required this.hyperfocalDistanceM,
  });

  /// Default initial DoF zone for a 35mm f/2.0 lens focused at the default 1.2 m.
  static const DepthOfFieldZone initial35mm = DepthOfFieldZone(
    nearLimitM: 1.14,
    farLimitM: 1.27,
    hyperfocalDistanceM: 21.16,
  );

  final double nearLimitM;
  final double farLimitM;
  final double hyperfocalDistanceM;

  /// Compact zone-focusing scale label (`1.8–4.2 m` or `2.1 m–∞`).
  String get summaryLabel {
    if (farLimitM.isInfinite) {
      return '${nearLimitM.toStringAsFixed(1)} m–∞';
    }
    final decimals = (farLimitM - nearLimitM).abs() < 0.15 ? 2 : 1;
    final nearText = nearLimitM.toStringAsFixed(decimals);
    final farText = farLimitM.toStringAsFixed(decimals);
    if (nearText == farText) {
      return '$nearText m';
    }
    return '$nearText–$farText m';
  }

  /// Computes physical-sensor thin-lens depth of field (`c = sqrt(w² + h²) / 1500.0`) (`B8`),
  /// delegating directly to Rust SSOT `computeThinLensDof`.
  static DepthOfFieldZone computeForSensor({
    required double focusDistanceM,
    required double apertureFNumber,
    required double focalLengthMm,
    required double sensorWidthMm,
    required double sensorHeightMm,
  }) {
    final safeFocalMm = focalLengthMm.isFinite && focalLengthMm > 0.5
        ? focalLengthMm
        : LayoutConstants.defaultMainCameraFocalMm;
    final safeAperture = apertureFNumber.isFinite && apertureFNumber > 0.5
        ? apertureFNumber
        : defaultApertureFNumber;
    final safeSensorW = sensorWidthMm.isFinite && sensorWidthMm > 0.0
        ? sensorWidthMm
        : AppConstants.fullFrameSensorWidthMm;
    final safeSensorH = sensorHeightMm.isFinite && sensorHeightMm > 0.0
        ? sensorHeightMm
        : AppConstants.fullFrameSensorHeightMm;
    final safeFocusM = !focusDistanceM.isFinite
        ? double.infinity
        : (focusDistanceM <= 0.0 ? minManualFocusDistanceM : focusDistanceM);
    final dof = rust_ssot_camera.computeThinLensDof(
      focalLengthMm: safeFocalMm,
      apertureFNumber: safeAperture,
      focusDistanceM: safeFocusM,
      sensorWidthMm: safeSensorW,
      sensorHeightMm: safeSensorH,
    );
    return DepthOfFieldZone(
      nearLimitM: dof.nearLimitM,
      farLimitM: dof.isFarInfinite ? double.infinity : dof.farLimitM,
      hyperfocalDistanceM: dof.hyperfocalDistanceM,
    );
  }

  /// Computes thin-lens depth of field and hyperfocal distance (`H = f^2 / (N * c) + f`).
  static DepthOfFieldZone compute({
    required double focalLengthMm,
    double apertureFNumber = defaultApertureFNumber,
    required double focusDistanceM,
    double circleOfConfusionMm = defaultCircleOfConfusionMm,
    double? sensorWidthMm,
    double? sensorHeightMm,
  }) {
    if (sensorWidthMm != null &&
        sensorHeightMm != null &&
        sensorWidthMm > 0.0 &&
        sensorHeightMm > 0.0) {
      return computeForSensor(
        focusDistanceM: focusDistanceM,
        apertureFNumber: apertureFNumber,
        focalLengthMm: focalLengthMm,
        sensorWidthMm: sensorWidthMm,
        sensorHeightMm: sensorHeightMm,
      );
    }
    final safeCocMm = circleOfConfusionMm > 0.001
        ? circleOfConfusionMm
        : defaultCircleOfConfusionMm;
    final fullFrameDiag = math.sqrt(
      AppConstants.fullFrameSensorWidthMm *
              AppConstants.fullFrameSensorWidthMm +
          AppConstants.fullFrameSensorHeightMm *
              AppConstants.fullFrameSensorHeightMm,
    );
    final scale = (safeCocMm * AppConstants.cocDiagonalDivisor) / fullFrameDiag;
    return computeForSensor(
      focusDistanceM: focusDistanceM,
      apertureFNumber: apertureFNumber,
      focalLengthMm: focalLengthMm,
      sensorWidthMm: AppConstants.fullFrameSensorWidthMm * scale,
      sensorHeightMm: AppConstants.fullFrameSensorHeightMm * scale,
    );
  }

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is DepthOfFieldZone &&
          nearLimitM == other.nearLimitM &&
          farLimitM == other.farLimitM &&
          hyperfocalDistanceM == other.hyperfocalDistanceM;

  @override
  int get hashCode => Object.hash(nearLimitM, farLimitM, hyperfocalDistanceM);
}

/// Immutable HUD state for S3 physical lens routing and S5 focus/exposure controls.
final class FocusExposureHudState {
  const FocusExposureHudState({
    this.focusReticleNormalized,
    this.afLocked = false,
    this.afFailed = false,
    this.aeAfLocked = false,
    this.hardwareAfState = HardwareAfState.inactive,
    this.focusTapSequence = 0,
    this.halFocusDistanceM,
    this.exposureBiasEv = 0.0,
    this.focusScale = FocusScaleMode.metric,
    this.activeLoupe = FocusLoupeMagnification.off,
    this.isMfDialActive = false,
    this.loupeCenterNormalized = const Offset(_halfNorm, _halfNorm),
    this.dofZone = DepthOfFieldZone.initial35mm,
    this.cameraShakeWarning = false,
    this.activePhysicalCameraId,
    this.darkroomOneToOneLoupeActive = false,
    this.darkroomLoupeNormalized = const Offset(_halfNorm, _halfNorm),
    this.lastMappedSensorRegion,
    this.afTrackingMode = AfTrackingMode.off,
    this.trackedSubject,
    this.trackingAnchorNormalized,
    this.isPinchZooming = false,
    this.spotMeterOnly = false,
  });

  final Offset? focusReticleNormalized;
  final bool afLocked;
  final bool afFailed;
  final bool aeAfLocked;
  final HardwareAfState hardwareAfState;
  final int focusTapSequence;
  final double? halFocusDistanceM;
  final double exposureBiasEv;
  final FocusScaleMode focusScale;
  final FocusLoupeMagnification activeLoupe;
  final bool isMfDialActive;
  final Offset loupeCenterNormalized;
  final DepthOfFieldZone dofZone;
  final bool cameraShakeWarning;
  final String? activePhysicalCameraId;
  final bool darkroomOneToOneLoupeActive;
  final Offset darkroomLoupeNormalized;
  final SensorRegion? lastMappedSensorRegion;
  final AfTrackingMode afTrackingMode;
  final AfTrackingUpdate? trackedSubject;
  final Offset? trackingAnchorNormalized;
  final bool isPinchZooming;

  /// Whether the active tap reticle represents exposure spot-metering only
  /// (`supportsExposureRegions && !supportsFocusRegions`) on a fixed-focus lens.
  final bool spotMeterOnly;

  /// Canonical screen-space `[0..1]` center magnified by `FocusLoupeWindowWidget`:
  /// prefers active `focusReticleNormalized`, else locked `trackedSubject` center,
  /// else `loupeCenterNormalized` (`(0.5, 0.5)` by default).
  Offset get effectiveLoupeCenterNormalized {
    final reticle = focusReticleNormalized;
    if (reticle != null) {
      return reticle;
    }
    final tracked = trackedSubject;
    if (tracked != null && tracked.trackingLocked) {
      return Offset(tracked.centerXNorm, tracked.centerYNorm);
    }
    return loupeCenterNormalized;
  }

  /// True when an active tap-to-focus reticle or locked tracked subject box
  /// intersects the central `[0.30..0.70]` horizontal and vertical region
  /// where the electronic horizon / plumb spirit level renders.
  bool overlapsCentralHorizonRegion({required bool isAutoFocus}) {
    const minN = LayoutConstants.centralHorizonClearanceMinNorm;
    const maxN = LayoutConstants.centralHorizonClearanceMaxNorm;
    final reticle = focusReticleNormalized;
    if (reticle != null &&
        reticle.dx >= minN &&
        reticle.dx <= maxN &&
        reticle.dy >= minN &&
        reticle.dy <= maxN) {
      return true;
    }
    final tracked = trackedSubject;
    if (isAutoFocus &&
        afTrackingMode.isEnabled &&
        tracked != null &&
        tracked.trackingLocked &&
        tracked.rightNorm >= minN &&
        tracked.leftNorm <= maxN &&
        tracked.bottomNorm >= minN &&
        tracked.topNorm <= maxN) {
      return true;
    }
    return false;
  }

  FocusExposureHudState copyWith({
    Offset? focusReticleNormalized,
    bool clearFocusReticle = false,
    bool? afLocked,
    bool? afFailed,
    bool? aeAfLocked,
    HardwareAfState? hardwareAfState,
    int? focusTapSequence,
    double? halFocusDistanceM,
    bool clearHalFocusDistance = false,
    double? exposureBiasEv,
    FocusScaleMode? focusScale,
    FocusLoupeMagnification? activeLoupe,
    bool? isMfDialActive,
    Offset? loupeCenterNormalized,
    DepthOfFieldZone? dofZone,
    bool? cameraShakeWarning,
    String? activePhysicalCameraId,
    bool? darkroomOneToOneLoupeActive,
    Offset? darkroomLoupeNormalized,
    SensorRegion? lastMappedSensorRegion,
    bool clearLastMappedSensorRegion = false,
    AfTrackingMode? afTrackingMode,
    AfTrackingUpdate? trackedSubject,
    bool clearTrackedSubject = false,
    Offset? trackingAnchorNormalized,
    bool clearTrackingAnchor = false,
    bool? isPinchZooming,
    bool? spotMeterOnly,
  }) {
    return FocusExposureHudState(
      focusReticleNormalized: clearFocusReticle
          ? null
          : (focusReticleNormalized ?? this.focusReticleNormalized),
      afLocked: afLocked ?? this.afLocked,
      afFailed: afFailed ?? this.afFailed,
      aeAfLocked: aeAfLocked ?? this.aeAfLocked,
      hardwareAfState: hardwareAfState ?? this.hardwareAfState,
      focusTapSequence: focusTapSequence ?? this.focusTapSequence,
      halFocusDistanceM: clearHalFocusDistance
          ? null
          : (halFocusDistanceM ?? this.halFocusDistanceM),
      exposureBiasEv: exposureBiasEv ?? this.exposureBiasEv,
      focusScale: focusScale ?? this.focusScale,
      activeLoupe: activeLoupe ?? this.activeLoupe,
      isMfDialActive: isMfDialActive ?? this.isMfDialActive,
      loupeCenterNormalized:
          loupeCenterNormalized ?? this.loupeCenterNormalized,
      dofZone: dofZone ?? this.dofZone,
      cameraShakeWarning: cameraShakeWarning ?? this.cameraShakeWarning,
      activePhysicalCameraId:
          activePhysicalCameraId ?? this.activePhysicalCameraId,
      darkroomOneToOneLoupeActive:
          darkroomOneToOneLoupeActive ?? this.darkroomOneToOneLoupeActive,
      darkroomLoupeNormalized:
          darkroomLoupeNormalized ?? this.darkroomLoupeNormalized,
      lastMappedSensorRegion: clearLastMappedSensorRegion
          ? null
          : (lastMappedSensorRegion ?? this.lastMappedSensorRegion),
      afTrackingMode: afTrackingMode ?? this.afTrackingMode,
      trackedSubject:
          clearTrackedSubject ? null : (trackedSubject ?? this.trackedSubject),
      trackingAnchorNormalized: clearTrackingAnchor
          ? null
          : (trackingAnchorNormalized ?? this.trackingAnchorNormalized),
      isPinchZooming: isPinchZooming ?? this.isPinchZooming,
      spotMeterOnly:
          clearFocusReticle ? false : (spotMeterOnly ?? this.spotMeterOnly),
    );
  }
}
