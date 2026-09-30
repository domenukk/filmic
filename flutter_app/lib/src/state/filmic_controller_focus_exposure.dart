part of 'filmic_controller.dart';

/// S3 Live Stream Physical Lens Routing & Pinch Step and S5 Focus/Exposure HUD,
/// Manual Focus Loupe, Zone Focusing, Sensor SS/ISO Control, Camera Shake Hint,
/// and Darkroom 1:1 Loupe extension methods on [FilmicStudioController].
extension FilmicStudioControllerFocusExposureX on FilmicStudioController {
  /// Selects [targetPreset], routes it through Rust `route_lens`, and switches
  /// the live camera stream to the routed physical camera when needed (`S3`).
  Future<void> selectLensPresetWithRouting(FocalLensPreset targetPreset) async {
    final route = _currentState.routeForPreset(targetPreset);
    if (route == null) {
      _setState(_currentState.copyWith(lensPreset: targetPreset));
      _refreshViewfinder();
      return;
    }
    final previousCameraId =
        _currentState.focusExposureHud.activePhysicalCameraId;
    final updatedDof = DepthOfFieldZone.compute(
      focalLengthMm: targetPreset.focalLengthMm.toDouble(),
      focusDistanceM: _currentState.focusDistanceM,
    );
    final shakeWarning = _evaluateCameraShakeWarning(
      shutterSeconds: _currentState.shutterSpeedS,
      equivalentFocalMm: targetPreset.focalLengthMm.toDouble(),
      gyroRadPerSec: _currentState.gyroMotionMagnitude,
    );
    _setState(
      _currentState.copyWith(
        lensPreset: targetPreset,
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          activePhysicalCameraId: route.physicalCamera,
          dofZone: updatedDof,
          cameraShakeWarning: shakeWarning,
        ),
      ),
    );
    _refreshViewfinder();
    if (route.physicalCamera != previousCameraId) {
      await _cameraService.selectPhysicalCamera(route.physicalCamera);
    }
  }

  /// Steps to the next longer (`scaleFactor > 1.15`) or wider (`scaleFactor < 0.85`)
  /// reachable [FocalLensPreset] on a two-finger viewfinder pinch gesture (`S3`/`S5`).
  Future<void> pinchStepFocalLens(double scaleFactor) async {
    final reachable = <FocalLensPreset>[
      for (final preset in FocalLensPreset.values)
        if (_currentState.routeForPreset(preset) != null) preset,
    ];
    final activePresets =
        reachable.isNotEmpty ? reachable : FocalLensPreset.values;
    final currentIdx = activePresets.indexOf(_currentState.lensPreset);
    final baseIdx = currentIdx >= 0 ? currentIdx : 0;
    final int targetIdx;
    if (scaleFactor > pinchStepLongerThreshold) {
      targetIdx = (baseIdx + 1).clamp(0, activePresets.length - 1);
    } else if (scaleFactor < pinchStepWiderThreshold) {
      targetIdx = (baseIdx - 1).clamp(0, activePresets.length - 1);
    } else {
      return;
    }
    if (targetIdx == baseIdx && activePresets[targetIdx] == _currentState.lensPreset) {
      return;
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    await selectLensPresetWithRouting(activePresets[targetIdx]);
  }

  /// Maps a normalized viewfinder tap (`[0.0, 1.0]`) to sensor active-array
  /// coordinates via Rust `mapViewPointToSensor`, invokes `_cameraService.setFocusMeteringPoint`,
  /// triggers [HapticPattern.afLock], and places the focus+meter reticle (`S5`).
  Future<void> tapFocusAndMeterAt(
    Offset normalizedPoint, {
    Size viewportSize = const Size(360, 480),
  }) async {
    final clampedOffset = Offset(
      normalizedPoint.dx.clamp(0.0, 1.0),
      normalizedPoint.dy.clamp(0.0, 1.0),
    );
    final caps = _currentState.hardwareCapabilities;
    final sensorWidth = caps.sensorWidth > 0
        ? caps.sensorWidth
        : LayoutConstants.defaultMainCameraPixelWidth;
    final sensorHeight = caps.sensorHeight > 0
        ? caps.sensorHeight
        : LayoutConstants.defaultMainCameraPixelHeight;
    final cropFactor = _currentState.activeLensRoute?.cropFactor ??
        LayoutConstants.unscaledCropFactor;
    final lensFacing = switch (caps.lensFacing) {
      CameraLensFacing.front => LensFacing.front,
      CameraLensFacing.external => LensFacing.external_,
      CameraLensFacing.back => LensFacing.back,
    };

    final region = mapViewPointToSensor(
      point: ViewPoint(
        xNorm: clampedOffset.dx,
        yNorm: clampedOffset.dy,
      ),
      transform: ViewTransform(
        viewportWidth: viewportSize.width > 0 ? viewportSize.width : 360.0,
        viewportHeight: viewportSize.height > 0 ? viewportSize.height : 480.0,
        sensorWidth: sensorWidth,
        sensorHeight: sensorHeight,
        fit: PreviewFit.cover,
        cropFactor: cropFactor,
        aspect: AspectFrame.native,
        sensorOrientationDegrees: caps.sensorOrientation.degrees,
        lensFacing: lensFacing,
        captureOrientation: _currentState.captureOrientation,
        regionHalfSizeNorm: defaultMeteringRegionHalfSizeNorm,
      ),
    );

    unawaited(FilmicHapticService.instance.trigger(HapticPattern.afLock));
    final focusScale =
        FocusScaleMode.fromCalibration(caps.focusDistanceCalibration);
    _setState(
      _currentState.copyWith(
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          focusReticleNormalized: clampedOffset,
          afLocked: true,
          aeAfLocked: false,
          halFocusDistanceM: _currentState.focusDistanceM,
          focusScale: focusScale,
          lastMappedSensorRegion: region,
        ),
      ),
    );
    await _cameraService.setFocusMeteringPoint(
      normX: region.normX,
      normY: region.normY,
      sensorLeft: region.left,
      sensorTop: region.top,
      sensorRight: region.right,
      sensorBottom: region.bottom,
    );
  }

  /// Steps exposure compensation bias by `thirdStopDelta / 3.0` stops within `[-3.0, +3.0] EV`,
  /// triggers [HapticPattern.evThird], updates the active recipe, and drives the sensor (`S5`).
  Future<void> dragExposureBiasByThirdStops(int thirdStopDelta) async {
    if (thirdStopDelta == 0) {
      return;
    }
    final hwRange =
        _currentState.hardwareCapabilities.exposureCompensationRangeStops;
    final minEv = hwRange.minEv < 0.0
        ? math.max(minHudExposureBiasEv, hwRange.minEv)
        : minHudExposureBiasEv;
    final maxEv = hwRange.maxEv > 0.0
        ? math.min(maxHudExposureBiasEv, hwRange.maxEv)
        : maxHudExposureBiasEv;
    final rawNext = _currentState.focusExposureHud.exposureBiasEv +
        (thirdStopDelta / evThirdStopDivisor);
    final roundedThirds =
        (rawNext * evThirdStopDivisor).round() / evThirdStopDivisor;
    final nextEv = roundedThirds.clamp(minEv, maxEv);
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.evThird));
    final sanitized = _bridge.syncActiveRecipe(
      _currentState.activeRecipe.copyWith(exposureCompensation: nextEv),
    );
    final toneCurves = _bridge.evaluateToneCurves(sanitized);
    _setState(
      _currentState.copyWith(
        activeRecipe: sanitized,
        toneCurveSamples: toneCurves,
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          exposureBiasEv: nextEv,
        ),
      ),
    );
    await _cameraService.setExposureBias(nextEv);
    _refreshViewfinder();
  }

  /// Toggles `AE·AF L` lock on long-press, invokes `_cameraService.setAeAfLock`,
  /// and triggers [HapticPattern.afLock] (`S5`).
  Future<void> toggleAeAfLock({Offset? atPoint}) async {
    final nextLocked = !_currentState.focusExposureHud.aeAfLocked;
    final reticle = atPoint != null
        ? Offset(atPoint.dx.clamp(0.0, 1.0), atPoint.dy.clamp(0.0, 1.0))
        : (_currentState.focusExposureHud.focusReticleNormalized ??
            const Offset(0.5, 0.5));
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.afLock));
    _setState(
      _currentState.copyWith(
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          focusReticleNormalized: reticle,
          afLocked: nextLocked || _currentState.focusExposureHud.afLocked,
          aeAfLocked: nextLocked,
          halFocusDistanceM: _currentState.focusDistanceM,
        ),
      ),
    );
    await _cameraService.setAeAfLock(locked: nextLocked);
  }

  /// Drives manual focus (`MF`) with the 5×/10× Focus Loupe and focus peaking active,
  /// recomputes the thin-lens [DepthOfFieldZone], and forwards diopters to the HAL (`S5`).
  Future<void> setManualFocusWithLoupe(
    double focusDistanceM, {
    FocusLoupeMagnification loupe = FocusLoupeMagnification.x5,
  }) async {
    final clampedM = focusDistanceM.clamp(
      minManualFocusDistanceM,
      maxManualFocusDistanceM,
    );
    final activeLoupe = loupe == FocusLoupeMagnification.off
        ? (_currentState.focusExposureHud.activeLoupe ==
                FocusLoupeMagnification.x10
            ? FocusLoupeMagnification.x10
            : FocusLoupeMagnification.x5)
        : loupe;
    final caps = _currentState.hardwareCapabilities;
    final focusScale =
        FocusScaleMode.fromCalibration(caps.focusDistanceCalibration);
    final dofZone = DepthOfFieldZone.compute(
      focalLengthMm: _currentState.lensPreset.focalLengthMm.toDouble(),
      focusDistanceM: clampedM,
    );
    final rawDiopters = 1.0 / clampedM;
    final maxDiopters = caps.minFocusDistanceDiopters > 0.0
        ? caps.minFocusDistanceDiopters
        : (1.0 / minManualFocusDistanceM);
    final diopters = rawDiopters.clamp(0.0, maxDiopters);

    var updatedRecipe = _currentState.activeRecipe;
    if (updatedRecipe.peakingSensitivity <= 0.01) {
      updatedRecipe = _bridge.syncActiveRecipe(
        updatedRecipe.copyWith(peakingSensitivity: 0.75),
      );
    }

    _setState(
      _currentState.copyWith(
        focusDistanceM: clampedM,
        activeRecipe: updatedRecipe,
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          isMfDialActive: true,
          activeLoupe: activeLoupe,
          focusScale: focusScale,
          halFocusDistanceM: clampedM,
          dofZone: dofZone,
        ),
      ),
    );
    await _cameraService.setManualFocus(focusDioptersOrNorm: diopters);
    _refreshViewfinder();
  }

  /// Toggles the active Focus Loupe between `5×` and `10×` punch-in (`S5`).
  void toggleFocusLoupeMagnification() {
    final nextLoupe =
        _currentState.focusExposureHud.activeLoupe.toggledActiveMagnification;
    _setState(
      _currentState.copyWith(
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          isMfDialActive: true,
          activeLoupe: nextLoupe,
        ),
      ),
    );
  }

  /// Releases the Focus Loupe (`5×`/`10×`) back to full view when the `MF` dial gesture ends (`S5`).
  void endManualFocusGesture() {
    _setState(
      _currentState.copyWith(
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          isMfDialActive: false,
          activeLoupe: FocusLoupeMagnification.off,
        ),
      ),
    );
  }

  /// Double-tap on the `MF` dial or Zone Focus badge snaps focus to the hyperfocal distance (`S5`).
  Future<void> snapFocusToHyperfocal() async {
    final currentDof = DepthOfFieldZone.compute(
      focalLengthMm: _currentState.lensPreset.focalLengthMm.toDouble(),
      focusDistanceM: _currentState.focusDistanceM,
    );
    final hyperfocalM = currentDof.hyperfocalDistanceM.clamp(
      minManualFocusDistanceM,
      maxManualFocusDistanceM,
    );
    final hyperfocalDof = DepthOfFieldZone.compute(
      focalLengthMm: _currentState.lensPreset.focalLengthMm.toDouble(),
      focusDistanceM: hyperfocalM,
    );
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    _setState(
      _currentState.copyWith(
        focusDistanceM: hyperfocalM,
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          halFocusDistanceM: hyperfocalM,
          dofZone: hyperfocalDof,
        ),
      ),
    );
    await _cameraService.setManualFocus(
      focusDioptersOrNorm: 1.0 / hyperfocalM,
    );
    _refreshViewfinder();
  }

  /// Drives hardware sensor `SENSOR_EXPOSURE_TIME` and `SENSOR_SENSITIVITY` from the
  /// `SS`/`ISO` dials within the device's `exposureTimeRangeNs`/`isoRange`, and
  /// updates the camera shake warning (`S5`).
  Future<void> setManualSensorExposure({
    int? shutterDenominator,
    double? shutterSpeedSeconds,
    int? iso,
  }) async {
    final requestedSeconds = shutterSpeedSeconds ??
        (shutterDenominator != null && shutterDenominator > 0
            ? 1.0 / shutterDenominator
            : _currentState.shutterSpeedS);
    final requestedNs = (requestedSeconds * 1e9).round();
    final hwExpRange = _currentState.hardwareCapabilities.exposureTimeRangeNs;
    final clampedNs = (hwExpRange.maxNs > hwExpRange.minNs &&
            hwExpRange.minNs > 0)
        ? requestedNs.clamp(hwExpRange.minNs, hwExpRange.maxNs)
        : requestedNs.clamp(125000, 1000000000);
    final effectiveSeconds = clampedNs / 1e9;

    final requestedIso = iso ?? _currentState.activeRecipe.iso;
    final hwIsoRange = _currentState.hardwareCapabilities.isoRange;
    final clampedIso = (hwIsoRange.maxIso > hwIsoRange.minIso &&
            hwIsoRange.minIso > 0)
        ? requestedIso.clamp(hwIsoRange.minIso, hwIsoRange.maxIso)
        : requestedIso.clamp(AppConstants.minIso, AppConstants.maxIso);

    final sanitized = _bridge.syncActiveRecipe(
      _currentState.activeRecipe.copyWith(
        exposureTimeNs: BigInt.from(clampedNs),
        iso: clampedIso,
      ),
    );
    final shakeWarning = _evaluateCameraShakeWarning(
      shutterSeconds: effectiveSeconds,
      equivalentFocalMm: _currentState.lensPreset.focalLengthMm.toDouble(),
      gyroRadPerSec: _currentState.gyroMotionMagnitude,
    );

    _setState(
      _currentState.copyWith(
        shutterSpeedS: effectiveSeconds,
        activeRecipe: sanitized,
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          cameraShakeWarning: shakeWarning,
        ),
      ),
    );
    await _cameraService.setManualExposure(
      exposureTimeNs: clampedNs,
      iso: clampedIso,
    );
    _refreshViewfinder();
  }

  /// Updates the instantaneous gyro angular velocity (`rad/s`) and recomputes
  /// `cameraShakeWarning` (`shutter < 1 / (2 × equivalentFocal)` and gyro motion active) (`S5`).
  void updateGyroMotion(double radPerSec) {
    final magnitude = radPerSec.abs();
    final shakeWarning = _evaluateCameraShakeWarning(
      shutterSeconds: _currentState.shutterSpeedS,
      equivalentFocalMm: _currentState.lensPreset.focalLengthMm.toDouble(),
      gyroRadPerSec: magnitude,
    );
    _setState(
      _currentState.copyWith(
        gyroMotionMagnitude: magnitude,
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          cameraShakeWarning: shakeWarning,
        ),
      ),
    );
  }

  /// Toggles the Darkroom 1:1 100% inspection loupe at [normalizedPosition] on press-and-hold (`S5`).
  void setDarkroomOneToOneLoupe({
    required bool active,
    Offset normalizedPosition = const Offset(0.5, 0.5),
  }) {
    final clampedPos = Offset(
      normalizedPosition.dx.clamp(0.0, 1.0),
      normalizedPosition.dy.clamp(0.0, 1.0),
    );
    _setState(
      _currentState.copyWith(
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          darkroomOneToOneLoupeActive: active,
          darkroomLoupeNormalized: clampedPos,
        ),
      ),
    );
  }

  bool _evaluateCameraShakeWarning({
    required double shutterSeconds,
    required double equivalentFocalMm,
    required double gyroRadPerSec,
  }) {
    final safeFocal = equivalentFocalMm > 1.0 ? equivalentFocalMm : 35.0;
    final thresholdSeconds =
        1.0 / (reciprocalFocalShakeMultiplier * safeFocal);
    return shutterSeconds > thresholdSeconds &&
        gyroRadPerSec > gyroShakeMotionThresholdRadPerSec;
  }
}
