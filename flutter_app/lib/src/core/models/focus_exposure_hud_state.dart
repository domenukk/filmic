import 'dart:ui';

import '../../rust/capture/lens.dart';
import '../../rust/capture/view_transform.dart';
import '../../services/hardware_camera_models.dart';

export '../../rust/api/capture.dart' show mapViewPointToSensor;
export '../../rust/capture/view_transform.dart';

/// Alias accessor so `LensRoute.physicalCamera` and `LensRoute.physicalCameraId` are both available (`S3`).
extension LensRoutePhysicalCameraAliasX on LensRoute {
  String get physicalCamera => physicalCameraId;
}

/// Default full-frame 35mm circle of confusion in millimeters (`S5`).
const double defaultCircleOfConfusionMm = 0.029;

/// Default lens aperture f-number when hardware does not report variable aperture (`S5`).
const double defaultApertureFNumber = 2.0;

/// Conversion factor from millimeters to meters (`S5`).
const double mmPerMeter = 1000.0;

/// Minimum clamped near-focus distance in meters (`S5`).
const double minDoFNearDistanceM = 0.05;

/// Minimum clamped manual focus distance in meters (`S5`).
const double minManualFocusDistanceM = 0.1;

/// Maximum clamped manual focus distance in meters (`S5`).
const double maxManualFocusDistanceM = 100.0;

/// Minimum exposure compensation bias in EV stops (`S5`).
const double minHudExposureBiasEv = -3.0;

/// Maximum exposure compensation bias in EV stops (`S5`).
const double maxHudExposureBiasEv = 3.0;

/// Third-stop divisor for EV drag steps (`S5`).
const double evThirdStopDivisor = 3.0;

/// Pinch-in scale threshold to step to the next longer reachable focal preset (`S3`).
const double pinchStepLongerThreshold = 1.15;

/// Pinch-out scale threshold to step to the next wider reachable focal preset (`S3`).
const double pinchStepWiderThreshold = 0.85;

/// Gyro angular motion threshold (`rad/s`) for triggering the camera shake warning (`S5`).
const double gyroShakeMotionThresholdRadPerSec = 0.15;

/// Reciprocal focal multiplier (`2.0`) for the `1 / (2 * equivalentFocal)` shake rule (`S5`).
const double reciprocalFocalShakeMultiplier = 2.0;

/// Default metering box half-size as a fraction of the sensor (`S5`).
const double defaultMeteringRegionHalfSizeNorm = 0.06;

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

  /// Toggles between `5×` and `10×` punch-in while the `MF` loupe is active.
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

  /// Default initial DoF zone for a 35mm f/2.0 lens focused at 2.4 m.
  static const DepthOfFieldZone initial35mm = DepthOfFieldZone(
    nearLimitM: 2.0,
    farLimitM: 3.0,
    hyperfocalDistanceM: 21.2,
  );

  final double nearLimitM;
  final double farLimitM;
  final double hyperfocalDistanceM;

  /// Compact zone-focusing badge label (`sharp 1.8–4.2m` or `sharp 2.1m–∞`).
  String get summaryLabel => farLimitM.isInfinite
      ? 'sharp ${nearLimitM.toStringAsFixed(1)}m–∞'
      : 'sharp ${nearLimitM.toStringAsFixed(1)}–${farLimitM.toStringAsFixed(1)}m';

  /// Computes thin-lens depth of field and hyperfocal distance (`H = f^2 / (N * c) + f`).
  static DepthOfFieldZone compute({
    required double focalLengthMm,
    double apertureFNumber = defaultApertureFNumber,
    required double focusDistanceM,
    double circleOfConfusionMm = defaultCircleOfConfusionMm,
  }) {
    final safeFocalMm = focalLengthMm > 1.0 ? focalLengthMm : 35.0;
    final safeAperture =
        apertureFNumber > 0.5 ? apertureFNumber : defaultApertureFNumber;
    final safeCocMm = circleOfConfusionMm > 0.001
        ? circleOfConfusionMm
        : defaultCircleOfConfusionMm;
    final safeFocusM = focusDistanceM.clamp(
      minManualFocusDistanceM,
      maxManualFocusDistanceM,
    );

    final hyperfocalMm =
        (safeFocalMm * safeFocalMm) / (safeAperture * safeCocMm) + safeFocalMm;
    final hyperfocalM = hyperfocalMm / mmPerMeter;
    final focusMm = safeFocusM * mmPerMeter;

    final nearMm = (hyperfocalMm * focusMm) /
        (hyperfocalMm + (focusMm - safeFocalMm).clamp(0.0, double.infinity));
    final nearM = (nearMm / mmPerMeter).clamp(minDoFNearDistanceM, safeFocusM);

    final double farM;
    if (focusMm >= hyperfocalMm) {
      farM = double.infinity;
    } else {
      final denom = hyperfocalMm - (focusMm - safeFocalMm);
      farM = denom <= 1.0
          ? double.infinity
          : (hyperfocalMm * focusMm) / denom / mmPerMeter;
    }

    return DepthOfFieldZone(
      nearLimitM: nearM,
      farLimitM: farM,
      hyperfocalDistanceM: hyperfocalM,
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
  int get hashCode =>
      Object.hash(nearLimitM, farLimitM, hyperfocalDistanceM);
}

/// Immutable HUD state for S3 physical lens routing and S5 focus/exposure controls.
final class FocusExposureHudState {
  const FocusExposureHudState({
    this.focusReticleNormalized,
    this.afLocked = false,
    this.aeAfLocked = false,
    this.halFocusDistanceM,
    this.exposureBiasEv = 0.0,
    this.focusScale = FocusScaleMode.metric,
    this.activeLoupe = FocusLoupeMagnification.off,
    this.isMfDialActive = false,
    this.dofZone = DepthOfFieldZone.initial35mm,
    this.cameraShakeWarning = false,
    this.activePhysicalCameraId,
    this.darkroomOneToOneLoupeActive = false,
    this.darkroomLoupeNormalized = const Offset(_halfNorm, _halfNorm),
    this.lastMappedSensorRegion,
  });

  final Offset? focusReticleNormalized;
  final bool afLocked;
  final bool aeAfLocked;
  final double? halFocusDistanceM;
  final double exposureBiasEv;
  final FocusScaleMode focusScale;
  final FocusLoupeMagnification activeLoupe;
  final bool isMfDialActive;
  final DepthOfFieldZone dofZone;
  final bool cameraShakeWarning;
  final String? activePhysicalCameraId;
  final bool darkroomOneToOneLoupeActive;
  final Offset darkroomLoupeNormalized;
  final SensorRegion? lastMappedSensorRegion;

  FocusExposureHudState copyWith({
    Offset? focusReticleNormalized,
    bool clearFocusReticle = false,
    bool? afLocked,
    bool? aeAfLocked,
    double? halFocusDistanceM,
    bool clearHalFocusDistance = false,
    double? exposureBiasEv,
    FocusScaleMode? focusScale,
    FocusLoupeMagnification? activeLoupe,
    bool? isMfDialActive,
    DepthOfFieldZone? dofZone,
    bool? cameraShakeWarning,
    String? activePhysicalCameraId,
    bool? darkroomOneToOneLoupeActive,
    Offset? darkroomLoupeNormalized,
    SensorRegion? lastMappedSensorRegion,
  }) {
    return FocusExposureHudState(
      focusReticleNormalized: clearFocusReticle
          ? null
          : (focusReticleNormalized ?? this.focusReticleNormalized),
      afLocked: afLocked ?? this.afLocked,
      aeAfLocked: aeAfLocked ?? this.aeAfLocked,
      halFocusDistanceM: clearHalFocusDistance
          ? null
          : (halFocusDistanceM ?? this.halFocusDistanceM),
      exposureBiasEv: exposureBiasEv ?? this.exposureBiasEv,
      focusScale: focusScale ?? this.focusScale,
      activeLoupe: activeLoupe ?? this.activeLoupe,
      isMfDialActive: isMfDialActive ?? this.isMfDialActive,
      dofZone: dofZone ?? this.dofZone,
      cameraShakeWarning: cameraShakeWarning ?? this.cameraShakeWarning,
      activePhysicalCameraId:
          activePhysicalCameraId ?? this.activePhysicalCameraId,
      darkroomOneToOneLoupeActive:
          darkroomOneToOneLoupeActive ?? this.darkroomOneToOneLoupeActive,
      darkroomLoupeNormalized:
          darkroomLoupeNormalized ?? this.darkroomLoupeNormalized,
      lastMappedSensorRegion:
          lastMappedSensorRegion ?? this.lastMappedSensorRegion,
    );
  }
}
