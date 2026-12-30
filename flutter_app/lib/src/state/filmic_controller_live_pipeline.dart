part of 'filmic_controller.dart';

/// Reactive thermal & camera system pressure state updated from native telemetry.
final cameraThermalPressureProvider =
    NotifierProvider<CameraThermalPressureNotifier, CameraThermalPressure>(
      CameraThermalPressureNotifier.new,
    );

/// Notifier holding the latest deduplicated [CameraThermalPressure] snapshot.
class CameraThermalPressureNotifier extends Notifier<CameraThermalPressure> {
  @override
  CameraThermalPressure build() => CameraThermalPressure.nominal;

  void setPressure(CameraThermalPressure next) {
    if (!ref.mounted || state == next) {
      return;
    }
    state = next;
  }
}

final Expando<StreamSubscription<CameraThermalPressure>>
_thermalPressureSubscriptions =
    Expando<StreamSubscription<CameraThermalPressure>>(
      'thermalPressureSubscription',
    );

/// Live camera preview stream subscriptions, orientation adaptation, and
/// latest-wins frame development pipeline for [FilmicStudioController].
extension FilmicStudioControllerLivePipelineX on FilmicStudioController {
  /// Latest device thermal & camera system pressure state.
  CameraThermalPressure get thermalPressure => _ref.mounted
      ? _ref.read(cameraThermalPressureProvider)
      : CameraThermalPressure.nominal;

  /// Updates the active thermal pressure state when this controller session is live.
  void updateThermalPressure(CameraThermalPressure pressure) {
    if (_session == null || !_ref.mounted) {
      return;
    }
    _ref.read(cameraThermalPressureProvider.notifier).setPressure(pressure);
  }

  /// Returns `true` when the active live viewfinder or Film Lab requires an
  /// ungraded BMP alongside the graded frame (Split Compare, Hold Original,
  /// Log Flat View, Film Lab live preview, or active Log video recording).
  static bool needsUngradedLiveBmp(FilmicStudioState state) =>
      (state.activeWorkspace == WorkspaceTab.filmLab &&
          !state.filmLabGradesSelectedPhoto) ||
      state.splitCompareEnabled ||
      state.holdingOriginalCompare ||
      ((state.captureMode == CaptureMode.video ||
              state.recordingState is RecordingActive) &&
          state.logFlatViewEnabled) ||
      ((state.recordingState is RecordingActive ||
              state.recordingState is RecordingArming) &&
          state.logRecordingEnabled &&
          state.livePreviewSurface != LivePreviewSurface.flutterTexture);

  /// Returns `true` when the live UI must paint/consume bitmap preview frames
  /// directly (disabling zero-copy `FlutterTexture` scope-only throttling).
  static bool needsLiveBitmapOverlay(FilmicStudioState state) =>
      needsUngradedLiveBmp(state) ||
      state.focusExposureHud.activeLoupe != FocusLoupeMagnification.off ||
      ((state.recordingState is RecordingActive ||
              state.recordingState is RecordingArming) &&
          state.livePreviewSurface != LivePreviewSurface.flutterTexture) ||
      (state.inFlightCaptureFrameId != null && state.liveFrame == null);

  /// Returns `true` when active scopes, top-plate histogram, live video
  /// telemetry (audio VU / elapsed), manual-focus rangefinder patch, tap-AF
  /// reticle, subject tracker, or AF lock need the ~11 Hz
  /// `textureScopePollInterval` cadence while `FlutterTexture` is live;
  /// otherwise the secondary worker idles at 1 Hz (`textureIdlePollInterval`).
  static bool needsLiveScopeOrAfPolling(FilmicStudioState state) =>
      state.showLiveScopes ||
      state.showRangefinderHistogram ||
      state.recordingState is RecordingActive ||
      state.recordingState is RecordingArming ||
      !state.isAutoFocus ||
      state.focusExposureHud.focusReticleNormalized != null ||
      state.focusExposureHud.trackedSubject != null ||
      state.focusExposureHud.afLocked;

  /// Develops every preview frame the camera pushes (or, for the web GPU
  /// canvas, ingests its async scope readbacks) and listens to gravity samples
  /// for S4 orientation and horizon roll. A stream error or end turns the state
  /// into [LiveCameraUnavailable] (plate + Retry).
  void _startPreviewSubscription(Object session, int attempt) {
    bool isCurrent() =>
        identical(_session, session) && attempt == _connectAttempt;
    void onError(Object error, StackTrace stack) {
      if (!isCurrent()) {
        return;
      }
      if (_activeCameraSwitchFuture != null || _isCapturingStill) {
        debugPrint(
          'FilmicStudioController: ignoring transient preview error during camera switch/capture: $error',
        );
        return;
      }
      _markLiveCameraLost(error.toString());
    }

    void onDone() {
      if (isCurrent() && _activeCameraSwitchFuture == null) {
        _markLiveCameraLost(StringConstants.liveCameraStreamEnded);
      }
    }

    switch (_currentState.livePreviewSurface) {
      case LivePreviewSurface.gpuCanvas:
        _gpuReadbackSubscription = _cameraService.gpuViewfinderReadbacks.listen(
          (readback) {
            if (isCurrent()) {
              _ingestGpuReadback(readback);
            }
          },
          onError: onError,
          onDone: onDone,
        );
      case LivePreviewSurface.flutterTexture:
      case LivePreviewSurface.bitmapFrames:
        _previewSubscription = _cameraService.previewFrames.listen(
          (frame) {
            if (isCurrent()) {
              _LiveFramePerf.onArrived();
              _developLiveFrame(frame, isNewCameraFrame: true);
            }
          },
          onError: onError,
          onDone: onDone,
        );
        final initialFrame = _cameraService.pollLiveCameraRgbFrame();
        if (initialFrame != null && isCurrent()) {
          _developLiveFrame(initialFrame, isNewCameraFrame: true);
        }
    }
    _previewTextureIdSubscription = _cameraService.previewTextureIds.listen((
      _,
    ) {
      if (isCurrent()) {
        _syncLivePreviewSurfaceFromCameraService();
      }
    });
    _ensureGravitySubscription();
  }

  /// Keeps the device gravity sensor subscription active across both live camera
  /// and Calibration Bench modes so orientation & horizon roll never stall.
  void _ensureGravitySubscription() {
    final session = _session;
    if (session == null) {
      return;
    }
    _gravitySubscription ??= _cameraService.orientationSamples.listen(
      (sample) {
        if (identical(_session, session)) {
          updateGravity(
            sample.gravity,
            displayRotationDegrees: sample.displayRotationDegrees,
          );
        }
      },
      onError: (Object error, StackTrace stack) {
        debugPrint('FilmicStudioController: gravity sensor error: $error');
        if (identical(_session, session)) {
          _resetHorizonLevelState();
        }
      },
    );
    _ensureThermalPressureSubscription();
  }

  /// Subscribes once per live session to deduplicated native thermal & system
  /// pressure telemetry; cancelled cleanly in [_stopPreviewSubscription].
  void _ensureThermalPressureSubscription() {
    final session = _session;
    if (session == null || _thermalPressureSubscriptions[this] != null) {
      return;
    }
    final latest = _cameraService.latestThermalPressure;
    if (latest != _ref.read(cameraThermalPressureProvider)) {
      _ref.read(cameraThermalPressureProvider.notifier).setPressure(latest);
    }
    _thermalPressureSubscriptions[this] = _cameraService.thermalPressureStream
        .listen(
          (pressure) {
            if (identical(_session, session)) {
              updateThermalPressure(pressure);
            }
          },
          onError: (Object error, StackTrace stack) {
            debugPrint(
              'FilmicStudioController: thermal telemetry error: $error\n$stack',
            );
          },
        );
  }

  /// Dynamically adapts the live camera preview dimensions when the display rotates
  /// between portrait and landscape (e.g. rotating device or unfolding foldable).
  Future<void> adaptViewfinderOrientation({required bool isLandscape}) async {
    if (_lastViewfinderViewportSize.width > 0.0 &&
        _lastViewfinderViewportSize.height > 0.0 &&
        (_lastViewfinderViewportSize.width >
                _lastViewfinderViewportSize.height) !=
            isLandscape) {
      _lastViewfinderViewportSize = Size(
        _lastViewfinderViewportSize.height,
        _lastViewfinderViewportSize.width,
      );
    }
    final orientationChanged = _currentState.isLandscape != isLandscape;
    if (orientationChanged) {
      _setState(_currentState.copyWith(isLandscape: isLandscape));
    } else if (_currentState.feedSourceMode ==
            CameraFeedSourceMode.webOrDeviceCamera &&
        (_cameraService.isLiveCameraStreaming ||
            _currentState.isCameraConnected)) {
      return;
    }
    final streamSize = _cameraService.liveStreamSize(isLandscape: isLandscape);
    if (_currentState.feedSourceMode ==
        CameraFeedSourceMode.webOrDeviceCamera) {
      if (_cameraService.isLiveCameraStreaming ||
          _currentState.isCameraConnected) {
        final activeFacing = _currentState.hardwareCapabilities.lensFacing;
        final liveStream = await _cameraService.startLiveStream(
          width: streamSize.width,
          height: streamSize.height,
          lensFacing: activeFacing,
        );
        if (_currentState.hardwareCapabilities.lensFacing != activeFacing) {
          return;
        }
        final nextSurface = _resolvePreviewSurface(
          liveStream.started,
          liveStream,
        );
        final serviceCaps = _cameraService.capabilities;
        final updatedCaps =
            serviceCaps.hasCameraHardware &&
                serviceCaps.lensFacing == activeFacing
            ? serviceCaps
            : _currentState.hardwareCapabilities;
        final resolvedCameraId =
            updatedCaps.activePhysicalCameraId ??
            updatedCaps.cameraId ??
            _currentState.focusExposureHud.activePhysicalCameraId;
        final cameraChanged =
            resolvedCameraId != null &&
            resolvedCameraId !=
                _currentState.focusExposureHud.activePhysicalCameraId;
        final nextPhysicalCameras = cameraChanged
            ? _probePhysicalCameras(updatedCaps)
            : _currentState.availablePhysicalCameras;
        final nextApertures = cameraChanged
            ? _probeCameraApertures(updatedCaps)
            : _currentState.cameraApertureFNumbers;
        final nextAperture = cameraChanged
            ? (updatedCaps.apertureFNumber ?? nextApertures[resolvedCameraId])
            : _currentState.liveApertureFNumber;
        if (cameraChanged) {
          _hardwareActivePhysicalCameraId = resolvedCameraId;
        }
        _setState(
          _currentState.copyWith(
            hardwareCapabilities: updatedCaps,
            availablePhysicalCameras: nextPhysicalCameras,
            cameraApertureFNumbers: nextApertures,
            liveApertureFNumber: nextAperture,
            clearLiveApertureFNumber: nextAperture == null,
            focusExposureHud: cameraChanged
                ? _currentState.focusExposureHud.copyWith(
                    activePhysicalCameraId: resolvedCameraId,
                  )
                : _currentState.focusExposureHud,
            livePreviewSurface: nextSurface,
            previewTextureId: liveStream.started
                ? liveStream.previewTextureId
                : null,
            clearPreviewTextureId:
                !liveStream.started || liveStream.previewTextureId == null,
            previewTextureWidth: liveStream.started
                ? liveStream.previewTextureWidth
                : null,
            previewTextureHeight: liveStream.started
                ? liveStream.previewTextureHeight
                : null,
            clearPreviewTextureDimensions:
                !liveStream.started || !liveStream.hasValidTextureDimensions,
            previewRenderMode: liveStream.previewRenderMode,
          ),
        );
        syncCameraStateAfterHardwareSwitch(isCameraFlip: false);
        EngineFrameStreamPump.requestImmediateFirstFrame();
        final activeCrop = _currentState.effectiveViewfinderCropFactor;
        if (_currentState.framingViewMode == FramingViewMode.cropView &&
            activeCrop > LayoutConstants.unscaledCropFactor) {
          await _cameraService.setZoomFactor(activeCrop);
        }
      }
    } else {
      _refreshViewfinder();
    }
  }

  void _markLiveCameraLost(String reason) {
    debugPrint('FilmicStudioController: live camera lost: $reason');
    _stopPreviewSubscription();
    _cameraService.disableLiveCamera();
    _setState(
      _currentState.copyWith(
        liveCameraStatus: LiveCameraUnavailable(reason: reason),
        clearLiveFrame: true,
        clearDisplayedAutoExposure: true,
        livePreviewSurface: LivePreviewSurface.bitmapFrames,
        clearPreviewTextureId: true,
        previewRenderMode: PreviewRenderMode.engineFrameStream,
      ),
    );
  }

  void _stopPreviewSubscription() {
    _lastLiveCameraFrame = null;
    _pendingLiveCameraFrame = null;
    _pendingLiveFrameSceneChanged = false;
    _loggedLiveFrameSkipInFlight = false;
    for (final sub in <StreamSubscription<Object?>?>[
      _previewSubscription,
      _previewTextureIdSubscription,
      _gpuReadbackSubscription,
      _thermalPressureSubscriptions[this],
    ]) {
      if (sub != null) {
        unawaited(sub.cancel());
      }
    }
    _previewSubscription = null;
    _previewTextureIdSubscription = null;
    _gpuReadbackSubscription = null;
    _thermalPressureSubscriptions[this] = null;
  }

  bool _shouldSkipLiveFrameDevelop() {
    if (EngineFrameStreamPump.pausedOffscreen ||
        _currentState.filmLabGradesSelectedPhoto) {
      return true;
    }
    final recordingNeedsDartFrames =
        _currentState.recordingState is RecordingActive &&
        _currentState.livePreviewSurface != LivePreviewSurface.flutterTexture;
    return _currentState.activeWorkspace != WorkspaceTab.viewfinder &&
        _currentState.activeWorkspace != WorkspaceTab.filmLab &&
        !recordingNeedsDartFrames &&
        _currentState.liveFrame != null;
  }

  /// Grades one camera frame with the active recipe into the viewfinder.
  ///
  /// Uses single-slot latest-wins coalescing so rapid slider changes or frame
  /// arrivals supersede any intermediate state without blocking the UI thread.
  void _developLiveFrame(
    CapturedRgbCameraFrame cameraFrame, {
    bool isNewCameraFrame = false,
    int? arrivalTapEpochOverride,
  }) {
    _lastLiveCameraFrame = cameraFrame;
    final lockedAt = _afLockedAt;
    final hasFreshSceneChange =
        isNewCameraFrame &&
        cameraFrame.afSceneChanged &&
        _currentState.focusExposureHud.afLocked &&
        lockedAt != null &&
        _clockNow().difference(lockedAt).inMilliseconds >=
            LayoutConstants.afSceneChangeReleaseGracePeriodMs;
    if (_shouldSkipLiveFrameDevelop()) {
      return;
    }
    if (_isDevelopingLiveFrame) {
      _pendingLiveCameraFrame = cameraFrame;
      if (hasFreshSceneChange) {
        _pendingLiveFrameSceneChanged = true;
        _pendingLiveFrameSceneChangeTapEpoch =
            arrivalTapEpochOverride ?? _focusTapEpoch;
      }
      return;
    }
    _isDevelopingLiveFrame = true;
    final consumeSceneChanged =
        hasFreshSceneChange || _pendingLiveFrameSceneChanged;
    final sceneChangeTapEpoch = hasFreshSceneChange
        ? (arrivalTapEpochOverride ?? _focusTapEpoch)
        : _pendingLiveFrameSceneChangeTapEpoch;
    _pendingLiveFrameSceneChanged = false;
    final frameEpoch = _cameraSwitchEpoch;
    final nextTime =
        _currentState.simulationTimeSec + AppConstants.viewfinderTimeStepS;
    final focusDeltaM = _currentState.focusDistanceM - _lastFocusM;
    final shouldComputeRangefinder =
        !_currentState.isAutoFocus ||
        _currentState.focusExposureHud.focusReticleNormalized != null ||
        focusDeltaM.abs() > AppConstants.rangefinderFocusEpsilonM;
    final needsUngradedBmp = needsUngradedLiveBmp(_currentState);
    // Live camera frames are 8-bit display-referred sRGB, never Log-encoded.
    final gradingRecipe = _currentState
        .effectiveLivePreviewGradingRecipeForFrame(cameraFrame)
        .copyWith(time: nextTime, logMode: SensorLogMode.linearScene.toRust());
    final screenAfReq =
        _LiveFramePerf.shouldEvaluateLiveAf(
          hasHardwareFaces: cameraFrame.detectedFaces.isNotEmpty,
          hasTrackedSubject:
              _currentState.focusExposureHud.trackedSubject != null,
          hasSmartDefaultRegion:
              _currentState.focusExposureHud.lastMappedSensorRegion != null,
        )
        ? _buildAfTrackingRequestForFrame(
            width: cameraFrame.width,
            height: cameraFrame.height,
            hardwareFaces: cameraFrame.detectedFaces,
          )
        : null;
    final afTrackingRequest = _isSubjectTrackerLatched
        ? null
        : _toWorkerRgbSpaceTrackingRequest(screenAfReq);
    _dispatchLiveFrameWorkerDevelop(
      cameraFrame: cameraFrame,
      gradingRecipe: gradingRecipe,
      needsUngradedBmp: needsUngradedBmp,
      shouldComputeRangefinder: shouldComputeRangefinder,
      focusDeltaM: focusDeltaM,
      afTrackingRequest: afTrackingRequest,
      frameEpoch: frameEpoch,
      nextTime: nextTime,
      consumeSceneChanged: consumeSceneChanged,
      sceneChangeTapEpoch: sceneChangeTapEpoch,
    );
  }

  void _dispatchLiveFrameWorkerDevelop({
    required CapturedRgbCameraFrame cameraFrame,
    required FilmRecipe gradingRecipe,
    required bool needsUngradedBmp,
    required bool shouldComputeRangefinder,
    required double focusDeltaM,
    required AfTrackingRequest? afTrackingRequest,
    required int frameEpoch,
    required double nextTime,
    required bool consumeSceneChanged,
    required int sceneChangeTapEpoch,
  }) {
    final perfStartMs = _LiveFramePerf.now();
    final usesZeroCopyTextureScopeOnly =
        _currentState.livePreviewSurface == LivePreviewSurface.flutterTexture &&
        !needsUngradedBmp &&
        _currentState.focusExposureHud.activeLoupe ==
            FocusLoupeMagnification.off &&
        (_currentState.inFlightCaptureFrameId == null ||
            _currentState.liveFrame != null);
    final previewQuality = usesZeroCopyTextureScopeOnly
        ? AppConstants.livePreviewTextureScopeQuality
        : (needsUngradedBmp
              ? AppConstants.livePreviewJpegQuality
              : AppConstants.livePreviewGradedOnlyQuality);
    unawaited(
      _captureWorker
          .developLiveViewfinderFrameAndTrack(
            rgbBytes: cameraFrame.rgbBytes,
            width: cameraFrame.width,
            height: cameraFrame.height,
            recipe: gradingRecipe,
            stockId: _currentState.activeStockId,
            jpegQuality: previewQuality,
            computeRangefinder: shouldComputeRangefinder,
            prevPeakSharpness: _runningPeakSharpness,
            prevSharpness: _lastSharpness,
            dialDeltaM: focusDeltaM,
            afTrackingRequest: afTrackingRequest,
          )
          .then(
            (output) {
              _loggedLiveFrameSkipInFlight = false;
              if (!usesZeroCopyTextureScopeOnly &&
                  frameEpoch == _cameraSwitchEpoch &&
                  _previewSubscription != null &&
                  _currentState.inFlightCaptureFrameId == null &&
                  !_isCapturingStill &&
                  !_captureQueue.hasActiveOrPendingWork &&
                  _currentState.feedSourceMode ==
                      CameraFeedSourceMode.webOrDeviceCamera &&
                  !EngineFrameStreamPump.pausedOffscreen) {
                EngineFrameStreamPump.reportCompletedLiveGradeMs(
                  output.developed.processingTimeMs,
                );
              }
              _LiveFramePerf.onDeveloped(
                startedAtMs: perfStartMs,
                rustMs: output.developed.processingTimeMs,
                backend: output.developed.executionBackend,
              );
              final applyWatch = Stopwatch()..start();
              _applyDevelopedLiveFrameOutput(
                output: output,
                cameraFrame: cameraFrame,
                frameEpoch: frameEpoch,
                nextTime: nextTime,
                consumeSceneChanged: consumeSceneChanged,
                sceneChangeTapEpoch: sceneChangeTapEpoch,
              );
              _LiveFramePerf.onApplied(applyWatch.elapsedMicroseconds);
            },
            onError: (Object error, StackTrace stack) {
              if (frameEpoch != _cameraSwitchEpoch) {
                debugPrint(
                  'FilmicStudioController: dropped stale _developLiveFrame after camera/posture switch: $error',
                );
                return;
              }
              if (error is LivePreviewFrameSkippedError) {
                if (!_loggedLiveFrameSkipInFlight) {
                  _loggedLiveFrameSkipInFlight = true;
                  debugPrint(
                    'FilmicStudioController: pausing live preview frames under worker backpressure: ${error.message}',
                  );
                }
                return;
              }
              debugPrint(
                'FilmicStudioController: _developLiveFrame failed: $error\n$stack',
              );
            },
          )
          .whenComplete(() {
            _isDevelopingLiveFrame = false;
            final pending = _pendingLiveCameraFrame;
            _pendingLiveCameraFrame = null;
            if (pending != null && _session != null) {
              _developLiveFrame(pending);
            }
          }),
    );
  }

  void _applyDevelopedLiveFrameOutput({
    required LiveFrameDevelopOutput output,
    required CapturedRgbCameraFrame cameraFrame,
    required int frameEpoch,
    required double nextTime,
    required bool consumeSceneChanged,
    required int sceneChangeTapEpoch,
  }) {
    if (frameEpoch != _cameraSwitchEpoch) {
      return;
    }
    final developed = output.developed;
    final switchedAt = _cameraSwitchStartedAt;
    final isZeroCopyTexture =
        _currentState.livePreviewSurface == LivePreviewSurface.flutterTexture &&
        _currentState.previewTextureId != null;
    if (!isZeroCopyTexture &&
        switchedAt != null &&
        _currentState.liveFrame != null &&
        DateTime.now().difference(switchedAt) < _cameraSwitchAeWarmupWindow &&
        developed.scopes.meanLumaIre < _cameraSwitchBlackFrameMaxIre) {
      // Black AE warm-up frame from a just-opened physical camera: keep
      // showing the previous bitmap frame instead of flashing black. Skip this
      // gate when zero-copy FlutterTexture is already presenting live frames,
      // otherwise a dim new camera stalls aspect ratio and telemetry for 1.5 s.
      return;
    }
    final computedPatch = output.computedPatch;
    if (computedPatch != null) {
      _runningPeakSharpness = computedPatch.peakSharpness;
      _lastSharpness = computedPatch.currentSharpness;
      _lastFocusM = _currentState.focusDistanceM;
    }
    final liveStream = _cameraService.liveStreamState;
    final nextSurface = _resolvePreviewSurface(true, liveStream);
    final effectiveUngradedBmp =
        needsUngradedLiveBmp(_currentState) &&
            developed.ungradedBmpBytes.isEmpty
        ? developed.previewBmpBytes
        : developed.ungradedBmpBytes;
    final wasAfLockedBeforeSync = _currentState.focusExposureHud.afLocked;
    final lockedAtBeforeSync = _afLockedAt;
    final synced = _syncSensorExposureAndFocus(cameraFrame);
    final nextShutterSpeedS = synced.shutterSpeedS;
    final nextRecipe = synced.recipe;
    final nextFocusDistanceM = synced.focusDistanceM;
    final nextHud = synced.hud;
    final nextBounded = synced.isBounded;
    final nextShutterBounded = synced.isShutterBounded;
    final nextIsoBounded = synced.isIsoBounded;
    final nextLiveFrame = LiveViewfinderFrame(
      width: developed.width,
      height: developed.height,
      gradedBmpBytes: developed.previewBmpBytes,
      ungradedBmpBytes: effectiveUngradedBmp,
      scopes: developed.scopes,
      executionBackend: developed.executionBackend,
      processingTimeMs: developed.processingTimeMs,
    );
    final warmCount = (_warmFramesDevelopedForConnect[this] ?? 0) + 1;
    _warmFramesDevelopedForConnect[this] = warmCount;
    final nextLiveStatus =
        _currentState.feedSourceMode ==
                CameraFeedSourceMode.webOrDeviceCamera &&
            _currentState.liveCameraStatus is! LiveCameraStreaming &&
            (_captureWorker.runsSynchronouslyInTests ||
                warmCount >= _minLiveStreamWarmupFrames)
        ? const LiveCameraStreaming()
        : _currentState.liveCameraStatus;
    final newlyStreaming =
        nextLiveStatus is LiveCameraStreaming &&
        _currentState.liveCameraStatus is! LiveCameraStreaming;
    if (newlyStreaming && _currentState.captureStatus is CaptureStatusFailed) {
      _disarmErrorStatusTimer();
    }
    final resolvedFrameCamId =
        cameraFrame.activePhysicalCameraId ?? cameraFrame.cameraId;
    final constituentOptics = _resolveLiveConstituentOptics(
      cameraFrame: cameraFrame,
      hud: nextHud,
      nextFocusDistanceM: nextFocusDistanceM,
    );
    final nextAudioTelemetry =
        cameraFrame.audioRmsLinear != null &&
            cameraFrame.audioPeakLinear != null
        ? LiveAudioLevelTelemetry.fromLinearAmplitude(
            rmsLinear: cameraFrame.audioRmsLinear!,
            peakLinear: cameraFrame.audioPeakLinear!,
          )
        : _currentState.liveAudioTelemetry;
    final nextRecordingState = _captureLiveVideoFrameForAtomicState(
      (_currentState.logFlatViewEnabled || _currentState.logRecordingEnabled)
          ? (developed.ungradedBmpBytes.isNotEmpty
                ? developed.ungradedBmpBytes
                : developed.previewBmpBytes)
          : developed.previewBmpBytes,
    );
    StartupTrace.markOnce('first live viewfinder frame');
    final prevRecipe = _currentState.activeRecipe;
    final onlyExposureNsJitter =
        _currentState.isAutoExposure &&
        nextRecipe.iso == prevRecipe.iso &&
        areFilmRecipesValueEqual(
          nextRecipe.copyWith(exposureTimeNs: prevRecipe.exposureTimeNs),
          prevRecipe,
        );
    final syncedEditDoc =
        identical(nextRecipe, prevRecipe) || onlyExposureNsJitter
        ? (document: _currentState.activeEditDocument, clear: false)
        : _resolveUpdatedEditDocument(nextRecipe);
    _setState(
      _currentState.copyWith(
        simulationTimeSec: nextTime,
        shutterSpeedS: nextShutterSpeedS,
        activeRecipe: nextRecipe,
        activeEditDocument: syncedEditDoc.document,
        clearActiveEditDocument: syncedEditDoc.clear,
        isAutoExposureBounded: nextBounded,
        isAutoExposureShutterBounded: nextShutterBounded,
        isAutoExposureIsoBounded: nextIsoBounded,
        displayedAutoIso: synced.displayedAutoIso,
        displayedAutoShutterSpeedS: synced.displayedAutoShutterSpeedS,
        aeExposureTargetOffsetEv: _currentState.isAutoExposure
            ? cameraFrame.aeExposureTargetOffsetEv
            : null,
        clearAeExposureTargetOffsetEv:
            !_currentState.isAutoExposure ||
            cameraFrame.aeExposureTargetOffsetEv == null,
        isHardwareAdjustingExposure:
            _currentState.isAutoExposure && cameraFrame.isAdjustingExposure,
        autoExposureShortfallEv: _currentState.isAutoExposure
            ? cameraFrame.sensorExposureShortfallEv
            : 0.0,
        focusDistanceM: nextFocusDistanceM,
        lensFocalMm: constituentOptics.lensFocalMm,
        cameraApertureFNumbers: constituentOptics.cameraApertureFNumbers,
        liveApertureFNumber: constituentOptics.liveApertureFNumber,
        clearLiveApertureFNumber: constituentOptics.liveApertureFNumber == null,
        focusExposureHud: constituentOptics.hud,
        liveCameraStatus: nextLiveStatus,
        captureStatus:
            newlyStreaming && _currentState.captureStatus is CaptureStatusFailed
            ? const CaptureStatusIdle()
            : _currentState.captureStatus,
        clearLastCaptureFailureMessage: newlyStreaming,
        livePreviewSurface: nextSurface,
        previewTextureId: liveStream.previewTextureId,
        clearPreviewTextureId: liveStream.previewTextureId == null,
        previewTextureWidth: liveStream.previewTextureWidth,
        previewTextureHeight: liveStream.previewTextureHeight,
        clearPreviewTextureDimensions: !liveStream.hasValidTextureDimensions,
        previewRenderMode: liveStream.previewRenderMode,
        rangefinderPatch: computedPatch ?? _currentState.rangefinderPatch,
        liveFrameCropFactor: cameraFrame.cropFactor,
        liveFrameCameraId: resolvedFrameCamId,
        clearLiveFrameCameraId: resolvedFrameCamId == null,
        liveFrame: nextLiveFrame,
        liveAudioTelemetry: nextAudioTelemetry,
        recordingState: nextRecordingState,
        inFlightPreviewFrame:
            _currentState.inFlightCaptureFrameId != null &&
                _currentState.inFlightPreviewFrame == null
            ? nextLiveFrame
            : null,
      ),
    );
    final effectiveLockedAt = _afLockedAt ?? lockedAtBeforeSync;
    if (consumeSceneChanged &&
        sceneChangeTapEpoch == _focusTapEpoch &&
        _currentState.isAutoFocus &&
        !_currentState.focusExposureHud.aeAfLocked &&
        (wasAfLockedBeforeSync || _currentState.focusExposureHud.afLocked) &&
        effectiveLockedAt != null &&
        _clockNow().difference(effectiveLockedAt).inMilliseconds >=
            LayoutConstants.afSceneChangeReleaseGracePeriodMs &&
        (_currentState.focusExposureHud.focusReticleNormalized != null ||
            _currentState.focusExposureHud.trackingAnchorNormalized != null)) {
      _clearAfLockTrackingState();
      unawaited(clearTapFocusReticle());
    }
    _evaluateMacroAutoHandoff(nextFocusDistanceM, cameraFrame);
    if (_isSubjectTrackerLatched && cameraFrame.rgbBytes.isNotEmpty) {
      unawaited(
        _evaluateAndApplyAfTracking(
          rgbBytes: cameraFrame.rgbBytes,
          width: cameraFrame.width,
          height: cameraFrame.height,
          hardwareFaces: cameraFrame.detectedFaces,
        ),
      );
    } else {
      final afTrackingUpdate = output.afTrackingUpdate;
      if (afTrackingUpdate != null) {
        final isFront =
            _currentState.hardwareCapabilities.lensFacing ==
            CameraLensFacing.front;
        unawaited(
          _applyAfTrackingUpdate(
            FilmicStudioControllerAfAndManualExposureX._mirrorUpdateXIfFront(
              afTrackingUpdate,
              isFront: isFront,
            ),
          ),
        );
      }
    }
    _maybeScanViewfinderFrameForQr(
      rgbBytes: cameraFrame.rgbBytes,
      width: cameraFrame.width,
      height: cameraFrame.height,
      fallbackEncodedBytes: developed.ungradedBmpBytes.isNotEmpty
          ? developed.ungradedBmpBytes
          : developed.previewBmpBytes,
      nativeQrDetectionJson: cameraFrame.qrDetectionJson,
    );
  }
}
