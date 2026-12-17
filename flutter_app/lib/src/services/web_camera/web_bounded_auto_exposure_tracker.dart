import '../../rust/api/framing_and_limits.dart';
import '../../rust/api/ssot_camera.dart' as rust_ssot_camera;
import '../hardware_camera_models.dart';

/// Stateful Web `MediaStreamTrack` bounded auto-exposure tracker delegating all
/// exposure-clamping, preview-luma re-metering, and hysteresis-release math to
/// Rust SSOT (`solveWebBoundedAutoExposureStep`) (`S31.2`, `S67.1`).
///
/// Prevents W3C `MediaStreamTrack` self-poisoning when `setAutoExposureLimits`
/// is re-invoked while `exposureMode: 'manual'` is active, and recovers back to
/// `exposureMode: 'continuous'` once live preview luma rises safely inside the
/// active guardrails (with [releaseHysteresisRatio] hysteresis).
final class WebBoundedAutoExposureTracker {
  WebBoundedAutoExposureTracker({
    double initialReferenceLumaY = defaultReferenceLumaY,
  }) : _referenceConvergedLumaY = initialReferenceLumaY;

  static const double nanosecondsPerSecond = 1e9;
  static const double defaultEquivalentFocalMm = 35.0;
  static const double minReciprocalSafetyFactor = 0.25;
  static const double maxReciprocalSafetyFactor = 10.0;
  static const int defaultMeteredExposureNs = 16666667;
  static const int defaultMeteredIso = 200;
  static const int minSensorExposureTimeNs = 100000;
  static const int maxSensorExposureTimeNs = 500000000;
  static const int minSensorIso = IsoRange.engineMinIso;
  static const int maxSensorIso = IsoRange.engineMaxIso;
  static const double defaultReferenceLumaY = 112.0;

  /// Anti-chatter hysteresis margin (`12%`) required before a clamped W3C
  /// `MediaStreamTrack` bounded-AE session releases back to `exposureMode: 'continuous'`.
  static const double releaseHysteresisRatio = 0.12;

  AutoExposureLimits _limits = AutoExposureLimits.unrestricted;
  double _effectiveFocalLengthMm = defaultEquivalentFocalMm;
  bool _boundedActive = false;
  int _unclampedMeteredExposureNs = defaultMeteredExposureNs;
  int _unclampedMeteredIso = defaultMeteredIso;
  int _appliedClampedExposureNs = defaultMeteredExposureNs;
  int _appliedClampedIso = defaultMeteredIso;
  double _referenceConvergedLumaY;

  AutoExposureLimits get limits => _limits;
  double get effectiveFocalLengthMm => _effectiveFocalLengthMm;
  bool get isBoundedActive => _boundedActive;
  int get unclampedMeteredExposureNs => _unclampedMeteredExposureNs;
  int get unclampedMeteredIso => _unclampedMeteredIso;
  int get appliedClampedExposureNs => _appliedClampedExposureNs;
  int get appliedClampedIso => _appliedClampedIso;
  double get referenceConvergedLumaY => _referenceConvergedLumaY;

  /// Updates the active [AutoExposureLimits] and effective `1/f` focal length.
  void configureLimits({
    required int minExposureTimeNs,
    required int maxExposureTimeNs,
    required int minIso,
    required int maxIso,
    double slowestShutterSeconds = 0.0,
    double fastestShutterSeconds = 0.0,
    bool enforceReciprocalShutter = false,
    double reciprocalSafetyFactor = 1.0,
    double effectiveFocalLengthMm = 0.0,
  }) {
    final resolvedMinNs = minExposureTimeNs > 0
        ? minExposureTimeNs
        : (fastestShutterSeconds > 0.0
            ? (fastestShutterSeconds * nanosecondsPerSecond).round()
            : 0);
    var resolvedMaxNs = maxExposureTimeNs > 0
        ? maxExposureTimeNs
        : (slowestShutterSeconds > 0.0
            ? (slowestShutterSeconds * nanosecondsPerSecond).round()
            : 0);
    final safeFactor = reciprocalSafetyFactor.clamp(
      minReciprocalSafetyFactor,
      maxReciprocalSafetyFactor,
    );
    if (enforceReciprocalShutter && effectiveFocalLengthMm > 0.0) {
      final reciprocalNs =
          (nanosecondsPerSecond / (effectiveFocalLengthMm * safeFactor))
              .round();
      resolvedMaxNs = resolvedMaxNs > 0
          ? (reciprocalNs < resolvedMaxNs ? reciprocalNs : resolvedMaxNs)
          : reciprocalNs;
    }
    _effectiveFocalLengthMm = effectiveFocalLengthMm > 0.0
        ? effectiveFocalLengthMm * safeFactor
        : defaultEquivalentFocalMm;
    _limits = AutoExposureLimits(
      minIso: minIso > 0 ? minIso : 0,
      maxIso: maxIso > 0 ? maxIso : 0,
      minShutterSpeedS:
          resolvedMaxNs > 0 ? resolvedMaxNs / nanosecondsPerSecond : 0.0,
      maxShutterSpeedS:
          resolvedMinNs > 0 ? resolvedMinNs / nanosecondsPerSecond : 0.0,
      reciprocalFocalMinShutter: enforceReciprocalShutter,
    );
  }

  /// Clamps `(meteredNs, meteredIso)` against [limits] via Rust [solveBoundedAutoExposure].
  static (int, int) clampBoundedExposureStatic({
    required int meteredNs,
    required int meteredIso,
    required ExposureTimeRange expRange,
    required IsoRange isoRange,
    required AutoExposureLimits limits,
    double focalLengthMm = defaultEquivalentFocalMm,
  }) {
    final sMin =
        expRange.isSupported ? expRange.minNs : minSensorExposureTimeNs;
    final sMax =
        expRange.isSupported ? expRange.maxNs : maxSensorExposureTimeNs;
    final iMin = isoRange.isSupported ? isoRange.minIso : minSensorIso;
    final iMax = isoRange.isSupported ? isoRange.maxIso : maxSensorIso;
    final safeFocalMm =
        focalLengthMm > 0.0 ? focalLengthMm : defaultEquivalentFocalMm;
    final solved = solveBoundedAutoExposure(
      metered: MeteredExposureInput(
        shutterS: meteredNs / nanosecondsPerSecond,
        iso: meteredIso,
        focalLengthMm: safeFocalMm,
      ),
      sensor: SensorExposureCapabilities(
        minShutterS: sMin / nanosecondsPerSecond,
        maxShutterS: sMax / nanosecondsPerSecond,
        minIso: iMin,
        maxIso: iMax,
      ),
      limits: limits,
    );
    return (solved.exposureTimeNs.toInt(), solved.iso);
  }

  /// Clamps `(meteredNs, meteredIso)` using the currently configured [limits].
  (int, int) clampExposure({
    required int meteredNs,
    required int meteredIso,
    required ExposureTimeRange expRange,
    required IsoRange isoRange,
  }) =>
      clampBoundedExposureStatic(
        meteredNs: meteredNs,
        meteredIso: meteredIso,
        expRange: expRange,
        isoRange: isoRange,
        limits: _limits,
        focalLengthMm: _effectiveFocalLengthMm,
      );

  rust_ssot_camera.WebAutoExposureDecision _solveStep({
    required ExposureTimeRange expRange,
    required IsoRange isoRange,
    required int meteredNs,
    required int meteredIso,
    double? measuredLumaY,
  }) =>
      rust_ssot_camera.solveWebBoundedAutoExposureStep(
        input: rust_ssot_camera.WebAutoExposureInput(
          limits: _limits,
          effectiveFocalLengthMm: _effectiveFocalLengthMm,
          sensorMinExposureNs: BigInt.from(
            expRange.isSupported && expRange.minNs > 0 ? expRange.minNs : 0,
          ),
          sensorMaxExposureNs: BigInt.from(
            expRange.maxNs > 0 ? expRange.maxNs : 0,
          ),
          sensorMinIso:
              isoRange.isSupported && isoRange.minIso > 0 ? isoRange.minIso : 0,
          sensorMaxIso: isoRange.maxIso > 0 ? isoRange.maxIso : 0,
          boundedActive: _boundedActive,
          meteredExposureNs: BigInt.from(meteredNs > 0 ? meteredNs : 0),
          meteredIso: meteredIso > 0 ? meteredIso : 0,
          appliedClampedExposureNs: BigInt.from(
            _appliedClampedExposureNs > 0 ? _appliedClampedExposureNs : 0,
          ),
          appliedClampedIso:
              _appliedClampedIso > 0 ? _appliedClampedIso : defaultMeteredIso,
          referenceConvergedLumaY: _referenceConvergedLumaY,
          measuredLumaY: measuredLumaY,
          hysteresisRatio: releaseHysteresisRatio,
        ),
      );

  /// Reconciles active [limits] against the W3C `MediaStreamTrack` via Rust
  /// [rust_ssot_camera.solveWebBoundedAutoExposureStep] without self-poisoning
  /// from manual track settings when [_boundedActive] is `true`.
  Future<bool> reconcileTrackLimits({
    required ExposureTimeRange expRange,
    required IsoRange isoRange,
    required (int, int) Function() readMeteredTrackExposure,
    required Future<bool> Function(int exposureTimeNs, int iso)
        applyManualExposure,
    required Future<bool> Function() restoreContinuousExposure,
  }) async {
    if (expRange.maxNs <= 0 && isoRange.maxIso <= 0) {
      return true;
    }
    final (meteredNs, meteredIso) = (!_boundedActive && _limits.isActive)
        ? readMeteredTrackExposure()
        : (_unclampedMeteredExposureNs, _unclampedMeteredIso);
    final decision = _solveStep(
      expRange: expRange,
      isoRange: isoRange,
      meteredNs: meteredNs,
      meteredIso: meteredIso,
    );
    _unclampedMeteredExposureNs = decision.unclampedMeteredExposureNs.toInt();
    _unclampedMeteredIso = decision.unclampedMeteredIso;
    _referenceConvergedLumaY = decision.nextReferenceConvergedLumaY;
    return switch (decision.action) {
      rust_ssot_camera.WebAutoExposureAction.noChange => true,
      rust_ssot_camera.WebAutoExposureAction.releaseContinuous =>
        _releaseContinuousState(restoreContinuousExposure),
      rust_ssot_camera.WebAutoExposureAction.applyManual =>
        _applyClampedManualState(
          decision.targetExposureNs.toInt(),
          decision.targetIso,
          applyManualExposure,
        ),
    };
  }

  /// Processes a live ungraded preview luma sample (`[0.0, 255.0]`) via Rust
  /// [rust_ssot_camera.solveWebBoundedAutoExposureStep], converging reference
  /// luma in continuous mode and recovering bounded-manual mode when scene
  /// brightness rises safely inside active guardrails.
  Future<bool> onPreviewLumaSampled({
    required double meanLumaY,
    required ExposureTimeRange expRange,
    required IsoRange isoRange,
    required (int, int) Function() readMeteredTrackExposure,
    required Future<bool> Function(int exposureTimeNs, int iso)
        applyManualExposure,
    required Future<bool> Function() restoreContinuousExposure,
  }) async {
    if (!meanLumaY.isFinite || meanLumaY <= 0.0) {
      return false;
    }
    if (expRange.maxNs <= 0 && isoRange.maxIso <= 0) {
      return false;
    }
    final (meteredNs, meteredIso) = (!_boundedActive && _limits.isActive)
        ? readMeteredTrackExposure()
        : (_unclampedMeteredExposureNs, _unclampedMeteredIso);
    final decision = _solveStep(
      expRange: expRange,
      isoRange: isoRange,
      meteredNs: meteredNs,
      meteredIso: meteredIso,
      measuredLumaY: meanLumaY,
    );
    _unclampedMeteredExposureNs = decision.unclampedMeteredExposureNs.toInt();
    _unclampedMeteredIso = decision.unclampedMeteredIso;
    _referenceConvergedLumaY = decision.nextReferenceConvergedLumaY;
    return switch (decision.action) {
      rust_ssot_camera.WebAutoExposureAction.noChange => false,
      rust_ssot_camera.WebAutoExposureAction.releaseContinuous =>
        _releaseContinuousState(restoreContinuousExposure),
      rust_ssot_camera.WebAutoExposureAction.applyManual =>
        _applyClampedManualState(
          decision.targetExposureNs.toInt(),
          decision.targetIso,
          applyManualExposure,
        ),
    };
  }

  Future<bool> _applyClampedManualState(
    int clampedNs,
    int clampedIso,
    Future<bool> Function(int exposureTimeNs, int iso) applyManualExposure,
  ) async {
    final wasBounded = _boundedActive;
    final prevNs = _appliedClampedExposureNs;
    final prevIso = _appliedClampedIso;
    _boundedActive = true;
    _appliedClampedExposureNs = clampedNs;
    _appliedClampedIso = clampedIso;
    final applied = await applyManualExposure(clampedNs, clampedIso);
    if (!applied) {
      _boundedActive = wasBounded;
      _appliedClampedExposureNs = prevNs;
      _appliedClampedIso = prevIso;
    }
    return applied;
  }

  Future<bool> _releaseContinuousState(
    Future<bool> Function() restoreContinuousExposure,
  ) async {
    if (!_boundedActive) {
      return true;
    }
    _boundedActive = false;
    final restored = await restoreContinuousExposure();
    if (!restored) {
      _boundedActive = true;
    }
    return restored;
  }

  /// Stores pre-clamp continuous metered exposure before a bounded still capture.
  void recordUnclampedMeteredExposure({
    required int meteredExposureTimeNs,
    required int meteredIso,
  }) {
    _unclampedMeteredExposureNs = meteredExposureTimeNs;
    _unclampedMeteredIso = meteredIso;
  }

  /// Marks the active track as clamped at `(exposureTimeNs, iso)`.
  void recordAppliedManualClamp({
    required int exposureTimeNs,
    required int iso,
  }) {
    _boundedActive = true;
    _appliedClampedExposureNs = exposureTimeNs;
    _appliedClampedIso = iso;
  }

  /// Clears per-track bounded-manual state while preserving configured [limits].
  void resetTrackState() {
    _boundedActive = false;
    _referenceConvergedLumaY = defaultReferenceLumaY;
  }
}
