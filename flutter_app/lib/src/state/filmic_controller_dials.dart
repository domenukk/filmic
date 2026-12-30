part of 'filmic_controller.dart';

const double _fineNormalizedDialStep = 0.02;
const double _grainRoughnessDialStep = 0.05;
const double _whiteBalanceKelvinDialStep = 100.0;
const double _awbShiftKelvinDialStep = 50.0;
const double _whiteBalanceTintDialStep = 2.0;
const double _awbShiftTintDialStep = 1.0;
const double _focusDistanceDialStepM = 0.10;
const double _focusMidRangeThresholdM = 3.0;
const double _focusMidRangeStepM = 0.50;
const double _focusFarRangeThresholdM = 10.0;
const double _focusFarRangeStepM = 2.0;
const double _focusTeleRangeThresholdM = 30.0;
const double _focusTeleRangeStepM = 10.0;

double _stepFocusDistanceByDetents(double currentM, int deltaSteps) {
  var value = currentM;
  final count = deltaSteps.abs();
  final sign = deltaSteps.sign;
  for (var i = 0; i < count; i++) {
    final double step;
    if (value < _focusMidRangeThresholdM) {
      step = _focusDistanceDialStepM;
    } else if (value < _focusFarRangeThresholdM) {
      step = _focusMidRangeStepM;
    } else if (value < _focusTeleRangeThresholdM) {
      step = _focusFarRangeStepM;
    } else {
      step = _focusTeleRangeStepM;
    }
    value = (value + sign * step).clamp(
      AppConstants.minFocusDistanceM,
      AppConstants.maxFocusDistanceM,
    );
  }
  return value;
}

T _stepStopList<T extends num>(List<T> stops, num current, int deltaSteps) {
  var closestIdx = 0;
  var bestDiff = double.infinity;
  for (var i = 0; i < stops.length; i++) {
    final diff = (stops[i] - current).abs().toDouble();
    if (diff < bestDiff) {
      bestDiff = diff;
      closestIdx = i;
    }
  }
  return stops[(closestIdx + deltaSteps).clamp(0, stops.length - 1)];
}

T _normalizedStop<T>(List<T> stops, double t) =>
    stops[(t * (stops.length - 1)).round().clamp(0, stops.length - 1)];

double _lerpRange(double min, double max, double t) => min + t * (max - min);

double _stepBy(double current, int deltaSteps, double step) =>
    current + deltaSteps * step;

/// Extension methods on [FilmicStudioController] for recipe parameter tuning,
/// GPS geotagging synchronization, and tactile manual dial adjustments.
extension FilmicStudioControllerDials on FilmicStudioController {
  void _updateClampedRecipeField(
    FilmRecipe Function(FilmRecipe recipe) update,
  ) => updateRecipe(update(_currentState.activeRecipe));

  /// Sets the silver-halide film grain strength (`[0.0, 1.0]`).
  void setGrainAmount(double amount) => _updateClampedRecipeField(
    (r) => r.copyWith(grainAmount: amount.clamp(0.0, 1.0)),
  );

  /// Sets the film grain crystal clump size / roughness (`[0.0, 2.0]`).
  void setGrainRoughness(double roughness) => _updateClampedRecipeField(
    (r) => r.copyWith(grainRoughness: roughness.clamp(0.0, 2.0)),
  );

  /// Sets the highlight halation bloom strength (`[0.0, 1.0]`).
  void setHalationAmount(double amount) => _updateClampedRecipeField(
    (r) => r.copyWith(halationAmount: amount.clamp(0.0, 1.0)),
  );

  /// Sets the master tone contrast (`[0.2, 2.5]`).
  void setContrast(double contrast) => _updateClampedRecipeField(
    (r) => r.copyWith(
      contrast: contrast.clamp(
        AppConstants.minContrast,
        AppConstants.maxContrast,
      ),
    ),
  );

  /// Sets the master color saturation (`[0.0, 2.5]`).
  void setSaturation(double saturation) => _updateClampedRecipeField(
    (r) => r.copyWith(
      saturation: saturation.clamp(
        AppConstants.minSaturation,
        AppConstants.maxSaturation,
      ),
    ),
  );

  /// Sets the optical corner vignette amount (`[0.0, 1.0]`).
  void setVignetteAmount(double amount) => _updateClampedRecipeField(
    (r) => r.copyWith(vignetteAmount: amount.clamp(0.0, 1.0)),
  );

  /// Sets the manual shutter speed in seconds and drives the hardware sensor (`S5`).
  void setShutterSpeed(double seconds) =>
      unawaited(setManualSensorExposure(shutterSpeedSeconds: seconds));

  /// Sets the manual ISO sensitivity stop and drives the hardware sensor (`S5`).
  void setIso(int isoValue) =>
      unawaited(setManualSensorExposure(iso: isoValue));

  /// Sets the exposure compensation in EV (`[-4.0, +4.0]`).
  void setExposureCompensation(double ev) {
    final clamped = ev.clamp(
      AppConstants.minExposureCompEv,
      AppConstants.maxExposureCompEv,
    );
    final previousRecipe = _currentState.activeRecipe;
    updateRecipe(previousRecipe.copyWith(exposureCompensation: clamped));
    if (!_currentState.filmLabGradesSelectedPhoto &&
        (previousRecipe.exposureCompensation - clamped).abs() <=
            LayoutConstants.fineFloatComparisonEpsilon) {
      unawaited(_dispatchExposureBiasLatestWins(clamped));
    }
  }

  /// Sets the Film Sim AWB warmth shift in Kelvin (`[-2000, +2000]`) while keeping `smartAwb: true`.
  void setAwbShiftKelvin(double shiftKelvin) {
    final clamped = shiftKelvin.clamp(
      AppConstants.minAwbShiftKelvin,
      AppConstants.maxAwbShiftKelvin,
    );
    updateRecipe(
      _currentState.activeRecipe.copyWith(
        awbShiftKelvin: clamped,
        smartAwb: true,
      ),
    );
  }

  /// Sets the Film Sim AWB tint shift (`[-50, +50]`) while keeping `smartAwb: true`.
  void setAwbShiftTint(double shiftTint) {
    final clamped = shiftTint.clamp(
      AppConstants.minAwbShiftTint,
      AppConstants.maxAwbShiftTint,
    );
    updateRecipe(
      _currentState.activeRecipe.copyWith(
        awbShiftTint: clamped,
        smartAwb: true,
      ),
    );
  }

  /// Sets whether `AWB + Shift` (`smartAwb == true`) or `Fixed Kelvin` (`smartAwb == false`) is active.
  void setSmartAwb(bool enabled) {
    if (_currentState.activeRecipe.smartAwb == enabled) {
      return;
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    updateRecipe(_currentState.activeRecipe.copyWith(smartAwb: enabled));
  }

  /// Toggles cleanly between `AWB + Shift` (`smartAwb == true`) and `Fixed Kelvin` (`smartAwb == false`).
  void toggleSmartAwbMode() =>
      setSmartAwb(!_currentState.activeRecipe.smartAwb);

  /// Resets exposure compensation back to the active Film Sim's `defaultExposureEv` and clears `hasManualEvOverride`.
  void resetEvToFilmSimDefault() {
    final baselineEv =
        _currentState.activeRecipe.defaultExposureEv +
        (_currentState.filmLabGradesSelectedPhoto
            ? 0.0
            : _currentState.activePushPullStop.exposureEvOffset);
    setExposureCompensation(baselineEv);
  }

  /// Resets White Balance (`smartAwb`, `awbShiftKelvin`, `awbShiftTint`, `temperature`, `tint`)
  /// back to the active Film Sim's baseline and clears `hasManualWbOverride`.
  void resetWbToFilmSimDefault() {
    final baseline = activeFilmSimBaselineRecipe;
    updateRecipe(
      _currentState.activeRecipe.copyWith(
        smartAwb: baseline.smartAwb,
        awbShiftKelvin: baseline.awbShiftKelvin,
        awbShiftTint: baseline.awbShiftTint,
        temperature: baseline.temperature,
        tint: baseline.tint,
      ),
    );
  }

  /// Sets the manual white balance color temperature in Kelvin (`[2000, 12000]`).
  void setWhiteBalanceTemperature(double kelvin) {
    final clamped = kelvin.clamp(
      AppConstants.minTemperatureK,
      AppConstants.maxTemperatureK,
    );
    updateRecipe(
      _currentState.activeRecipe.copyWith(
        temperature: clamped,
        smartAwb: false,
      ),
    );
  }

  /// Sets the manual green/magenta tint offset (`[-100, +100]`).
  void setWhiteBalanceTint(double tint) {
    final clamped = tint.clamp(AppConstants.minTint, AppConstants.maxTint);
    updateRecipe(
      _currentState.activeRecipe.copyWith(tint: clamped, smartAwb: false),
    );
  }

  /// Enables smart Auto White Balance (`AWB`), restoring the stock's AWB shifts or toggling AWB mode.
  void enableSmartAutoWhiteBalance() {
    if (_currentState.activeRecipe.smartAwb) {
      toggleSmartAwbMode();
      return;
    }
    setSmartAwb(true);
  }

  /// Toggles white-balance lock: unlocks back to smart Auto White Balance
  /// (`smartAwb: true`) when already locked (`!smartAwb`), or calibrates and
  /// locks WB from the live frame via [triggerOneShotAwbCalibration] when
  /// `smartAwb` is active.
  void toggleWhiteBalanceLock() {
    if (!_currentState.activeRecipe.smartAwb) {
      setSmartAwb(true);
      return;
    }
    triggerOneShotAwbCalibration();
  }

  /// Calibrates and locks White Balance directly from the current viewfinder
  /// frame's 24-bit BMP (or live RGB8 stream) via Rust AWB telemetry.
  void triggerOneShotAwbCalibration() {
    final frame = _currentState.liveFrame;
    final liveCam =
        _currentState.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera
        ? _lastLiveCameraFrame
        : null;
    if (frame == null && liveCam == null) {
      _setState(
        _currentState.copyWith(
          captureStatus: const CaptureStatusFailed(
            errorMessage: StringConstants.noLiveFrameForAwb,
          ),
        ),
      );
      return;
    }
    AwbTelemetry? awb;
    final ungradedBmp = frame?.ungradedBmpBytes;
    final gradedBmp = frame?.gradedBmpBytes;
    if (ungradedBmp != null && FilmicBridgeSsotX.isBmpBuffer(ungradedBmp)) {
      try {
        awb = _bridge.calculateBmpAwb(
          bmpBytes: ungradedBmp,
          algorithm: _currentState.awbAlgorithm,
        );
      } on Object catch (err) {
        debugPrint(
          '[FilmicStudioController] calculateBmpAwb(ungraded) failed: $err',
        );
      }
    }
    if (awb == null &&
        liveCam != null &&
        liveCam.width > 0 &&
        liveCam.height > 0 &&
        !FilmicBridgeSsotX.isBmpBuffer(liveCam.rgbBytes)) {
      awb = _bridge.computeAwb(
        rgbBytes: liveCam.rgbBytes,
        width: liveCam.width,
        algorithm: _currentState.awbAlgorithm,
      );
    }
    if (awb == null &&
        gradedBmp != null &&
        FilmicBridgeSsotX.isBmpBuffer(gradedBmp)) {
      try {
        awb = _bridge.calculateBmpAwb(
          bmpBytes: gradedBmp,
          algorithm: _currentState.awbAlgorithm,
        );
      } on Object catch (err) {
        debugPrint(
          '[FilmicStudioController] calculateBmpAwb(graded) failed: $err',
        );
      }
    }
    if (awb == null) {
      final decoded = _extractLiveRgbFrame();
      if (decoded != null) {
        awb = _bridge.computeAwb(
          rgbBytes: decoded.rgbBytes,
          width: decoded.width,
          algorithm: _currentState.awbAlgorithm,
        );
      }
    }
    if (awb == null && frame == null) {
      _setState(
        _currentState.copyWith(
          captureStatus: const CaptureStatusFailed(
            errorMessage: StringConstants.noLiveFrameForAwb,
          ),
        ),
      );
      return;
    }
    final temp = awb != null
        ? awb.estimatedTemperatureK.toDouble()
        : frame!.scopes.estimatedTemperatureK;
    final tint = awb != null
        ? awb.estimatedTint.toDouble()
        : frame!.scopes.estimatedTint;
    updateRecipe(
      _currentState.activeRecipe.copyWith(
        temperature: temp,
        tint: tint,
        smartAwb: false,
      ),
    );
    if (!_currentState.hasManualWbOverride) {
      _setState(_currentState.copyWith(hasManualWbOverride: true));
    }
  }

  /// Sets the manual focus distance in meters (`[0.3, 100.0]`) and activates the S5 focus loupe & DoF zone.
  void setFocusDistance(double meters) {
    if (!_currentState.canControlManualFocus) {
      debugPrint(
        '[FilmicStudioController] setFocusDistance skipped: camera lacks manual focus capability',
      );
      return;
    }
    final clamped = meters.clamp(
      AppConstants.minFocusDistanceM,
      AppConstants.maxFocusDistanceM,
    );
    unawaited(setManualFocusWithLoupe(clamped));
    _scheduleMfLoupeAutoHide();
  }

  void _scheduleMfLoupeAutoHide() {
    _mfLoupeAutoHideTimer?.cancel();
    _mfLoupeAutoHideTimer = null;
    if (_captureWorker.runsSynchronouslyInTests) {
      return;
    }
    final session = _session;
    _mfLoupeAutoHideTimer = Timer(
      const Duration(milliseconds: LayoutConstants.mfLoupeAutoHideDurationMs),
      () {
        _mfLoupeAutoHideTimer = null;
        if (!identical(_session, session) ||
            !_currentState.focusExposureHud.isMfDialActive) {
          return;
        }
        endManualFocusGesture();
      },
    );
  }

  /// Restores continuous autofocus tracking on hardware camera without resetting manual exposure (`AF-05`).
  void setAutoFocus() {
    _clearPendingManualFocusQueue();
    _mfLoupeAutoHideTimer?.cancel();
    _mfLoupeAutoHideTimer = null;
    if (_currentState.focusExposureHud.isMfDialActive ||
        _currentState.focusExposureHud.activeLoupe !=
            FocusLoupeMagnification.off ||
        _peakingSensitivityBeforeLoupe != null) {
      endManualFocusGesture();
    }
    _setState(
      _currentState.copyWith(
        isAutoFocus: true,
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          loupeCenterNormalized: const Offset(
            LayoutConstants.verticalCenterRatio,
            LayoutConstants.verticalCenterRatio,
          ),
        ),
      ),
    );
    unawaited(_cameraService.setAutoFocus());
    _refreshViewfinder();
  }

  /// Sets point-of-interest focus and exposure coordinates from a viewfinder tap (`[0.0, 1.0]`).
  void setFocusPoint(double x, double y) {
    _setState(_currentState.copyWith(isAutoFocus: true));
    unawaited(
      tapFocusAndMeterAt(
        Offset(x, y),
        viewportSize: FilmicStudioController._defaultTapFocusViewportSize,
      ),
    );
  }

  /// Toggles the 16-bit Bayer RAW vs 8-bit RGB viewfinder pipeline.
  void toggleBayerRawPipeline() {
    _setState(
      _currentState.copyWith(
        useBayerRawPipeline: !_currentState.useBayerRawPipeline,
      ),
    );
    _refreshViewfinder();
  }

  /// Prompts once on first launch (when no saved GPS preference exists) after
  /// roll restore and camera permission settle, then enables geotagging if
  /// granted or keeps it off if declined/unavailable and persists the choice so
  /// subsequent launches do not re-prompt.
  Future<void> _initStartupGpsLocation(Object session) async {
    final restoreGate = _rollRestoreGate;
    if (restoreGate != null) {
      try {
        await restoreGate;
      } on Object catch (err, st) {
        debugPrint(
          'FilmicStudioController: startup GPS awaited failed roll restore: $err\n$st',
        );
      }
    }
    if (!identical(_session, session) ||
        _hasPromptedStartupGps ||
        _hasUserConfiguredGpsTagging ||
        _isAppBackgrounded) {
      return;
    }
    _hasPromptedStartupGps = true;
    final requestEpoch = _gpsPermissionRequestEpoch;
    _inFlightGpsPermissionEpoch = requestEpoch;
    final GpsPermissionOutcome outcome;
    try {
      outcome = await _gpsLocationService.requestLocationPermission();
    } finally {
      if (_inFlightGpsPermissionEpoch == requestEpoch) {
        _inFlightGpsPermissionEpoch = null;
      }
    }
    if (!identical(_session, session) ||
        _hasUserConfiguredGpsTagging ||
        requestEpoch != _gpsPermissionRequestEpoch) {
      return;
    }
    switch (outcome) {
      case GpsPermissionOutcome.granted:
        _hasUserConfiguredGpsTagging = true;
        _setState(
          _currentState.copyWith(
            gpsTaggingMode: GpsTaggingMode.on,
            gpsFixStatus: GpsFixStatus.acquiring,
            clearLastGpsCoordinates: true,
          ),
        );
        if (!_isAppBackgrounded) {
          _syncGpsTrackingState();
        }
        _markStudioSettingsDirtyAndPersist(_currentState);
      case GpsPermissionOutcome.denied:
        _hasUserConfiguredGpsTagging = true;
        _disableGpsTracking();
        _markStudioSettingsDirtyAndPersist(_currentState);
      case GpsPermissionOutcome.unavailable:
        // Transient timeout or missing desktop GPS hardware: keep off for this
        // session without permanently persisting opt-out.
        _disableGpsTracking();
    }
  }

  void _pauseGpsTrackingForBackground() {
    _gpsLocationSubscription?.cancel();
    _gpsLocationSubscription = null;
  }

  /// Passively re-checks location access after returning from background when
  /// previously denied so granting permission in OS Settings takes effect
  /// immediately without re-prompting or arming polling while still denied.
  Future<void> _recheckDeniedGpsPermissionOnResume(Object session) async {
    await refreshGpsLocation();
    if (!identical(_session, session) ||
        _isAppBackgrounded ||
        _inFlightGpsPermissionEpoch != null ||
        _currentState.gpsTaggingMode != GpsTaggingMode.on ||
        _currentState.gpsFixStatus == GpsFixStatus.denied) {
      return;
    }
    _syncGpsTrackingState(refreshImmediately: false);
  }

  void _disableGpsTracking() {
    _gpsLocationSubscription?.cancel();
    _gpsLocationSubscription = null;
    _setState(
      _currentState.copyWith(
        gpsTaggingMode: GpsTaggingMode.off,
        gpsFixStatus: GpsFixStatus.off,
        clearLastGpsCoordinates: true,
      ),
    );
  }

  /// Sets the GPS geotagging mode for still and video captures.
  void setGpsTaggingMode(GpsTaggingMode mode) {
    final session = _session;
    final wasConfigured = _hasUserConfiguredGpsTagging;
    _hasUserConfiguredGpsTagging = true;
    _hasPromptedStartupGps = true;
    _gpsPermissionRequestEpoch += 1;
    final requestEpoch = _gpsPermissionRequestEpoch;
    if (mode == GpsTaggingMode.off) {
      _inFlightGpsPermissionEpoch = null;
      final wasOff = _currentState.gpsTaggingMode == GpsTaggingMode.off;
      _disableGpsTracking();
      if (!wasConfigured && wasOff) {
        _markStudioSettingsDirtyAndPersist(_currentState);
      }
      return;
    }
    _pauseGpsTrackingForBackground();
    _setState(
      _currentState.copyWith(
        gpsTaggingMode: GpsTaggingMode.on,
        gpsFixStatus: GpsFixStatus.acquiring,
        clearLastGpsCoordinates: true,
      ),
    );
    _inFlightGpsPermissionEpoch = requestEpoch;
    unawaited(
      _gpsLocationService.requestLocationPermission().then(
        (outcome) {
          if (_inFlightGpsPermissionEpoch == requestEpoch) {
            _inFlightGpsPermissionEpoch = null;
          }
          if (session == null ||
              !identical(_session, session) ||
              requestEpoch != _gpsPermissionRequestEpoch ||
              _currentState.gpsTaggingMode != GpsTaggingMode.on) {
            return;
          }
          switch (outcome) {
            case GpsPermissionOutcome.granted:
              if (!_isAppBackgrounded) {
                _syncGpsTrackingState();
              }
            case GpsPermissionOutcome.denied:
              _pauseGpsTrackingForBackground();
              _setState(
                _currentState.copyWith(
                  gpsFixStatus: GpsFixStatus.denied,
                  clearLastGpsCoordinates: true,
                ),
              );
            case GpsPermissionOutcome.unavailable:
              _setState(
                _currentState.copyWith(
                  gpsFixStatus: GpsFixStatus.unavailable,
                  clearLastGpsCoordinates: true,
                ),
              );
              if (!_isAppBackgrounded) {
                _syncGpsTrackingState(refreshImmediately: false);
              }
          }
        },
        onError: (Object err, StackTrace st) {
          if (_inFlightGpsPermissionEpoch == requestEpoch) {
            _inFlightGpsPermissionEpoch = null;
          }
          debugPrint(
            'FilmicStudioController: GPS permission request failed: $err\n$st',
          );
        },
      ),
    );
  }

  void _syncGpsTrackingState({bool refreshImmediately = true}) {
    _gpsLocationSubscription?.cancel();
    _gpsLocationSubscription = null;
    if (_session == null ||
        _isAppBackgrounded ||
        _currentState.gpsTaggingMode != GpsTaggingMode.on) {
      return;
    }
    _gpsLocationSubscription = _gpsLocationService.locationStream.listen(
      _applyGpsLocationSnapshot,
      onError: (Object err) {
        debugPrint('FilmicStudioController: GPS stream error: $err');
      },
    );
    if (refreshImmediately) {
      unawaited(refreshGpsLocation());
    }
  }

  void _applyGpsLocationSnapshot(GpsLocationSnapshot snapshot) {
    if (_session == null ||
        _isAppBackgrounded ||
        _currentState.gpsTaggingMode != GpsTaggingMode.on) {
      return;
    }
    final validCoords = snapshot.status == GpsFixStatus.locked
        ? snapshot.coordinates
        : null;
    _setState(
      _currentState.copyWith(
        gpsFixStatus: snapshot.status,
        lastGpsCoordinates: validCoords,
        clearLastGpsCoordinates: validCoords == null,
      ),
    );
  }

  /// Refreshes the physical GPS coordinate fix from hardware or W3C geolocation.
  Future<void> refreshGpsLocation() async {
    final session = _session;
    final epoch = _gpsPermissionRequestEpoch;
    if (session == null ||
        _isAppBackgrounded ||
        _currentState.gpsTaggingMode != GpsTaggingMode.on) {
      return;
    }
    final snapshot = await _gpsLocationService.queryCurrentLocation();
    if (!identical(_session, session) ||
        _isAppBackgrounded ||
        epoch != _gpsPermissionRequestEpoch ||
        _currentState.gpsTaggingMode != GpsTaggingMode.on) {
      return;
    }
    _applyGpsLocationSnapshot(snapshot);
  }

  void _stepShutterSpeedDial(int deltaSteps) {
    setShutterSpeed(
      _stepStopList(
        _currentState
            .hardwareCapabilities
            .exposureTimeRangeNs
            .effectiveStopsSeconds,
        _currentState.shutterSpeedS,
        deltaSteps,
      ),
    );
  }

  void _stepIsoDial(int deltaSteps) {
    setIso(
      _stepStopList(
        _currentState.hardwareCapabilities.isoRange.effectiveStops,
        _currentState.activeRecipe.iso,
        deltaSteps,
      ),
    );
  }

  double _snapEvToFilmSimHomeIfClose(double candidateEv) {
    final homeEv =
        _currentState.activeRecipe.defaultExposureEv +
        (_currentState.filmLabGradesSelectedPhoto
            ? 0.0
            : _currentState.activePushPullStop.exposureEvOffset);
    return (candidateEv - homeEv).abs() <= AppConstants.evHomeSnapEpsilon
        ? homeEv
        : candidateEv;
  }

  void _stepExposureCompDial(int deltaSteps) {
    final currentThirds =
        (_currentState.activeRecipe.exposureCompensation * evThirdStopDivisor)
            .round();
    final rawEv = ((currentThirds + deltaSteps) / evThirdStopDivisor).clamp(
      AppConstants.minExposureCompEv,
      AppConstants.maxExposureCompEv,
    );
    setExposureCompensation(_snapEvToFilmSimHomeIfClose(rawEv));
  }

  /// Steps the currently focused [ManualDialParameter] by `deltaSteps` detents.
  void stepActiveManualDial(int deltaSteps) {
    if (deltaSteps == 0) {
      return;
    }
    unawaited(
      FilmicHapticService.instance.trigger(
        _currentState.activeDial == ManualDialParameter.exposureComp
            ? HapticPattern.evThird
            : HapticPattern.dialDetent,
      ),
    );
    final recipe = _currentState.activeRecipe;
    switch (_currentState.activeDial) {
      case ManualDialParameter.shutterSpeed:
        _stepShutterSpeedDial(deltaSteps);
      case ManualDialParameter.isoSensitivity:
        _stepIsoDial(deltaSteps);
      case ManualDialParameter.exposureComp:
        _stepExposureCompDial(deltaSteps);
      case ManualDialParameter.grainAmount:
        setGrainAmount(
          _stepBy(recipe.grainAmount, deltaSteps, _fineNormalizedDialStep),
        );
      case ManualDialParameter.grainRoughness:
        setGrainRoughness(
          _stepBy(recipe.grainRoughness, deltaSteps, _grainRoughnessDialStep),
        );
      case ManualDialParameter.halationAmount:
        setHalationAmount(
          _stepBy(recipe.halationAmount, deltaSteps, _fineNormalizedDialStep),
        );
      case ManualDialParameter.contrast:
        setContrast(
          _stepBy(recipe.contrast, deltaSteps, _fineNormalizedDialStep),
        );
      case ManualDialParameter.saturation:
        setSaturation(
          _stepBy(recipe.saturation, deltaSteps, _fineNormalizedDialStep),
        );
      case ManualDialParameter.vignetteAmount:
        setVignetteAmount(
          _stepBy(recipe.vignetteAmount, deltaSteps, _fineNormalizedDialStep),
        );
      case ManualDialParameter.whiteBalanceK:
        if (recipe.smartAwb) {
          setAwbShiftKelvin(
            _stepBy(recipe.awbShiftKelvin, deltaSteps, _awbShiftKelvinDialStep),
          );
        } else {
          setWhiteBalanceTemperature(
            _stepBy(
              recipe.temperature,
              deltaSteps,
              _whiteBalanceKelvinDialStep,
            ),
          );
        }
      case ManualDialParameter.whiteBalanceTint:
        if (recipe.smartAwb) {
          setAwbShiftTint(
            _stepBy(recipe.awbShiftTint, deltaSteps, _awbShiftTintDialStep),
          );
        } else {
          setWhiteBalanceTint(
            _stepBy(recipe.tint, deltaSteps, _whiteBalanceTintDialStep),
          );
        }
      case ManualDialParameter.focusDistance:
        setFocusDistance(
          _stepFocusDistanceByDetents(_currentState.focusDistanceM, deltaSteps),
        );
    }
  }

  /// Sets the currently active [ManualDialParameter] from a normalized `[0.0, 1.0]` Vernier scale position.
  void setActiveManualDialNormalized(double normalized) {
    final t = normalized.clamp(0.0, 1.0);
    switch (_currentState.activeDial) {
      case ManualDialParameter.shutterSpeed:
        setShutterSpeed(
          _normalizedStop(
            _currentState
                .hardwareCapabilities
                .exposureTimeRangeNs
                .effectiveStopsSeconds,
            t,
          ),
        );
      case ManualDialParameter.isoSensitivity:
        setIso(
          _normalizedStop(
            _currentState.hardwareCapabilities.isoRange.effectiveStops,
            t,
          ),
        );
      case ManualDialParameter.exposureComp:
        setExposureCompensation(
          _lerpRange(
            AppConstants.minExposureCompEv,
            AppConstants.maxExposureCompEv,
            t,
          ),
        );
      case ManualDialParameter.grainAmount:
        setGrainAmount(t);
      case ManualDialParameter.grainRoughness:
        setGrainRoughness(t * AppConstants.maxGrainRoughness);
      case ManualDialParameter.halationAmount:
        setHalationAmount(t);
      case ManualDialParameter.contrast:
        setContrast(
          _lerpRange(AppConstants.minContrast, AppConstants.maxContrast, t),
        );
      case ManualDialParameter.saturation:
        setSaturation(
          _lerpRange(AppConstants.minSaturation, AppConstants.maxSaturation, t),
        );
      case ManualDialParameter.vignetteAmount:
        setVignetteAmount(t);
      case ManualDialParameter.whiteBalanceK:
        if (_currentState.activeRecipe.smartAwb) {
          setAwbShiftKelvin(
            _lerpRange(
              AppConstants.minAwbShiftKelvin,
              AppConstants.maxAwbShiftKelvin,
              t,
            ),
          );
        } else {
          setWhiteBalanceTemperature(
            _lerpRange(
              AppConstants.minTemperatureK,
              AppConstants.maxTemperatureK,
              t,
            ),
          );
        }
      case ManualDialParameter.whiteBalanceTint:
        if (_currentState.activeRecipe.smartAwb) {
          setAwbShiftTint(
            _lerpRange(
              AppConstants.minAwbShiftTint,
              AppConstants.maxAwbShiftTint,
              t,
            ),
          );
        } else {
          setWhiteBalanceTint(
            _lerpRange(AppConstants.minTint, AppConstants.maxTint, t),
          );
        }
      case ManualDialParameter.focusDistance:
        setFocusDistance(AppConstants.focusDistanceFromNormalized(t));
    }
  }

  /// Resets the specified [ManualDialParameter] to its canonical Film Sim preset or camera default.
  void resetManualDial(ManualDialParameter parameter) {
    final baseline = activeFilmSimBaselineRecipe;
    switch (parameter) {
      case ManualDialParameter.shutterSpeed:
        setShutterSpeed(AppConstants.defaultShutterSpeedS);
      case ManualDialParameter.isoSensitivity:
        setIso(baseline.iso);
      case ManualDialParameter.exposureComp:
        resetEvToFilmSimDefault();
      case ManualDialParameter.grainAmount:
        setGrainAmount(baseline.grainAmount);
      case ManualDialParameter.grainRoughness:
        setGrainRoughness(baseline.grainRoughness);
      case ManualDialParameter.halationAmount:
        setHalationAmount(baseline.halationAmount);
      case ManualDialParameter.contrast:
        setContrast(baseline.contrast);
      case ManualDialParameter.saturation:
        setSaturation(baseline.saturation);
      case ManualDialParameter.vignetteAmount:
        setVignetteAmount(baseline.vignetteAmount);
      case ManualDialParameter.whiteBalanceK:
        if (_currentState.activeRecipe.smartAwb) {
          setAwbShiftKelvin(baseline.awbShiftKelvin);
        } else if (!baseline.smartAwb) {
          setWhiteBalanceTemperature(baseline.temperature);
        } else {
          resetWbToFilmSimDefault();
        }
      case ManualDialParameter.whiteBalanceTint:
        if (_currentState.activeRecipe.smartAwb) {
          setAwbShiftTint(baseline.awbShiftTint);
        } else if (!baseline.smartAwb) {
          setWhiteBalanceTint(baseline.tint);
        } else {
          resetWbToFilmSimDefault();
        }
      case ManualDialParameter.focusDistance:
        setAutoFocus();
    }
  }
}
