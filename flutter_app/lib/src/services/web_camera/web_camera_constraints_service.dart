import 'dart:js_interop';
import 'dart:js_interop_unsafe';

import 'package:flutter/foundation.dart';
import 'package:web/web.dart' as web;

import '../../rust/api/framing_and_limits.dart';
import '../camera_feed_web_interop.dart';
import '../hardware_camera_models.dart';
import 'web_bounded_auto_exposure_tracker.dart';
import 'web_stream_constraints.dart';

/// Probed W3C MediaTrack exposure and focus capabilities for a browser video track.
typedef WebTrackExposureFocusCapabilities = ({
  ExposureTimeRange exposureTimeRangeNs,
  IsoRange isoRange,
  ExposureCompensationRange exposureCompensationRangeStops,
  bool supportsFocusRegions,
  bool supportsExposureRegions,
  bool supportsManualFocus,
  bool supportsAeLock,
  bool supportsAfLock,
  bool supportsTorch,
  double minFocusDistanceDiopters,
});

/// Service managing W3C MediaTrack constraints, focus, exposure, and lens facing on Web.
final class WebCameraConstraintsService {
  const WebCameraConstraintsService();

  static const String modeManual = 'manual';
  static const String modeContinuous = 'continuous';
  static const String modeSingleShot = 'single-shot';
  static const String trackReadyStateLive = 'live';
  static const String keyAdvanced = 'advanced';
  static const String keyPointsOfInterest = 'pointsOfInterest';
  static const String keyExposureCompensation = 'exposureCompensation';
  static const String keyFocusMode = 'focusMode';
  static const String keyExposureMode = 'exposureMode';
  static const String keyWhiteBalanceMode =
      WebCameraConstraintConstants.keyWhiteBalanceMode;
  static const String keyFocusDistance = 'focusDistance';
  static const String keyExposureTime = 'exposureTime';
  static const String keyIso = 'iso';
  static const String keyZoom = 'zoom';
  static const String keyTorch = 'torch';
  static const String keyCoordX = 'x';
  static const String keyCoordY = 'y';

  /// Per W3C MediaStream Image Capture spec, `exposureTime` is expressed in
  /// 100 µs units (`1e-4` seconds = `100,000` nanoseconds).
  static const double nanosPer100Microseconds =
      WebCameraConstraintConstants.nanosPer100Microseconds;
  static const double defaultEvStep =
      WebCameraConstraintConstants.defaultEvStep;
  static const double minFocusDistanceMeters =
      WebCameraConstraintConstants.minFocusDistanceMeters;
  static const double maxFocusDistanceMeters =
      WebCameraConstraintConstants.maxFocusDistanceMeters;
  static const double minNormalizedCoord =
      WebCameraConstraintConstants.minNormalizedCoord;
  static const double maxNormalizedCoord =
      WebCameraConstraintConstants.maxNormalizedCoord;
  static const double centerNormalizedCoord =
      WebCameraConstraintConstants.centerNormalizedCoord;
  static const int minExposureTimeNs =
      WebCameraConstraintConstants.minExposureTimeNs;
  static const int maxExposureTimeNs =
      WebCameraConstraintConstants.maxExposureTimeNs;
  static const int minIsoValue = WebCameraConstraintConstants.minIsoValue;
  static const int maxIsoValue = WebCameraConstraintConstants.maxIsoValue;
  static const String videoInputKind = 'videoinput';
  static const double webCameraFocalLengthMm = 5.18;
  static const double webCameraSensorWidthMm = 6.4;
  static const double webCameraSensorHeightMm = 4.8;
  static const double webCameraEquivalentFocalMm = 28.0;
  static const double webUltraWideFocalLengthMm = 2.59;
  static const double webUltraWideEquivalentFocalMm = 14.0;
  static const double webTeleFocalLengthMm = 12.95;
  static const double webTeleEquivalentFocalMm = 70.0;
  static const double nanosecondsPerSecond = 1e9;
  static const double minReciprocalSafetyFactor = 0.25;
  static const double maxReciprocalSafetyFactor = 10.0;

  static (double, double) _focalSpecForLabel(String labelLower) {
    if (labelLower.contains('ultra') || labelLower.contains('0.5x')) {
      return (webUltraWideFocalLengthMm, webUltraWideEquivalentFocalMm);
    }
    if (labelLower.contains('tele')) {
      return (webTeleFocalLengthMm, webTeleEquivalentFocalMm);
    }
    return (webCameraFocalLengthMm, webCameraEquivalentFocalMm);
  }

  /// Enumerates physical video input devices reported by `navigator.mediaDevices.enumerateDevices()`.
  Future<List<PhysicalCameraSpec>> enumeratePhysicalCameras({
    required String activeCameraId,
    required CameraLensFacing activeFacing,
    required int sensorWidth,
    required int sensorHeight,
    String activeLabel = '',
  }) async {
    PhysicalCameraSpec buildSpec({
      required String cameraId,
      required CameraLensFacing facing,
      required String labelLower,
    }) {
      final (focalMm, equivMm) = _focalSpecForLabel(labelLower);
      return PhysicalCameraSpec(
        cameraId: cameraId,
        lensFacing: facing,
        focalLengthMm: focalMm,
        sensorWidthMm: webCameraSensorWidthMm,
        sensorHeightMm: webCameraSensorHeightMm,
        pixelWidth: sensorWidth,
        pixelHeight: sensorHeight,
        equivalentFocalMm: equivMm,
        hasCalibratedFocalLength: false,
      );
    }

    final specs = <PhysicalCameraSpec>[
      buildSpec(
        cameraId: activeCameraId,
        facing: activeFacing,
        labelLower: activeLabel.toLowerCase(),
      ),
    ];
    try {
      final devices =
          await web.window.navigator.mediaDevices.enumerateDevices().toDart;
      for (final d in devices.toDart) {
        if (d.kind == videoInputKind &&
            d.deviceId.isNotEmpty &&
            d.deviceId != activeCameraId) {
          final labelLower = d.label.toLowerCase();
          final facing = labelLower.contains('front') ||
                  labelLower.contains('user') ||
                  labelLower.contains('facetime')
              ? CameraLensFacing.front
              : CameraLensFacing.back;
          specs.add(
            buildSpec(
              cameraId: d.deviceId,
              facing: facing,
              labelLower: labelLower,
            ),
          );
        }
      }
    } on Object catch (err, stackTrace) {
      debugPrint(
        '[WebCameraConstraintsService] enumerateDevices in probeCapabilities failed: $err\n$stackTrace',
      );
    }
    return List<PhysicalCameraSpec>.unmodifiable(specs);
  }

  JsMediaTrackCapabilities? _safeCapabilities(web.MediaStreamTrack? track) {
    if (track == null) {
      return null;
    }
    try {
      return JsConstraintTrack(track as JSObject).getCapabilities();
    } on Object catch (err, stackTrace) {
      debugPrint(
        '[WebCameraConstraintsService] getCapabilities error: $err\n$stackTrace',
      );
      return null;
    }
  }

  bool _browserSupportsPointsOfInterest() {
    try {
      final raw = web.window.navigator.mediaDevices.getSupportedConstraints();
      final supported = JsMediaTrackSupportedConstraints(raw as JSObject);
      return supported.pointsOfInterest?.toDart == true;
    } on Object catch (err, stackTrace) {
      debugPrint(
        '[WebCameraConstraintsService] getSupportedConstraints error: $err\n$stackTrace',
      );
      return false;
    }
  }

  static Set<String>? _toDartStringSet(JSArray<JSString>? jsList) =>
      jsList?.toDart.map((s) => s.toDart).toSet();

  static bool _hasPositiveMediaSettingsRange(web.MediaSettingsRange? range) =>
      range != null &&
      range.min.isFinite &&
      range.max.isFinite &&
      range.max >= range.min &&
      range.max > 0;

  /// Probes runtime exposure (`exposureTime`, `iso`, `exposureCompensation`, `exposureMode`) and
  /// focus (`focusDistance`, `focusMode`, `pointsOfInterest`) capabilities reported by the browser.
  WebTrackExposureFocusCapabilities probeTrackExposureAndFocus(
    web.MediaStreamTrack track,
  ) {
    final caps = _safeCapabilities(track);
    final exposureTime = caps?.exposureTime;
    final ExposureTimeRange exposureTimeRangeNs =
        _hasPositiveMediaSettingsRange(exposureTime)
            ? ExposureTimeRange(
                minNs: (exposureTime!.min * nanosPer100Microseconds)
                    .round()
                    .clamp(minExposureTimeNs, maxExposureTimeNs),
                maxNs: (exposureTime.max * nanosPer100Microseconds)
                    .round()
                    .clamp(minExposureTimeNs, maxExposureTimeNs),
              )
            : ExposureTimeRange.zero;

    final iso = caps?.iso;
    final IsoRange isoRange = _hasPositiveMediaSettingsRange(iso)
        ? IsoRange(
            minIso: iso!.min.round().clamp(minIsoValue, maxIsoValue),
            maxIso: iso.max.round().clamp(minIsoValue, maxIsoValue),
          )
        : IsoRange.zero;

    final evComp = caps?.exposureCompensation;
    final ExposureCompensationRange evRange = (evComp != null &&
            evComp.min.isFinite &&
            evComp.max.isFinite &&
            evComp.max > evComp.min)
        ? ExposureCompensationRange(
            minEv: evComp.min.toDouble(),
            maxEv: evComp.max.toDouble(),
            stepEv: (evComp.step.isFinite && evComp.step > 0)
                ? evComp.step.toDouble()
                : defaultEvStep,
          )
        : ExposureCompensationRange.zero;

    final focusDist = caps?.focusDistance;
    final focusSupport =
        WebStreamConstraints.evaluateTrackFocusAndRegionSupport(
      browserSupportsPointsOfInterest: _browserSupportsPointsOfInterest(),
      focusModes: _toDartStringSet(caps?.focusMode),
      exposureModes: _toDartStringSet(caps?.exposureMode),
      focusDistanceMin: focusDist?.min,
      focusDistanceMax: focusDist?.max,
      hasManualExposureRange:
          exposureTimeRangeNs.maxNs > 0 || isoRange.maxIso > 0,
    );
    final supportsTorch = caps?.torch?.toDart == true;

    return (
      exposureTimeRangeNs: exposureTimeRangeNs,
      isoRange: isoRange,
      exposureCompensationRangeStops: evRange,
      supportsFocusRegions: focusSupport.supportsFocusRegions,
      supportsExposureRegions: focusSupport.supportsExposureRegions,
      supportsManualFocus: focusSupport.supportsManualFocus,
      supportsAeLock: focusSupport.supportsAeLock,
      supportsAfLock: focusSupport.supportsAfLock,
      supportsTorch: supportsTorch,
      minFocusDistanceDiopters: focusSupport.minFocusDistanceDiopters,
    );
  }

  /// Toggles the W3C `torch` constraint on mobile browser video tracks when supported.
  Future<bool> setTorch(
    web.MediaStreamTrack? track, {
    required bool enabled,
  }) =>
      applyAdvancedConstraint(track, <String, Object?>{keyTorch: enabled});

  /// Applies advanced constraints to [track] by splitting multi-key dicts into
  /// independent single-key `applyConstraints` probes (`AF-15`), so one unsupported
  /// W3C capability never aborts sibling focus/exposure/WB/zoom constraints.
  Future<bool> applyAdvancedConstraint(
    web.MediaStreamTrack? track,
    Map<String, Object?> constraint,
  ) async {
    if (track == null || constraint.isEmpty) {
      return false;
    }
    return WebStreamConstraints.applySplitEntriesIndependently(
      constraint,
      (singleEntry) async {
        final jsConstraint = <String, Object?>{
          keyAdvanced: <Map<String, Object?>>[singleEntry],
        }.jsify();
        await JsConstraintTrack(track as JSObject)
            .applyConstraints(jsConstraint)
            .toDart;
      },
      onRejected: (key, err, stackTrace) {
        debugPrint(
          '[WebCameraConstraintsService] applyConstraints rejected "$key": $err\n$stackTrace',
        );
      },
    );
  }

  /// Applies W3C Image Capture `pointsOfInterest` constraint (and `focusMode` / `exposureMode` `'continuous'` vs `'single-shot'` when supported).
  Future<bool> setFocusMeteringPoint(
    web.MediaStreamTrack? track, {
    required double normX,
    required double normY,
    bool continuousTracking = false,
    bool keepPinnedSingleShot = false,
    bool preserveManualExposure = false,
  }) async {
    if (track == null || track.readyState != trackReadyStateLive) {
      debugPrint(
        '[WebCameraConstraintsService] setFocusMeteringPoint skipped: track inactive',
      );
      return false;
    }
    final trackCaps = probeTrackExposureAndFocus(track);
    if (!trackCaps.supportsFocusRegions && !trackCaps.supportsExposureRegions) {
      debugPrint(
        '[WebCameraConstraintsService] setFocusMeteringPoint skipped: track lacks focus/exposure region capability',
      );
      return false;
    }
    final caps = _safeCapabilities(track);
    final supportedModes = _toDartStringSet(caps?.focusMode);
    final supportedExposureModes = _toDartStringSet(caps?.exposureMode);
    final targetFocusMode = trackCaps.supportsFocusRegions
        ? WebStreamConstraints.resolveFocusModeForTap(
            supportedModes: supportedModes,
            continuousTracking: continuousTracking,
            keepPinnedSingleShot: keepPinnedSingleShot,
          )
        : null;
    final targetExposureMode = trackCaps.supportsExposureRegions
        ? WebStreamConstraints.resolveExposureModeForTap(
            supportedModes: supportedExposureModes,
            continuousTracking: continuousTracking,
            keepPinnedSingleShot: keepPinnedSingleShot,
            preserveManualExposure: preserveManualExposure,
          )
        : null;
    return applyAdvancedConstraint(
      track,
      <String, Object?>{
        keyPointsOfInterest: <Map<String, double>>[
          <String, double>{
            keyCoordX: normX.clamp(minNormalizedCoord, maxNormalizedCoord),
            keyCoordY: normY.clamp(minNormalizedCoord, maxNormalizedCoord),
          },
        ],
        if (targetFocusMode != null) keyFocusMode: targetFocusMode,
        if (targetExposureMode != null) keyExposureMode: targetExposureMode,
      },
    );
  }

  Future<bool> _applyClampedRangeConstraint(
    web.MediaStreamTrack? track, {
    required web.MediaSettingsRange? range,
    required String key,
    required double value,
  }) {
    if (range == null || range.max <= range.min) {
      return Future<bool>.value(false);
    }
    final clamped = value.clamp(range.min.toDouble(), range.max.toDouble());
    return applyAdvancedConstraint(track, <String, Object?>{key: clamped});
  }

  /// Applies W3C Image Capture `exposureCompensation` constraint when supported.
  Future<bool> setExposureBias(
    web.MediaStreamTrack? track,
    double evStops,
  ) =>
      _applyClampedRangeConstraint(
        track,
        range: _safeCapabilities(track)?.exposureCompensation,
        key: keyExposureCompensation,
        value: evStops,
      );

  /// Applies W3C Image Capture `focusMode`, `exposureMode`, and `whiteBalanceMode` lock for supported axes.
  Future<bool> setAeAfLock(
    web.MediaStreamTrack? track, {
    required bool locked,
    bool preserveManualExposure = false,
    bool preserveManualWhiteBalance = false,
  }) async {
    final caps = _safeCapabilities(track);
    final focusDist = caps?.focusDistance;
    final focusModes = caps?.focusMode;
    final expTime = caps?.exposureTime;
    final iso = caps?.iso;
    final wbModes = caps?.whiteBalanceMode;
    final constraint = WebStreamConstraints.buildAeAfLockConstraint(
      locked: locked,
      hasFocusControl:
          (focusDist != null && focusDist.max > 0) || focusModes != null,
      hasExposureControl: !preserveManualExposure &&
          ((expTime != null && expTime.max > 0) ||
              (iso != null && iso.max > 0)),
      hasWhiteBalanceControl:
          wbModes != null && (locked || !preserveManualWhiteBalance),
    );
    if (constraint.isEmpty) {
      debugPrint(
        '[WebCameraConstraintsService] setAeAfLock($locked) skipped: track exposes no lockable focus/exposure/WB mode',
      );
      return false;
    }
    return applyAdvancedConstraint(track, constraint);
  }

  /// Applies standalone W3C Image Capture `whiteBalanceMode` lock when supported
  /// without touching focus or exposure constraints.
  Future<bool> setWhiteBalanceLock(
    web.MediaStreamTrack? track, {
    required bool locked,
  }) async {
    final supportedModes =
        _toDartStringSet(_safeCapabilities(track)?.whiteBalanceMode);
    final constraint = WebStreamConstraints.buildWhiteBalanceLockConstraint(
      locked: locked,
      supportedModes: supportedModes,
    );
    if (constraint.isEmpty) {
      debugPrint(
        '[WebCameraConstraintsService] setWhiteBalanceLock($locked) skipped: track exposes no matching whiteBalanceMode',
      );
      return false;
    }
    return applyAdvancedConstraint(track, constraint);
  }

  Future<bool> _applyClampedFocusDistance(
    web.MediaStreamTrack? track, {
    double? distanceMeters,
  }) async {
    final focusCap = _safeCapabilities(track)?.focusDistance;
    if (!WebStreamConstraints.isControllableFocusDistanceRange(
      minVal: focusCap?.min,
      maxVal: focusCap?.max,
    )) {
      debugPrint(
        '[WebCameraConstraintsService] setFocusDistance skipped: track lacks controllable focusDistance range',
      );
      return false;
    }
    final resolvedMeters = distanceMeters != null
        ? distanceMeters.clamp(
            focusCap!.min
                .toDouble()
                .clamp(minFocusDistanceMeters, maxFocusDistanceMeters),
            focusCap.max
                .toDouble()
                .clamp(minFocusDistanceMeters, maxFocusDistanceMeters),
          )
        : focusCap!.max.toDouble();
    return applyAdvancedConstraint(
      track,
      <String, Object?>{
        keyFocusMode: modeManual,
        keyFocusDistance: resolvedMeters,
      },
    );
  }

  /// Applies W3C Image Capture manual `focusMode` and `focusDistance` constraint when supported.
  Future<bool> setManualFocus(
    web.MediaStreamTrack? track, {
    required double focusDioptersOrNorm,
  }) async {
    if (focusDioptersOrNorm < 0.0) {
      return setAutoFocus(track);
    }
    return _applyClampedFocusDistance(
      track,
      distanceMeters:
          focusDioptersOrNorm > 0.0 ? 1.0 / focusDioptersOrNorm : null,
    );
  }

  /// Applies W3C Image Capture manual `exposureTime` (in 100 µs units) and `iso` constraints
  /// for axes supported by `track.getCapabilities()`.
  Future<bool> setManualExposure(
    web.MediaStreamTrack? track, {
    required int exposureTimeNs,
    required int iso,
  }) async {
    final caps = _safeCapabilities(track);
    final expCap = caps?.exposureTime;
    final isoCap = caps?.iso;
    final hasManualExp = expCap != null && expCap.max > 0;
    final hasManualIso = isoCap != null && isoCap.max > 0;
    if (exposureTimeNs <= 0 || iso <= 0) {
      if (!hasManualExp && !hasManualIso) {
        debugPrint(
          '[WebCameraConstraintsService] restore auto exposure skipped: track lacks exposureTime/iso capability',
        );
        return false;
      }
      return applyAdvancedConstraint(
        track,
        <String, Object?>{keyExposureMode: modeContinuous},
      );
    }
    final constraint = <String, Object?>{};

    if (hasManualExp || hasManualIso) {
      constraint[keyExposureMode] = modeManual;
    }
    if (hasManualExp) {
      final units100Us = (exposureTimeNs / nanosPer100Microseconds).clamp(
        expCap.min.toDouble(),
        expCap.max.toDouble(),
      );
      constraint[keyExposureTime] = units100Us;
    }
    if (hasManualIso) {
      final clampedIso = iso.clamp(isoCap.min.round(), isoCap.max.round());
      constraint[keyIso] = clampedIso;
    }
    if (constraint.isEmpty) {
      debugPrint(
        '[WebCameraConstraintsService] setManualExposure skipped: track lacks exposureTime/iso capability',
      );
      return false;
    }
    return applyAdvancedConstraint(track, constraint);
  }

  /// Sets continuous autofocus mode on [track] when supported.
  Future<bool> setAutoFocus(web.MediaStreamTrack? track) async {
    final caps = _safeCapabilities(track);
    if (caps?.focusMode == null) {
      debugPrint(
        '[WebCameraConstraintsService] setAutoFocus skipped: track lacks focusMode capability',
      );
      return false;
    }
    return applyAdvancedConstraint(
      track,
      <String, Object?>{keyFocusMode: modeContinuous},
    );
  }

  /// Sets manual focus distance in meters on [track] when supported.
  Future<bool> setFocusDistance(
    web.MediaStreamTrack? track,
    double distanceMeters,
  ) =>
      _applyClampedFocusDistance(track, distanceMeters: distanceMeters);

  /// Sets digital zoom factor on [track] when supported.
  Future<bool> setZoomFactor(
    web.MediaStreamTrack? track,
    double factor,
  ) =>
      _applyClampedRangeConstraint(
        track,
        range: _safeCapabilities(track)?.zoom,
        key: keyZoom,
        value: factor,
      );

  /// Resolves the camera lens facing direction from [track] settings.
  CameraLensFacing lensFacingOf(web.MediaStreamTrack track) {
    try {
      final facing = TrackFacing(track.getSettings() as JSObject).facingMode;
      return switch (facing) {
        WebStreamConstraints.facingUser => CameraLensFacing.front,
        WebStreamConstraints.facingEnvironment => CameraLensFacing.back,
        _ => CameraLensFacing.external,
      };
    } on Object catch (err, stackTrace) {
      debugPrint(
          '[WebCameraConstraintsService] lensFacingOf error: $err\n$stackTrace');
      return CameraLensFacing.external;
    }
  }

  /// Reads live `focusDistance` (in metres) from `track.getSettings()` and converts to diopters (`1 / m`).
  double? readTrackFocusDistanceDiopters(web.MediaStreamTrack? track) {
    if (track == null || track.readyState != trackReadyStateLive) {
      return null;
    }
    final focusCap = _safeCapabilities(track)?.focusDistance;
    if (!WebStreamConstraints.isControllableFocusDistanceRange(
      minVal: focusCap?.min,
      maxVal: focusCap?.max,
    )) {
      return null;
    }
    try {
      final settingsObj = track.getSettings() as JSObject;
      final rawDist = settingsObj.getProperty(keyFocusDistance.toJS);
      if (rawDist.isA<JSNumber>()) {
        return WebStreamConstraints.focusDistanceMetersToDiopters(
          (rawDist as JSNumber).toDartDouble,
        );
      }
    } on Object catch (err, stackTrace) {
      debugPrint(
        '[WebCameraConstraintsService] readTrackFocusDistanceDiopters error: $err\n$stackTrace',
      );
    }
    return null;
  }

  /// Restores `whiteBalanceMode: 'continuous'` on [track] when supported.
  Future<bool> restoreContinuousWhiteBalance(
      web.MediaStreamTrack? track) async {
    final caps = _safeCapabilities(track);
    if (caps?.whiteBalanceMode == null) {
      return false;
    }
    return applyAdvancedConstraint(
      track,
      <String, Object?>{keyWhiteBalanceMode: modeContinuous},
    );
  }

  /// Reads metered `(exposureTimeNs, iso)` from `track.getSettings()` (`S31.2`).
  (int, int) readMeteredTrackExposure(
    web.MediaStreamTrack track, {
    required int defaultExposureNs,
    required int defaultIso,
  }) {
    final settingsObj = track.getSettings() as JSObject;
    final rawExp = settingsObj.getProperty(keyExposureTime.toJS);
    final rawIso = settingsObj.getProperty(keyIso.toJS);
    final meteredNs = rawExp.isA<JSNumber>()
        ? ((rawExp as JSNumber).toDartDouble * nanosPer100Microseconds).round()
        : defaultExposureNs;
    final meteredIso = rawIso.isA<JSNumber>()
        ? (rawIso as JSNumber).toDartDouble.round()
        : defaultIso;
    return (meteredNs, meteredIso);
  }

  /// Clamps `(meteredNs, meteredIso)` against [limits] via Rust [solveBoundedAutoExposure] (`S31.2`).
  (int, int) clampBoundedExposure({
    required int meteredNs,
    required int meteredIso,
    required ExposureTimeRange expRange,
    required IsoRange isoRange,
    required AutoExposureLimits limits,
    double focalLengthMm = webCameraEquivalentFocalMm,
  }) =>
      WebBoundedAutoExposureTracker.clampBoundedExposureStatic(
        meteredNs: meteredNs,
        meteredIso: meteredIso,
        expRange: expRange,
        isoRange: isoRange,
        limits: limits,
        focalLengthMm: focalLengthMm,
      );

  /// Restores `exposureMode: 'continuous'` on [track] (`S31.2`).
  Future<bool> restoreContinuousExposure(web.MediaStreamTrack? track) =>
      applyAdvancedConstraint(track, <String, Object?>{
        keyExposureMode: modeContinuous,
      });

  /// Reconciles [tracker] limits against [track] without self-poisoning from manual settings (`S31.2`).
  Future<bool> reconcileBoundedTrackLimits(
    web.MediaStreamTrack? track, {
    required WebBoundedAutoExposureTracker tracker,
    required int defaultExposureNs,
    required int defaultIso,
    Future<bool> Function(web.MediaStreamTrack track)? restoreContinuous,
  }) async {
    if (track == null) return true;
    final trackCaps = probeTrackExposureAndFocus(track);
    return tracker.reconcileTrackLimits(
      expRange: trackCaps.exposureTimeRangeNs,
      isoRange: trackCaps.isoRange,
      readMeteredTrackExposure: () => readMeteredTrackExposure(
        track,
        defaultExposureNs: defaultExposureNs,
        defaultIso: defaultIso,
      ),
      applyManualExposure: (expNs, iso) => setManualExposure(
        track,
        exposureTimeNs: expNs,
        iso: iso,
      ),
      restoreContinuousExposure: () => restoreContinuous != null
          ? restoreContinuous(track)
          : restoreContinuousExposure(track),
    );
  }

  /// Feeds live ungraded preview [meanLumaY] (`[0.0, 255.0]`) into [tracker] for [track] (`S31.2`).
  Future<bool> sampleBoundedTrackLuma(
    web.MediaStreamTrack? track, {
    required WebBoundedAutoExposureTracker tracker,
    required double meanLumaY,
    required ExposureTimeRange expRange,
    required IsoRange isoRange,
    required int defaultExposureNs,
    required int defaultIso,
    Future<bool> Function(web.MediaStreamTrack track)? restoreContinuous,
  }) async {
    if (track == null) return false;
    return tracker.onPreviewLumaSampled(
      meanLumaY: meanLumaY,
      expRange: expRange,
      isoRange: isoRange,
      readMeteredTrackExposure: () => readMeteredTrackExposure(
        track,
        defaultExposureNs: defaultExposureNs,
        defaultIso: defaultIso,
      ),
      applyManualExposure: (expNs, iso) => setManualExposure(
        track,
        exposureTimeNs: expNs,
        iso: iso,
      ),
      restoreContinuousExposure: () => restoreContinuous != null
          ? restoreContinuous(track)
          : restoreContinuousExposure(track),
    );
  }

  /// Applies bounded exposure clamp on [track] prior to still photo capture (`S31.2`).
  Future<void> applyBoundedStillCaptureClamp(
    web.MediaStreamTrack track, {
    required WebBoundedAutoExposureTracker tracker,
    required int exposureTimeNs,
    required int iso,
    required int defaultExposureNs,
    required int defaultIso,
  }) async {
    if (!tracker.isBoundedActive) {
      final (meteredNs, meteredIso) = readMeteredTrackExposure(
        track,
        defaultExposureNs: defaultExposureNs,
        defaultIso: defaultIso,
      );
      tracker.recordUnclampedMeteredExposure(
        meteredExposureTimeNs: meteredNs,
        meteredIso: meteredIso,
      );
    }
    await setManualExposure(track, exposureTimeNs: exposureTimeNs, iso: iso);
    tracker.recordAppliedManualClamp(exposureTimeNs: exposureTimeNs, iso: iso);
  }
}
