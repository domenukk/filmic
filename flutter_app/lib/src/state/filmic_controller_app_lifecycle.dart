part of 'filmic_controller.dart';

/// App backgrounding and long-absence warm session reset lifecycle for
/// [FilmicStudioController].
extension FilmicStudioControllerAppLifecycleX on FilmicStudioController {
  /// Records the background timestamp and flushes the active camera session immediately when the app leaves the foreground.
  void _onAppBackgrounded() {
    _lastBackgroundedAt ??= _clockNow();
    _hasDirtyCameraSession = true;
    unawaited(flushPersistedCameraSession());
  }

  /// Evaluates how long the app was in the background and, if the absence exceeded
  /// [AppConstants.warmSessionResetThreshold], resets the session to the main
  /// camera viewfinder on the default uncropped rear main camera while keeping
  /// the last-picked film simulation and recipe.
  bool _prepareResumeAndCheckLongAbsence() {
    final backgroundedAt = _lastBackgroundedAt;
    _lastBackgroundedAt = null;
    if (backgroundedAt == null) {
      return false;
    }
    final absence = _clockNow().difference(backgroundedAt);
    if (absence < AppConstants.warmSessionResetThreshold) {
      return false;
    }
    if (_currentState.filmLabGradesSelectedPhoto) {
      finishPhotoEdit(
        keepChanges: true,
        returnTo: WorkspaceTab.viewfinder,
      );
    }
    _savedRearCameraLensFocalMm = null;
    _isSessionLensSettled = false;
    _hasUserSelectedLens = false;
    final currentCaps = _currentState.hardwareCapabilities;
    final rearMainCameraSpec = currentCaps.physicalCameras
        .where((spec) => spec.lensFacing == CameraLensFacing.back)
        .firstOrNull;
    final backCaps = currentCaps.lensFacing == CameraLensFacing.front
        ? currentCaps.copyWith(
            lensFacing: CameraLensFacing.back,
            cameraId: rearMainCameraSpec?.cameraId ?? currentCaps.cameraId,
          )
        : currentCaps;
    final rearPhysicalCameras = _probePhysicalCameras(backCaps);
    final rearProbedState = _currentState.copyWith(
      hardwareCapabilities: backCaps,
      availablePhysicalCameras: rearPhysicalCameras,
      clearLensFocalMm: true,
    );
    final defaultStop = rearProbedState.defaultFocalStop;
    final targetCameraId = defaultStop?.physicalCameraId ??
        backCaps.cameraId ??
        _currentState.focusExposureHud.activePhysicalCameraId;
    final resetState = rearProbedState.copyWith(
      activeWorkspace: WorkspaceTab.viewfinder,
      lensFocalMm: defaultStop?.framedFocalMm,
      clearLensFocalMm: defaultStop == null,
      framingViewMode: FramingViewMode.cropView,
      selfTimer: SelfTimerDuration.off,
      isAutoFocus: true,
      isAutoExposure: true,
      focusExposureHud: _currentState.focusExposureHud.copyWith(
        activePhysicalCameraId: targetCameraId,
        clearFocusReticle: true,
        loupeCenterNormalized: const Offset(
          LayoutConstants.verticalCenterRatio,
          LayoutConstants.verticalCenterRatio,
        ),
        afLocked: false,
        aeAfLocked: false,
        exposureBiasEv: 0.0,
        isMfDialActive: false,
        activeLoupe: FocusLoupeMagnification.off,
        clearTrackedSubject: true,
        clearTrackingAnchor: true,
      ),
    );
    _setState(
      resetState.copyWith(
        focusExposureHud: resetState.focusExposureHud.copyWith(
          dofZone: resetState.computeActiveSensorDofZone(_bridge),
        ),
      ),
    );
    return true;
  }
}
