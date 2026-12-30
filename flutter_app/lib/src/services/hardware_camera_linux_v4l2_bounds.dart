import '../rust/api/framing_and_limits.dart';
import '../rust/frb_generated.dart';
import 'hardware_camera_channel.dart';
import 'hardware_camera_models.dart';

/// Typed argument keys for Linux V4L2 auto-exposure guardrails (`S31.2`).
abstract final class LinuxV4l2GuardrailArg {
  static const String minIso = HardwareCameraArg.minIso;
  static const String maxIso = HardwareCameraArg.maxIso;
  static const String minExposureTimeNs = HardwareCameraArg.minExposureTimeNs;
  static const String maxExposureTimeNs = HardwareCameraArg.maxExposureTimeNs;
  static const String slowestShutterSeconds =
      HardwareCameraArg.slowestShutterSeconds;
  static const String fastestShutterSeconds =
      HardwareCameraArg.fastestShutterSeconds;
  static const String enforceReciprocalShutter =
      HardwareCameraArg.enforceReciprocalShutter;
  static const String reciprocalSafetyFactor =
      HardwareCameraArg.reciprocalSafetyFactor;
  static const String effectiveFocalLengthMm =
      HardwareCameraArg.effectiveFocalLengthMm;
}

/// Active auto-exposure guardrail bounds (`V4L2_CID_ISO_SENSITIVITY` and
/// `V4L2_CID_EXPOSURE_ABSOLUTE`) stored for a Linux V4L2 camera device (`S31.2`).
final class V4l2AutoExposureBounds {
  const V4l2AutoExposureBounds({
    this.minExposureTimeNs = 0,
    this.maxExposureTimeNs = 0,
    this.minIso = 0,
    this.maxIso = 0,
  });

  static const V4l2AutoExposureBounds unrestricted = V4l2AutoExposureBounds();

  static const double _nanosecondsPerSecond = 1e9;
  static const double _minReciprocalFocalMm = 1.0;
  static const double _defaultFocalLengthMm = 28.0;
  static const double _minReciprocalSafetyFactor = 0.25;
  static const double _defaultReciprocalSafetyFactor = 1.0;

  /// Anti-chatter hysteresis margin (`12%`) required before a clamped bounded-AE
  /// session releases back to continuous V4L2 auto-exposure (`S31.2`).
  static const double clampReleaseHysteresisRatio = 0.12;
  static const int _nanosPerHundredMicros = 100000;
  static const int v4l2MinExposure100Us = 1;
  static const int v4l2MaxExposure100Us = 100000;
  static const int v4l2MinIso = IsoRange.engineMinIso;
  static const int v4l2MaxIso = IsoRange.engineMaxIso;

  final int minExposureTimeNs;
  final int maxExposureTimeNs;
  final int minIso;
  final int maxIso;

  bool get isActive =>
      minExposureTimeNs > 0 ||
      maxExposureTimeNs > 0 ||
      minIso > 0 ||
      maxIso > 0;

  int get effectiveMinExposure100Us => minExposureTimeNs > 0
      ? (minExposureTimeNs ~/ _nanosPerHundredMicros).clamp(
          v4l2MinExposure100Us,
          v4l2MaxExposure100Us,
        )
      : v4l2MinExposure100Us;

  int get effectiveMaxExposure100Us => maxExposureTimeNs > 0
      ? (maxExposureTimeNs ~/ _nanosPerHundredMicros).clamp(
          effectiveMinExposure100Us,
          v4l2MaxExposure100Us,
        )
      : v4l2MaxExposure100Us;

  int get effectiveMinIso =>
      minIso > 0 ? minIso.clamp(v4l2MinIso, v4l2MaxIso) : v4l2MinIso;

  int get effectiveMaxIso =>
      maxIso > 0 ? maxIso.clamp(effectiveMinIso, v4l2MaxIso) : v4l2MaxIso;

  factory V4l2AutoExposureBounds.fromChannelArguments(
    Map<Object?, Object?> args,
  ) {
    final fastestS = _posDouble(
      args[LinuxV4l2GuardrailArg.fastestShutterSeconds],
    );
    final slowestS = _posDouble(
      args[LinuxV4l2GuardrailArg.slowestShutterSeconds],
    );
    var minExpNs = parseNonNegativeInt(
      args[LinuxV4l2GuardrailArg.minExposureTimeNs],
    );
    if (minExpNs <= 0 && fastestS > 0.0) {
      minExpNs = (fastestS * _nanosecondsPerSecond).round();
    }
    var maxExpNs = parseNonNegativeInt(
      args[LinuxV4l2GuardrailArg.maxExposureTimeNs],
    );
    if (maxExpNs <= 0 && slowestS > 0.0) {
      maxExpNs = (slowestS * _nanosecondsPerSecond).round();
    }
    if (args[LinuxV4l2GuardrailArg.enforceReciprocalShutter] == true) {
      final focalRaw = _posDouble(
        args[LinuxV4l2GuardrailArg.effectiveFocalLengthMm],
      );
      final safetyRaw = _posDouble(
        args[LinuxV4l2GuardrailArg.reciprocalSafetyFactor],
      );
      final focalMm = focalRaw > 0.0 ? focalRaw : _defaultFocalLengthMm;
      final safety = safetyRaw > 0.0
          ? safetyRaw.clamp(_minReciprocalSafetyFactor, double.infinity)
          : _defaultReciprocalSafetyFactor;
      final denom = (focalMm * safety).clamp(
        _minReciprocalFocalMm,
        double.infinity,
      );
      final reciprocalNs = (_nanosecondsPerSecond / denom).round();
      if (maxExpNs <= 0 || reciprocalNs < maxExpNs) {
        maxExpNs = reciprocalNs;
      }
    }
    return V4l2AutoExposureBounds(
      minExposureTimeNs: minExpNs,
      maxExposureTimeNs: maxExpNs,
      minIso: parseNonNegativeInt(args[LinuxV4l2GuardrailArg.minIso]),
      maxIso: parseNonNegativeInt(args[LinuxV4l2GuardrailArg.maxIso]),
    );
  }

  static int parseNonNegativeInt(Object? raw) =>
      (raw is num && raw.isFinite && raw > 0)
      ? (raw is int ? raw : raw.round())
      : 0;

  static double _posDouble(Object? raw) =>
      (raw is num && raw.isFinite && raw > 0.0) ? raw.toDouble() : 0.0;

  /// Evaluates whether a clamped exposure session has returned within safe
  /// guardrail bounds (with anti-chatter [hysteresisRatio]) and can release back to auto.
  bool evaluateClampedAeRelease({
    required int meteredExposureTimeNs,
    required int meteredIso,
    double hysteresisRatio = clampReleaseHysteresisRatio,
  }) {
    if (!isActive) return true;
    final m100Us = (meteredExposureTimeNs ~/ _nanosPerHundredMicros).clamp(
      v4l2MinExposure100Us,
      v4l2MaxExposure100Us,
    );
    final (min100, max100) = (
      effectiveMinExposure100Us,
      effectiveMaxExposure100Us,
    );
    final (loIso, hiIso) = (effectiveMinIso, effectiveMaxIso);
    final (hPlus, hMinus) = (1.0 + hysteresisRatio, 1.0 - hysteresisRatio);
    return !(minExposureTimeNs > 0 &&
            min100 < v4l2MaxExposure100Us &&
            m100Us < (min100 * hPlus).ceil()) &&
        !(maxExposureTimeNs > 0 &&
            max100 > v4l2MinExposure100Us &&
            m100Us > (max100 * hMinus).floor()) &&
        !(minIso > 0 &&
            loIso < v4l2MaxIso &&
            meteredIso < (loIso * hPlus).ceil()) &&
        !(maxIso > 0 &&
            hiIso > v4l2MinIso &&
            meteredIso > (hiIso * hMinus).floor());
  }

  /// Clamps `(meteredExposureTimeNs, meteredIso)` via Rust [solveBoundedAutoExposure]
  /// (`filmic_engine` SSOT) to `V4L2_CID_EXPOSURE_ABSOLUTE` and `V4L2_CID_ISO_SENSITIVITY`.
  V4l2ExposureStatus enforceBoundedExposure({
    required int meteredExposureTimeNs,
    required int meteredIso,
  }) {
    final safeNs = meteredExposureTimeNs > 0
        ? meteredExposureTimeNs
        : _nanosPerHundredMicros;
    final m100Us = (safeNs ~/ _nanosPerHundredMicros).clamp(
      v4l2MinExposure100Us,
      v4l2MaxExposure100Us,
    );
    final mIso = meteredIso.clamp(v4l2MinIso, v4l2MaxIso);
    if (!isActive) {
      return V4l2ExposureStatus(
        exposureTimeNs: m100Us * _nanosPerHundredMicros,
        exposure100Us: m100Us,
        iso: mIso,
        clampedExposure: false,
        clampedIso: false,
      );
    }
    if (RustLib.instance.initialized) {
      final solved = solveBoundedAutoExposure(
        metered: MeteredExposureInput(
          shutterS: (m100Us * _nanosPerHundredMicros) / _nanosecondsPerSecond,
          iso: mIso,
          focalLengthMm: _defaultFocalLengthMm,
        ),
        sensor: const SensorExposureCapabilities(
          minShutterS:
              (v4l2MinExposure100Us * _nanosPerHundredMicros) /
              _nanosecondsPerSecond,
          maxShutterS:
              (v4l2MaxExposure100Us * _nanosPerHundredMicros) /
              _nanosecondsPerSecond,
          minIso: v4l2MinIso,
          maxIso: v4l2MaxIso,
        ),
        limits: AutoExposureLimits(
          minIso: minIso,
          maxIso: maxIso,
          minShutterSpeedS: maxExposureTimeNs > 0
              ? maxExposureTimeNs / _nanosecondsPerSecond
              : 0.0,
          maxShutterSpeedS: minExposureTimeNs > 0
              ? minExposureTimeNs / _nanosecondsPerSecond
              : 0.0,
        ),
      );
      final solved100Us =
          (solved.exposureTimeNs.toInt() ~/ _nanosPerHundredMicros).clamp(
            effectiveMinExposure100Us,
            effectiveMaxExposure100Us,
          );
      return V4l2ExposureStatus(
        exposureTimeNs: solved100Us * _nanosPerHundredMicros,
        exposure100Us: solved100Us,
        iso: solved.iso.clamp(effectiveMinIso, effectiveMaxIso),
        clampedExposure: solved.clampedShutter,
        clampedIso: solved.clampedIso,
      );
    }
    final c100Us = m100Us.clamp(
      effectiveMinExposure100Us,
      effectiveMaxExposure100Us,
    );
    final cIso = mIso.clamp(effectiveMinIso, effectiveMaxIso);
    return V4l2ExposureStatus(
      exposureTimeNs: c100Us * _nanosPerHundredMicros,
      exposure100Us: c100Us,
      iso: cIso,
      clampedExposure: c100Us != m100Us,
      clampedIso: cIso != mIso,
    );
  }
}

/// Snapshot of queried or bounded V4L2 exposure controls (`S31.2`).
final class V4l2ExposureStatus {
  const V4l2ExposureStatus({
    required this.exposureTimeNs,
    required this.exposure100Us,
    required this.iso,
    required this.clampedExposure,
    required this.clampedIso,
  });

  final int exposureTimeNs;
  final int exposure100Us;
  final int iso;
  final bool clampedExposure;
  final bool clampedIso;

  bool get isClamped => clampedExposure || clampedIso;
}
