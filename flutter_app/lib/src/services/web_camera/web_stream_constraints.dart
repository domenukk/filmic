import '../hardware_camera_models.dart';

/// Canonical error codes emitted by web video recording sessions.
abstract final class WebVideoRecorderErrorCodes {
  static const String mediaRecorderInitFailed = 'MEDIA_RECORDER_INIT_FAILED';
  static const String emptyVideoChunks = 'EMPTY_VIDEO_CHUNKS';
  static const String videoBlobExportFailed = 'VIDEO_BLOB_EXPORT_FAILED';
}

/// Normalized coordinate and exposure boundary constants for Web Camera constraints.
abstract final class WebCameraConstraintConstants {
  static const double minNormalizedCoord = 0.0;
  static const double maxNormalizedCoord = 1.0;
  static const double centerNormalizedCoord = 0.5;
  static const String modeManual = 'manual';
  static const String modeContinuous = 'continuous';
  static const String modeSingleShot = 'single-shot';
  static const String keyPointsOfInterest = 'pointsOfInterest';
  static const String keyFocusMode = 'focusMode';
  static const String keyFocusDistance = 'focusDistance';
  static const String keyExposureMode = 'exposureMode';
  static const String keyExposureTime = 'exposureTime';
  static const String keyExposureCompensation = 'exposureCompensation';
  static const String keyIso = 'iso';
  static const String keyWhiteBalanceMode = 'whiteBalanceMode';
  static const String keyZoom = 'zoom';
  static const String keyTorch = 'torch';
  static const String keyCoordX = 'x';
  static const String keyCoordY = 'y';
  static const double nanosPer100Microseconds = 100000.0;
  static const double defaultEvStep = 0.333333;
  static const double minFocusDistanceMeters = 0.05;
  static const double maxFocusDistanceMeters = 100.0;
  static const double infinityFocusThresholdMeters = 99.5;

  /// Upper bound separating real W3C/UVC focus ranges from Android Camera2's
  /// fixed-focus `Math.round(1.0f / 0.0f) == Long.MAX_VALUE` (`~9.22e18`) sentinel.
  static const double maxControllableFocusDistanceCap = 1000000.0;
  static const int minExposureTimeNs = 1;
  static const int maxExposureTimeNs = 30000000000;
  static const int minIsoValue = 1;
  static const int maxIsoValue = 409600;
  static const int defaultVideoWidth = 1280;
  static const int defaultVideoHeight = 720;
  static const int fallbackViewfinderWidth = 640;
  static const int fallbackViewfinderHeight = 480;
  static const String cameraNotRunningReason =
      'Web camera stream is not running';
  static const String noImageCaptureOrVideoFrame =
      'This browser does not support ImageCapture and has no active video frame to capture';
}

/// Constants for Web Video Recorder service.
abstract final class WebVideoRecorderConstants {
  static const String stateRecording = 'recording';
  static const String statePaused = 'paused';
  static const String stateInactive = 'inactive';
  static const String extMp4 = 'mp4';
  static const String extWebm = 'webm';
  static const String extXmp = 'xmp';
  static const String defaultFallbackMimeType = 'video/webm';
  static const String downloadFileNamePrefix = 'filmic-video-';
  static const String xmpSidecarBlobPrefix = 'blob:filmic-web-video-';
}

/// Which browser camera a `getUserMedia` request should open.
///
/// A live `MediaStreamTrack` can never change its source device: per the W3C
/// Media Capture spec, `deviceId` is not reconfigurable through
/// `applyConstraints`, and an unsatisfiable `advanced` set is silently ignored.
/// Switching cameras therefore always means a fresh `getUserMedia` call.
sealed class WebCameraSelector {
  const WebCameraSelector();
}

/// Lets the browser pick a camera by facing (`user` / `environment`).
final class WebCameraByFacing extends WebCameraSelector {
  const WebCameraByFacing(this.lensFacing);

  final CameraLensFacing lensFacing;
}

/// Requires one exact physical camera, as listed by `enumerateDevices()`.
final class WebCameraByDeviceId extends WebCameraSelector {
  const WebCameraByDeviceId(this.deviceId);

  final String deviceId;
}

/// Builds `getUserMedia` constraints for the browser camera stream.
abstract final class WebStreamConstraints {
  static const String facingUser = 'user';
  static const String facingEnvironment = 'environment';
  static const String keyFacingMode = 'facingMode';
  static const String keyDeviceId = 'deviceId';
  static const String keyExact = 'exact';
  static const String keyIdeal = 'ideal';
  static const String keyWidth = 'width';
  static const String keyHeight = 'height';
  static const String keyAspectRatio = 'aspectRatio';
  static const int maxPreviewDimension = 256;
  static const int maxStillCaptureDimension = 960;

  /// The `video` constraint map for [selector] at the requested size.
  ///
  /// Browser webcams expose landscape sensors (`4:3` or `16:9`); portrait
  /// requests (`targetWidth < targetHeight`) are normalized to landscape so
  /// `getUserMedia` never crops the left and right sensor edges in the browser.
  static Map<String, Object?> video(
    WebCameraSelector selector, {
    required int targetWidth,
    required int targetHeight,
    required double fallbackAspectRatio,
  }) {
    final isPortrait =
        targetWidth > 0 && targetHeight > 0 && targetWidth < targetHeight;
    final effectiveWidth = isPortrait ? targetHeight : targetWidth;
    final effectiveHeight = isPortrait ? targetWidth : targetHeight;
    final idealAspect = (effectiveWidth > 0 && effectiveHeight > 0)
        ? effectiveWidth / effectiveHeight
        : fallbackAspectRatio;
    return <String, Object?>{
      ...switch (selector) {
        WebCameraByFacing(:final lensFacing) => <String, Object?>{
          keyFacingMode: lensFacing == CameraLensFacing.front
              ? facingUser
              : facingEnvironment,
        },
        WebCameraByDeviceId(:final deviceId) => <String, Object?>{
          keyDeviceId: <String, String>{keyExact: deviceId},
        },
      },
      keyWidth: <String, int>{keyIdeal: effectiveWidth},
      keyHeight: <String, int>{keyIdeal: effectiveHeight},
      keyAspectRatio: <String, double>{keyIdeal: idealAspect},
    };
  }

  /// Whether a rejected request may retry with bare `video: true`.
  ///
  /// Only facing-based requests may: a bare retry opens the browser's default
  /// camera, which would silently replace an explicitly requested device.
  static bool allowsRelaxedRetry(WebCameraSelector selector) =>
      switch (selector) {
        WebCameraByFacing() => true,
        WebCameraByDeviceId() => false,
      };

  /// Resolves the W3C `focusMode` constraint (`'single-shot'`, `'continuous'`,
  /// or `null`) for a tap or continuous tracking update.
  static String? resolveFocusModeForTap({
    required Set<String>? supportedModes,
    required bool continuousTracking,
    required bool keepPinnedSingleShot,
  }) {
    final preferSingleShot = !continuousTracking || keepPinnedSingleShot;
    if (preferSingleShot &&
        supportedModes != null &&
        supportedModes.contains(WebCameraConstraintConstants.modeSingleShot)) {
      return WebCameraConstraintConstants.modeSingleShot;
    }
    if (continuousTracking &&
        !keepPinnedSingleShot &&
        (supportedModes == null ||
            supportedModes.contains(
              WebCameraConstraintConstants.modeContinuous,
            ))) {
      return WebCameraConstraintConstants.modeContinuous;
    }
    return null;
  }

  /// Resolves the W3C `exposureMode` constraint (`'single-shot'`, `'continuous'`,
  /// or `null`) so a discrete tap holds spot-metered exposure alongside focus
  /// without clobbering active manual exposure.
  static String? resolveExposureModeForTap({
    required Set<String>? supportedModes,
    required bool continuousTracking,
    required bool keepPinnedSingleShot,
    required bool preserveManualExposure,
  }) {
    if (preserveManualExposure) {
      return null;
    }
    return resolveFocusModeForTap(
      supportedModes: supportedModes,
      continuousTracking: continuousTracking,
      keepPinnedSingleShot: keepPinnedSingleShot,
    );
  }

  /// Builds the W3C Image Capture `applyConstraints` map for `setAeAfLock`,
  /// resetting `pointsOfInterest` to `(0.5, 0.5)` and restoring `continuous`
  /// focus/exposure/white-balance modes when `locked == false`.
  static Map<String, Object?> buildAeAfLockConstraint({
    required bool locked,
    required bool hasFocusControl,
    required bool hasExposureControl,
    bool hasWhiteBalanceControl = false,
  }) {
    final mode = locked
        ? WebCameraConstraintConstants.modeManual
        : WebCameraConstraintConstants.modeContinuous;
    return <String, Object?>{
      if (!locked)
        WebCameraConstraintConstants.keyPointsOfInterest: <Map<String, double>>[
          <String, double>{
            WebCameraConstraintConstants.keyCoordX:
                WebCameraConstraintConstants.centerNormalizedCoord,
            WebCameraConstraintConstants.keyCoordY:
                WebCameraConstraintConstants.centerNormalizedCoord,
          },
        ],
      if (hasFocusControl) WebCameraConstraintConstants.keyFocusMode: mode,
      if (hasExposureControl)
        WebCameraConstraintConstants.keyExposureMode: mode,
      if (hasWhiteBalanceControl)
        WebCameraConstraintConstants.keyWhiteBalanceMode: mode,
    };
  }

  /// Builds the W3C Image Capture `applyConstraints` map for standalone
  /// `setWhiteBalanceLock` (`'manual'` when locked, `'continuous'` when
  /// unlocked), returning an empty map when [supportedModes] lacks the
  /// target mode so focus and exposure remain untouched.
  static Map<String, Object?> buildWhiteBalanceLockConstraint({
    required bool locked,
    required Set<String>? supportedModes,
  }) {
    final mode = locked
        ? WebCameraConstraintConstants.modeManual
        : WebCameraConstraintConstants.modeContinuous;
    if (supportedModes == null || !supportedModes.contains(mode)) {
      return const <String, Object?>{};
    }
    return <String, Object?>{
      WebCameraConstraintConstants.keyWhiteBalanceMode: mode,
    };
  }

  /// Priority order placing W3C mode switches (`focusMode`, `exposureMode`,
  /// `whiteBalanceMode`) ahead of numeric/ROI target values so each independent
  /// `applyConstraints` probe enters manual/continuous mode before setting its value.
  static const List<String> _orderedConstraintKeys = <String>[
    WebCameraConstraintConstants.keyFocusMode,
    WebCameraConstraintConstants.keyExposureMode,
    WebCameraConstraintConstants.keyWhiteBalanceMode,
    WebCameraConstraintConstants.keyPointsOfInterest,
    WebCameraConstraintConstants.keyFocusDistance,
    WebCameraConstraintConstants.keyExposureTime,
    WebCameraConstraintConstants.keyIso,
    WebCameraConstraintConstants.keyExposureCompensation,
    WebCameraConstraintConstants.keyZoom,
    WebCameraConstraintConstants.keyTorch,
  ];

  /// Splits a combined W3C constraint map into independent single-key maps so
  /// an unsupported key never rejects supported sibling constraints in one batch (`AF-15`).
  static List<Map<String, Object?>> splitAdvancedConstraintEntries(
    Map<String, Object?> combined,
  ) {
    if (combined.isEmpty) {
      return const <Map<String, Object?>>[];
    }
    if (combined.length == 1) {
      final entry = combined.entries.first;
      return <Map<String, Object?>>[
        <String, Object?>{entry.key: entry.value},
      ];
    }
    final result = <Map<String, Object?>>[];
    final emitted = <String>{};
    for (final key in _orderedConstraintKeys) {
      if (combined.containsKey(key)) {
        result.add(<String, Object?>{key: combined[key]});
        emitted.add(key);
      }
    }
    for (final entry in combined.entries) {
      if (!emitted.contains(entry.key)) {
        result.add(<String, Object?>{entry.key: entry.value});
      }
    }
    return List<Map<String, Object?>>.unmodifiable(result);
  }

  /// Executes each single-key entry from [splitAdvancedConstraintEntries] in its
  /// own `try / catch` block, returning `true` if at least one entry succeeded (`AF-15`).
  static Future<bool> applySplitEntriesIndependently(
    Map<String, Object?> combined,
    Future<void> Function(Map<String, Object?> singleKeyEntry) applySingle, {
    void Function(String key, Object error, StackTrace stackTrace)? onRejected,
  }) async {
    final entries = splitAdvancedConstraintEntries(combined);
    if (entries.isEmpty) {
      return false;
    }
    var anySucceeded = false;
    for (final single in entries) {
      try {
        await applySingle(single);
        anySucceeded = true;
      } on Object catch (err, st) {
        onRejected?.call(single.keys.first, err, st);
      }
    }
    return anySucceeded;
  }

  /// Returns `true` when `(minVal, maxVal)` represents a genuinely controllable
  /// focus-distance range rather than a missing or fixed-focus infinity sentinel
  /// (such as Chromium Android Camera2's `1.0f / 0.0f -> 9.22e18` on fixed-focus lenses).
  static bool isControllableFocusDistanceRange({
    required num? minVal,
    required num? maxVal,
  }) {
    if (minVal == null || maxVal == null) {
      return false;
    }
    final minD = minVal.toDouble();
    final maxD = maxVal.toDouble();
    return minD.isFinite &&
        maxD.isFinite &&
        minD >= 0.0 &&
        maxD > minD &&
        maxD <= WebCameraConstraintConstants.maxControllableFocusDistanceCap;
  }

  /// Resolves W3C track focus/exposure region and lock capabilities from
  /// `navigator.mediaDevices.getSupportedConstraints()` and `track.getCapabilities()`.
  static ({
    bool supportsFocusRegions,
    bool supportsExposureRegions,
    bool supportsManualFocus,
    bool supportsAeLock,
    bool supportsAfLock,
    double minFocusDistanceDiopters,
  })
  evaluateTrackFocusAndRegionSupport({
    required bool browserSupportsPointsOfInterest,
    required Set<String>? focusModes,
    required Set<String>? exposureModes,
    required num? focusDistanceMin,
    required num? focusDistanceMax,
    required bool hasManualExposureRange,
  }) {
    final hasFocusDistanceRange = isControllableFocusDistanceRange(
      minVal: focusDistanceMin,
      maxVal: focusDistanceMax,
    );
    final supportsManualFocus =
        hasFocusDistanceRange &&
        (focusModes == null ||
            focusModes.contains(WebCameraConstraintConstants.modeManual));
    final supportsAutofocusModes =
        focusModes != null &&
        (focusModes.contains(WebCameraConstraintConstants.modeSingleShot) ||
            focusModes.contains(WebCameraConstraintConstants.modeContinuous));
    final supportsAutoExposureModes =
        exposureModes != null &&
        (exposureModes.contains(WebCameraConstraintConstants.modeContinuous) ||
            exposureModes.contains(
              WebCameraConstraintConstants.modeSingleShot,
            ));
    final supportsFocusRegions =
        browserSupportsPointsOfInterest && supportsAutofocusModes;
    final supportsExposureRegions =
        browserSupportsPointsOfInterest && supportsAutoExposureModes;
    final supportsAfLock =
        supportsManualFocus ||
        (focusModes != null &&
            focusModes.contains(WebCameraConstraintConstants.modeSingleShot));
    final supportsAeLock =
        hasManualExposureRange ||
        (exposureModes != null &&
            exposureModes.contains(WebCameraConstraintConstants.modeManual));
    final minMeters = focusDistanceMin?.toDouble() ?? 0.0;
    final double minFocusDistanceDiopters;
    if (!supportsManualFocus) {
      minFocusDistanceDiopters = 0.0;
    } else if (minMeters > 0.0 &&
        minMeters <= WebCameraConstraintConstants.maxFocusDistanceMeters) {
      minFocusDistanceDiopters = 1.0 / minMeters;
    } else {
      minFocusDistanceDiopters =
          1.0 / WebCameraConstraintConstants.minFocusDistanceMeters;
    }
    return (
      supportsFocusRegions: supportsFocusRegions,
      supportsExposureRegions: supportsExposureRegions,
      supportsManualFocus: supportsManualFocus,
      supportsAeLock: supportsAeLock,
      supportsAfLock: supportsAfLock,
      minFocusDistanceDiopters: minFocusDistanceDiopters,
    );
  }

  /// Converts W3C `MediaTrackSettings.focusDistance` (metres) to diopters (`1 / m`),
  /// returning `0.0` at/beyond optical infinity and `null` for non-positive/missing values.
  static double? focusDistanceMetersToDiopters(double? distanceMeters) {
    if (distanceMeters == null ||
        !distanceMeters.isFinite ||
        distanceMeters <= 0.0 ||
        distanceMeters >
            WebCameraConstraintConstants.maxControllableFocusDistanceCap) {
      return null;
    }
    if (distanceMeters >=
        WebCameraConstraintConstants.infinityFocusThresholdMeters) {
      return 0.0;
    }
    final clampedM = distanceMeters.clamp(
      WebCameraConstraintConstants.minFocusDistanceMeters,
      WebCameraConstraintConstants.maxFocusDistanceMeters,
    );
    return 1.0 / clampedM;
  }
}
