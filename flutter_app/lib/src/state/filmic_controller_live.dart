part of 'filmic_controller.dart';

const Duration _liveCameraRetryDelay = Duration(milliseconds: 220);
const Duration _backgroundStopVideoTimeout = Duration(seconds: 5);
const Duration _cameraSwitchAeWarmupWindow = Duration(milliseconds: 1500);
const double _cameraSwitchBlackFrameMaxIre = 3.0;
const int _minLiveStreamWarmupFrames = 4;
final Expando<int> _warmFramesDevelopedForConnect = Expando<int>();

/// Live camera lifecycle (boot, Retry, Calibration Bench switch) for
/// [FilmicStudioController].
///
/// The app boots into [CameraFeedSourceMode.webOrDeviceCamera]. When no camera
/// can be started the state becomes [LiveCameraUnavailable] and the viewfinder
/// shows the "No camera connected" plate; nothing synthetic is substituted.
extension FilmicStudioControllerLiveX on FilmicStudioController {
  bool get _isRecordingActiveOrArming =>
      _currentState.recordingState is RecordingActive ||
      _currentState.recordingState is RecordingArming;

  /// Switches between the live device camera and the Calibration Bench.
  Future<void> selectFeedSourceMode(CameraFeedSourceMode mode) async {
    if (_isRecordingActiveOrArming) {
      await stopVideoCapture();
    }
    switch (mode) {
      case CameraFeedSourceMode.webOrDeviceCamera:
        await connectLiveCamera();
      case CameraFeedSourceMode.calibrationBench:
        _connectAttempt += 1;
        _disarmErrorStatusTimer();
        _stopPreviewSubscription();
        _cameraService.disableLiveCamera();
        _hardwareActivePhysicalCameraId = null;
        _ensureGravitySubscription();
        _macroHandoffReturnFocalMm = null;
        _macroHandoffReturnCameraId = null;
        _macroHandoffExitDistanceM = null;
        _sessionDefaultMainCameraId = null;
        _userPinnedNonDefaultLens = false;
        _userPinnedCustomZoom = false;
        _isSubjectTrackerLatched = false;
        _bridge.resetAfSubjectTracker();
        _resetDisplayedAutoExposureTimers();
        final restoredBenchApertures =
            _currentState.cameraApertureFNumbers.isEmpty
            ? FilmicStudioState.defaultCameraApertureFNumbers
            : _currentState.cameraApertureFNumbers;
        final benchState = _currentState.copyWith(
          feedSourceMode: CameraFeedSourceMode.calibrationBench,
          liveCameraStatus: const LiveCameraIdle(),
          canEnableLogRecording: true,
          logSourceLabel: _currentState.logSourceLabel.isEmpty
              ? 'ACEScct'
              : _currentState.logSourceLabel,
          cameraApertureFNumbers: restoredBenchApertures,
          clearLiveApertureFNumber: true,
          clearDisplayedAutoExposure: true,
          captureStatus: _currentState.captureStatus is CaptureStatusFailed
              ? const CaptureStatusIdle()
              : _currentState.captureStatus,
          clearLiveFrame: true,
          clearLastCaptureFailureMessage: true,
          livePreviewSurface: LivePreviewSurface.bitmapFrames,
          clearPreviewTextureId: true,
          previewRenderMode: PreviewRenderMode.engineFrameStream,
        );
        _setState(
          benchState.copyWith(
            focusExposureHud: benchState.focusExposureHud.copyWith(
              dofZone: benchState.computeActiveSensorDofZone(_bridge),
            ),
          ),
        );
        if (_captureWorker.runsSynchronouslyInTests) {
          _refreshSimulatedViewfinderSync(
            _currentState.simulationTimeSec + AppConstants.viewfinderTimeStepS,
          );
        } else {
          _refreshViewfinder();
        }
    }
  }

  /// Selects a specific physical camera device by its hardware ID on multi-camera platforms.
  Future<void> selectPhysicalCameraDevice(String cameraId) async {
    final recording = _currentState.recordingState;
    if (recording is RecordingArming || recording is RecordingFinalizing) {
      return;
    }
    if (_cameraService.isRecordingVideo &&
        !_cameraService.supportsCameraSwitchWhileRecording) {
      return;
    }
    clearFailedCaptureStatus();
    final priorSwitch = _activeCameraSwitchFuture;
    if (priorSwitch != null) {
      await priorSwitch;
    }
    final activeGrab = _activeHardwareGrabCompleter;
    if (activeGrab != null) {
      await activeGrab.future;
    }
    _macroHandoffReturnFocalMm = null;
    _macroHandoffReturnCameraId = null;
    _macroHandoffExitDistanceM = null;
    _userPinnedNonDefaultLens = true;
    _userPinnedCustomZoom = false;
    _isSubjectTrackerLatched = false;
    _bridge.resetAfSubjectTracker();
    _cameraSwitchEpoch += 1;
    _cameraSwitchStartedAt = DateTime.now();
    final switchCompleter = Completer<void>();
    _activeCameraSwitchFuture = switchCompleter.future;
    var switched = false;
    try {
      switched = await _cameraService.selectPhysicalCamera(cameraId);
    } finally {
      if (identical(_activeCameraSwitchFuture, switchCompleter.future)) {
        _activeCameraSwitchFuture = null;
      }
      if (!switchCompleter.isCompleted) {
        switchCompleter.complete();
      }
    }
    if (!switched &&
        _currentState.feedSourceMode != CameraFeedSourceMode.calibrationBench) {
      return;
    }
    _lastLiveCameraFrame = null;
    _pendingLiveCameraFrame = null;
    final nextCaps = _cameraService.capabilities.hasCameraHardware
        ? _cameraService.capabilities
        : _currentState.hardwareCapabilities;
    final probedCameras =
        nextCaps.hasCameraHardware && nextCaps.physicalCameras.isNotEmpty
        ? _probePhysicalCameras(nextCaps)
        : _currentState.availablePhysicalCameras;
    final mergedApertures = Map<String, double>.unmodifiable(<String, double>{
      ..._currentState.cameraApertureFNumbers,
      if (nextCaps.hasCameraHardware) ..._probeCameraApertures(nextCaps),
    });
    final resolvedActiveId =
        (nextCaps.hasCameraHardware ? nextCaps.activePhysicalCameraId : null) ??
        cameraId;
    if (switched) {
      _hardwareActivePhysicalCameraId = resolvedActiveId;
    }
    final candidateState = _currentState.copyWith(
      hardwareCapabilities: nextCaps,
      availablePhysicalCameras: probedCameras,
      cameraApertureFNumbers: mergedApertures,
    );
    final nextFocalMm =
        candidateState.nativeStopForCamera(resolvedActiveId)?.framedFocalMm ??
        candidateState.equivalentFocalMmForCamera(resolvedActiveId) ??
        candidateState.nativeStopForCamera(cameraId)?.framedFocalMm ??
        candidateState.equivalentFocalMmForCamera(cameraId) ??
        _currentState.lensFocalMm;
    final nextAperture =
        (nextCaps.hasCameraHardware ? nextCaps.apertureFNumber : null) ??
        mergedApertures[resolvedActiveId] ??
        mergedApertures[cameraId];
    final switchedState = _withCurrentLivePreviewSurface(
      candidateState.copyWith(
        lensFocalMm: nextFocalMm,
        liveApertureFNumber: nextAperture,
        clearLiveApertureFNumber: nextAperture == null,
        focusExposureHud: candidateState.focusExposureHud.copyWith(
          activePhysicalCameraId: resolvedActiveId,
          clearLastMappedSensorRegion: true,
        ),
      ),
    );
    _setState(
      switchedState.copyWith(
        focusExposureHud: switchedState.focusExposureHud.copyWith(
          dofZone: switchedState.computeActiveSensorDofZone(_bridge),
        ),
      ),
    );
    syncCameraStateAfterHardwareSwitch(isCameraFlip: false);
    _refreshViewfinder();
  }

  /// Handles Android/iOS/desktop app lifecycle transitions so backgrounding and
  /// resuming can never leave in-flight flags wedged or stall the frame pump.
  void handleAppLifecycleStateChanged(AppLifecycleState lifecycleState) {
    final session = _session;
    if (session == null) {
      return;
    }
    switch (lifecycleState) {
      case AppLifecycleState.inactive:
        _isShutterAnimating = false;
        if (_currentState.holdingOriginalCompare) {
          setHoldingOriginalCompare(false);
        }
        if (_currentState.focusExposureHud.isMfDialActive ||
            _currentState.focusExposureHud.activeLoupe !=
                FocusLoupeMagnification.off ||
            _peakingSensitivityBeforeLoupe != null) {
          endManualFocusGesture();
        }
        flushPersistedStudioSettings();
        unawaited(flushPersistedCameraSession());
      case AppLifecycleState.hidden:
      case AppLifecycleState.paused:
      case AppLifecycleState.detached:
        _isAppBackgrounded = true;
        _pauseGpsTrackingForBackground();
        if (_currentState.focusExposureHud.isMfDialActive ||
            _currentState.focusExposureHud.activeLoupe !=
                FocusLoupeMagnification.off ||
            _peakingSensitivityBeforeLoupe != null) {
          endManualFocusGesture();
        }
        flushPersistedStudioSettings();
        _onAppBackgrounded();
        _resetTransientPipelineFlags();
        EngineFrameStreamPump.pausedOffscreen = true;
        _stopPreviewSubscription();
        final shouldDisableLiveCamera =
            _currentState.feedSourceMode ==
            CameraFeedSourceMode.webOrDeviceCamera;
        if (_isRecordingActiveOrArming) {
          _isStoppingVideoForBackground = true;
          unawaited(
            _stopVideoRecordingAndDisableCameraOnBackground(
              session: session,
              disableLiveCamera: shouldDisableLiveCamera,
            ),
          );
        } else if (shouldDisableLiveCamera &&
            !_isStoppingVideoForBackground &&
            _currentState.recordingState is! RecordingFinalizing) {
          _cameraService.disableLiveCamera();
          _hardwareActivePhysicalCameraId = null;
          _cameraReleasedInBackground = true;
        }
        if (_currentState.capturedVideoClips.isNotEmpty) {
          unawaited(
            _rollStore.persistVideoRoll(_currentState.capturedVideoClips),
          );
        }
      case AppLifecycleState.resumed:
        final wasBackgrounded = _isAppBackgrounded;
        _isAppBackgrounded = false;
        final wasLongAbsence = _prepareResumeAndCheckLongAbsence();
        _resetTransientPipelineFlags();
        if (_currentState.gpsTaggingMode == GpsTaggingMode.on &&
            _inFlightGpsPermissionEpoch == null) {
          if (_currentState.gpsFixStatus == GpsFixStatus.denied) {
            unawaited(_recheckDeniedGpsPermissionOnResume(session));
          } else {
            _syncGpsTrackingState();
          }
        }
        EngineFrameStreamPump.pausedOffscreen =
            _currentState.activeWorkspace != WorkspaceTab.viewfinder;
        _syncGpuViewfinder(null, _currentState);
        final wasReleased = _cameraReleasedInBackground;
        final needsReconnect =
            wasReleased ||
            _currentState.liveCameraStatus is! LiveCameraStreaming;
        _cameraReleasedInBackground = false;
        if (wasBackgrounded &&
            !_isStoppingVideoForBackground &&
            _isRecordingActiveOrArming &&
            (wasReleased || !_cameraService.isRecordingVideo)) {
          _videoRecordingTracker[this]?.cancelTimer();
          _videoRecordingTracker[this] = null;
          _cameraService.cancelActiveVideoRecording();
          _setState(
            _currentState.copyWith(recordingState: const RecordingIdle()),
          );
        }
        if (wasBackgrounded &&
            !_isStoppingVideoForBackground &&
            !_isRecordingActiveOrArming &&
            _currentState.recordingState is! RecordingFinalizing) {
          unawaited(_reconcilePendingVideoRecordingOnResume(session));
        }
        if (_currentState.feedSourceMode ==
            CameraFeedSourceMode.webOrDeviceCamera) {
          // `inactive` keeps the preview subscription, so a still-streaming
          // camera needs nothing here unless a long absence reset the lens.
          if (needsReconnect) {
            unawaited(
              connectLiveCamera(preserveExistingFrame: !wasLongAbsence),
            );
          } else if (wasLongAbsence) {
            final defaultStop = sessionDefaultFocalStop;
            if (defaultStop != null) {
              unawaited(routeLensLatestWins(defaultStop));
            } else {
              unawaited(
                _cameraService.setZoomFactor(
                  LayoutConstants.unscaledCropFactor,
                ),
              );
            }
          }
        } else {
          _ensureThermalPressureSubscription();
          _refreshViewfinder();
        }
        if (_currentState.filmLabGradesSelectedPhoto &&
            _currentState.activeWorkspace == WorkspaceTab.filmLab) {
          _refreshViewfinder();
        }
        if (!_cameraService.supportsVideoDevelop) {
          _clearStaleVideoDevelopJobs();
        } else if (_isLiveCameraViewfinderBlockingAutoVideoResume) {
          unawaited(reconcileCompletedVideoDevelopmentsOnDisk());
        } else {
          unawaited(resumePendingVideoDevelopments());
        }
    }
  }

  Future<void> _stopVideoRecordingAndDisableCameraOnBackground({
    required Object session,
    required bool disableLiveCamera,
  }) async {
    try {
      await stopVideoCapture().timeout(_backgroundStopVideoTimeout);
    } on TimeoutException catch (err, st) {
      debugPrint(
        'FilmicStudioController: background stopVideoCapture timed out: $err\n$st',
      );
    } on Object catch (err, st) {
      debugPrint(
        'FilmicStudioController: background stopVideoCapture failed: $err\n$st',
      );
    } finally {
      _isStoppingVideoForBackground = false;
      if (disableLiveCamera &&
          _isAppBackgrounded &&
          identical(_session, session)) {
        _cameraService.disableLiveCamera();
        _hardwareActivePhysicalCameraId = null;
        _cameraReleasedInBackground = true;
      }
    }
  }

  void _resetTransientPipelineFlags() {
    cancelSelfTimer();
    _deferredNativeZoomTimer?.cancel();
    _deferredNativeZoomTimer = null;
    _isDevelopingLiveFrame = false;
    _pendingLiveCameraFrame = null;
    _pendingLiveFrameSceneChanged = false;
    _isDevelopingSimulatedFrame = false;
    _pendingSimulatedRefresh = false;
    _isShutterAnimating = false;
    _isCapturingStill = false;
    _isRoutingLens = false;
    _pendingLensTarget = null;
    final pendingLensDrain = _lensRoutingDrainCompleter;
    _lensRoutingDrainCompleter = null;
    if (pendingLensDrain != null && !pendingLensDrain.isCompleted) {
      pendingLensDrain.complete();
    }
    _pendingExposureBiasEv = null;
    _isGradingPhotoPreview = false;
    _pendingPhotoPreviewGrade = false;
    if (_currentState.holdingOriginalCompare) {
      _setState(_currentState.copyWith(holdingOriginalCompare: false));
    }
  }

  /// Starts (or restarts, for the Retry button) the live device camera.
  Future<void> connectLiveCamera({
    int? width,
    int? height,
    bool preserveExistingFrame = false,
  }) async {
    final session = _session;
    if (session == null) {
      return;
    }
    _connectAttempt += 1;
    final attempt = _connectAttempt;
    _isDevelopingLiveFrame = false;
    _isShutterAnimating = false;
    _isRoutingLens = false;
    _pendingLensTarget = null;
    final connectLensDrain = _lensRoutingDrainCompleter;
    _lensRoutingDrainCompleter = null;
    if (connectLensDrain != null && !connectLensDrain.isCompleted) {
      connectLensDrain.complete();
    }
    _stopPreviewSubscription();
    _ensureGravitySubscription();
    final keepFrame = preserveExistingFrame && _currentState.liveFrame != null;
    _setState(
      _currentState.copyWith(
        feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
        liveCameraStatus: const LiveCameraConnecting(),
        clearLiveFrame: !keepFrame,
      ),
    );
    final streamSize = _cameraService.liveStreamSize(
      isLandscape: _currentState.isLandscape,
    );
    final targetWidth = width ?? streamSize.width;
    final targetHeight = height ?? streamSize.height;
    final targetLensFacing = _currentState.hardwareCapabilities.lensFacing;
    var started = await _cameraService.enableLiveCamera(
      width: targetWidth,
      height: targetHeight,
      lensFacing: targetLensFacing,
    );
    if (!started &&
        preserveExistingFrame &&
        identical(_session, session) &&
        attempt == _connectAttempt) {
      await Future<void>.delayed(_liveCameraRetryDelay);
      if (!identical(_session, session) || attempt != _connectAttempt) {
        return;
      }
      started = await _cameraService.enableLiveCamera(
        width: targetWidth,
        height: targetHeight,
        lensFacing: targetLensFacing,
      );
    }
    if (!identical(_session, session) || attempt != _connectAttempt) {
      return;
    }
    final capabilities = _cameraService.capabilities;
    final probedPhysicalCameras = _probePhysicalCameras(capabilities);
    final probedApertures = _probeCameraApertures(capabilities);
    final routingState = _resolveStartupLensState(
      probedPhysicalCameras: probedPhysicalCameras,
      probedApertures: probedApertures,
      mainCameraId:
          capabilities.activePhysicalCameraId ?? capabilities.cameraId,
    );
    final initialRoute = routingState.activeLensRoute;
    _warmFramesDevelopedForConnect[this] = 0;
    final previewSurface = _resolvePreviewSurface(
      started,
      _cameraService.liveStreamState,
    );
    final deferStreamingUntilWarmFrames =
        started &&
        !_captureWorker.runsSynchronouslyInTests &&
        previewSurface == LivePreviewSurface.bitmapFrames;
    final LiveCameraStatus status = started
        ? (deferStreamingUntilWarmFrames
              ? const LiveCameraConnecting()
              : const LiveCameraStreaming())
        : LiveCameraUnavailable(
            reason:
                capabilities.fallbackReason ??
                StringConstants.liveCameraStartFailed,
            permissionDenied: capabilities.cameraPermissionDenied,
          );
    if (status is LiveCameraUnavailable) {
      debugPrint(
        'FilmicStudioController: live camera unavailable: '
        '${status.reason}',
      );
    }
    _applyLiveCameraConnectedState(
      started: started,
      status: status,
      capabilities: capabilities,
      probedPhysicalCameras: probedPhysicalCameras,
      initialRoute: initialRoute,
      lensFocalMm: routingState.lensFocalMm,
      cameraApertureFNumbers: probedApertures,
      dofZone: routingState.focusExposureHud.dofZone,
    );
    if (started) {
      _dispatchInitialLensRoute(initialRoute, capabilities);
      _startPreviewSubscription(session, attempt);
      unawaited(_syncNativeVideoMode());
    }
  }

  /// Routing state for the freshly probed cameras. Until the session's lens is settled, the
  /// first connection that identifies the main camera ([mainCameraId], the camera the platform
  /// opens by default) starts on its native focal stop and settles the lens; a stop the
  /// photographer already picked, and every later connection, keep the current focal.
  FilmicStudioState _resolveStartupLensState({
    required List<PhysicalCamera> probedPhysicalCameras,
    required Map<String, double> probedApertures,
    required String? mainCameraId,
  }) {
    final probedState = _currentState.copyWith(
      availablePhysicalCameras: probedPhysicalCameras,
      cameraApertureFNumbers: probedApertures,
    );
    final mainCameraStop = _isSessionLensSettled
        ? null
        : probedState.nativeStopForCamera(mainCameraId);
    if (mainCameraStop == null) {
      return probedState.copyWith(
        focusExposureHud: probedState.focusExposureHud.copyWith(
          dofZone: probedState.computeActiveSensorDofZone(_bridge),
        ),
      );
    }
    _isSessionLensSettled = true;
    final mainCameraState = probedState.copyWith(
      lensFocalMm: mainCameraStop.framedFocalMm,
    );
    return mainCameraState.copyWith(
      focusExposureHud: mainCameraState.focusExposureHud.copyWith(
        dofZone: mainCameraState.computeActiveSensorDofZone(_bridge),
      ),
    );
  }

  void _applyLiveCameraConnectedState({
    required bool started,
    required LiveCameraStatus status,
    required HardwareCameraCapabilities capabilities,
    required List<PhysicalCamera> probedPhysicalCameras,
    required LensRoute? initialRoute,
    required double? lensFocalMm,
    required Map<String, double> cameraApertureFNumbers,
    required DepthOfFieldZone dofZone,
  }) {
    final liveStream = _cameraService.liveStreamState;
    final surface = _resolvePreviewSurface(started, liveStream);
    final activeCameraId =
        capabilities.activePhysicalCameraId ??
        initialRoute?.physicalCameraId ??
        capabilities.cameraId ??
        _currentState.focusExposureHud.activePhysicalCameraId;
    if (started) {
      _hardwareActivePhysicalCameraId =
          capabilities.activePhysicalCameraId ??
          capabilities.cameraId ??
          activeCameraId;
      if (activeCameraId != null) {
        _sessionDefaultMainCameraId ??= activeCameraId;
      }
    } else {
      _hardwareActivePhysicalCameraId = null;
    }
    final initialLiveAperture =
        capabilities.apertureFNumber ??
        (activeCameraId != null
            ? cameraApertureFNumbers[activeCameraId]
            : null);
    final supportsHardwareLog =
        capabilities.supports10BitHdrEncode &&
        capabilities.supportedLogSource != HardwareLogSource.none;
    final hardwareLogLabel = switch (capabilities.supportedLogSource) {
      HardwareLogSource.appleLog => 'Apple Log',
      HardwareLogSource.hlg10 => 'HLG10',
      HardwareLogSource.filmicLogFromRaw => 'ACEScct',
      HardwareLogSource.none => _currentState.logSourceLabel,
    };
    if (started && _currentState.captureStatus is CaptureStatusFailed) {
      _disarmErrorStatusTimer();
    }
    if (started && liveStream.previewTextureId != null) {
      StartupTrace.markOnce('first live texture surface');
    }
    _setState(
      _currentState.copyWith(
        hardwareCapabilities: capabilities,
        availablePhysicalCameras: probedPhysicalCameras,
        cameraApertureFNumbers: cameraApertureFNumbers,
        liveApertureFNumber: initialLiveAperture,
        clearLiveApertureFNumber: initialLiveAperture == null,
        lensFocalMm: lensFocalMm,
        clearLensFocalMm: lensFocalMm == null,
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          activePhysicalCameraId: activeCameraId,
          dofZone: dofZone,
        ),
        canEnableLogRecording: capabilities.hasCameraHardware
            ? supportsHardwareLog
            : (supportsHardwareLog || _currentState.canEnableLogRecording),
        logSourceLabel: hardwareLogLabel,
        logRecordingEnabled:
            capabilities.hasCameraHardware && !supportsHardwareLog
            ? false
            : (_hasExplicitLogRecordingPreference
                  ? (supportsHardwareLog
                        ? _currentState.logRecordingEnabled
                        : false)
                  : (supportsHardwareLog
                        ? true
                        : _currentState.logRecordingEnabled)),
        logFlatViewEnabled:
            (capabilities.hasCameraHardware && !supportsHardwareLog)
            ? false
            : _currentState.logFlatViewEnabled,
        liveCameraStatus: status,
        captureStatus:
            started && _currentState.captureStatus is CaptureStatusFailed
            ? const CaptureStatusIdle()
            : _currentState.captureStatus,
        clearLastCaptureFailureMessage: started,
        livePreviewSurface: surface,
        previewTextureId: started ? liveStream.previewTextureId : null,
        clearPreviewTextureId: !started || liveStream.previewTextureId == null,
        previewTextureWidth: started ? liveStream.previewTextureWidth : null,
        previewTextureHeight: started ? liveStream.previewTextureHeight : null,
        clearPreviewTextureDimensions:
            !started || !liveStream.hasValidTextureDimensions,
        previewRenderMode: liveStream.previewRenderMode,
      ),
    );
  }

  /// Hardware-reported aperture per physical/logical camera id (`B6`, `B7`).
  Map<String, double> _probeCameraApertures(
    HardwareCameraCapabilities capabilities,
  ) {
    final map = <String, double>{
      for (final spec in capabilities.physicalCameras)
        if (spec.apertureFNumber case final double aperture
            when aperture.isFinite && aperture > 0.0)
          spec.cameraId: aperture,
    };
    final topAperture = capabilities.apertureFNumber;
    if (topAperture != null && topAperture.isFinite && topAperture > 0.0) {
      if (capabilities.cameraId != null) {
        map.putIfAbsent(capabilities.cameraId!, () => topAperture);
      }
      if (capabilities.activePhysicalCameraId != null) {
        map[capabilities.activePhysicalCameraId!] = topAperture;
      }
    }
    return Map<String, double>.unmodifiable(map);
  }

  List<PhysicalCamera> _probePhysicalCameras(
    HardwareCameraCapabilities capabilities,
  ) {
    final facingSpecs = capabilities.physicalCameras
        .where((spec) => spec.lensFacing == capabilities.lensFacing)
        .toList(growable: false);
    final effectiveSpecs = facingSpecs.isNotEmpty
        ? facingSpecs
        : capabilities.physicalCameras;
    if (effectiveSpecs.isEmpty) {
      return _currentState.availablePhysicalCameras;
    }
    return List<PhysicalCamera>.unmodifiable(<PhysicalCamera>[
      for (final spec in effectiveSpecs)
        PhysicalCamera(
          cameraId: spec.cameraId,
          focalLengthMm: spec.focalLengthMm,
          sensorWidthMm: spec.sensorWidthMm,
          sensorHeightMm: spec.sensorHeightMm,
          pixelWidth: spec.pixelWidth,
          pixelHeight: spec.pixelHeight,
        ),
    ]);
  }

  LivePreviewSurface _resolvePreviewSurface(
    bool started,
    LiveStreamState liveStream,
  ) {
    if (!started) {
      return LivePreviewSurface.bitmapFrames;
    }
    if (liveStream.previewRenderMode == PreviewRenderMode.htmlElementCanvas) {
      return LivePreviewSurface.gpuCanvas;
    }
    if (liveStream.previewTextureId != null &&
        liveStream.previewRenderMode == PreviewRenderMode.flutterTexture) {
      return LivePreviewSurface.flutterTexture;
    }
    return LivePreviewSurface.bitmapFrames;
  }

  FilmicStudioState _withCurrentLivePreviewSurface(FilmicStudioState state) {
    if (state.feedSourceMode != CameraFeedSourceMode.webOrDeviceCamera) {
      return state;
    }
    final liveStream = _cameraService.liveStreamState;
    final nextSurface = _resolvePreviewSurface(
      _cameraService.isLiveCameraStreaming || liveStream.started,
      liveStream,
    );
    return state.copyWith(
      livePreviewSurface: nextSurface,
      previewTextureId: liveStream.previewTextureId,
      clearPreviewTextureId: liveStream.previewTextureId == null,
      previewTextureWidth: liveStream.previewTextureWidth,
      previewTextureHeight: liveStream.previewTextureHeight,
      clearPreviewTextureDimensions: !liveStream.hasValidTextureDimensions,
      previewRenderMode: liveStream.previewRenderMode,
    );
  }

  void _syncLivePreviewSurfaceFromCameraService() {
    if (_currentState.feedSourceMode !=
        CameraFeedSourceMode.webOrDeviceCamera) {
      return;
    }
    final updated = _withCurrentLivePreviewSurface(_currentState);
    if (updated.livePreviewSurface != _currentState.livePreviewSurface ||
        updated.previewTextureId != _currentState.previewTextureId ||
        updated.previewTextureWidth != _currentState.previewTextureWidth ||
        updated.previewTextureHeight != _currentState.previewTextureHeight ||
        updated.previewRenderMode != _currentState.previewRenderMode) {
      _setState(updated);
    }
  }

  void _dispatchInitialLensRoute(
    LensRoute? initialRoute,
    HardwareCameraCapabilities capabilities,
  ) {
    final initialCrop =
        _currentState.framingViewMode == FramingViewMode.cropView
        ? (initialRoute?.cropFactor ?? LayoutConstants.unscaledCropFactor)
        : LayoutConstants.unscaledCropFactor;
    void applyCropAndSync() {
      _lastSentNativeZoomFactor = initialCrop;
      unawaited(_cameraService.setZoomFactor(initialCrop));
      syncCameraStateAfterHardwareSwitch(isCameraFlip: false);
    }

    if (initialRoute != null &&
        capabilities.cameraId != null &&
        initialRoute.physicalCamera != capabilities.cameraId) {
      unawaited(
        _cameraService.selectPhysicalCamera(initialRoute.physicalCamera).then((
          switched,
        ) {
          if (_session == null) {
            return;
          }
          if (switched) {
            _hardwareActivePhysicalCameraId =
                _cameraService.capabilities.activePhysicalCameraId ??
                initialRoute.physicalCamera;
            final nextState = _cameraService.capabilities.hasCameraHardware
                ? _currentState.copyWith(
                    hardwareCapabilities: _cameraService.capabilities,
                  )
                : _currentState;
            _setState(_withCurrentLivePreviewSurface(nextState));
          }
          applyCropAndSync();
        }),
      );
    } else {
      applyCropAndSync();
    }
  }
}
