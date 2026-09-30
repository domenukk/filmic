part of 'filmic_controller.dart';

/// Live camera lifecycle (boot, Retry, Calibration Bench switch) for
/// [FilmicStudioController].
///
/// The app boots into [CameraFeedSourceMode.webOrDeviceCamera]. When no camera
/// can be started the state becomes [LiveCameraUnavailable] and the viewfinder
/// shows the "No camera connected" plate; nothing synthetic is substituted.
extension FilmicStudioControllerLiveX on FilmicStudioController {
  /// Switches between the live device camera and the Calibration Bench.
  Future<void> selectFeedSourceMode(CameraFeedSourceMode mode) async {
    switch (mode) {
      case CameraFeedSourceMode.webOrDeviceCamera:
        await connectLiveCamera();
      case CameraFeedSourceMode.calibrationBench:
        _connectAttempt += 1;
        _stopPreviewSubscription();
        _cameraService.disableLiveCamera();
        _setState(
          _currentState.copyWith(
            feedSourceMode: CameraFeedSourceMode.calibrationBench,
            liveCameraStatus: const LiveCameraIdle(),
            clearLiveFrame: true,
          ),
        );
        _refreshViewfinder();
    }
  }

  /// Starts (or restarts, for the Retry button) the live device camera.
  Future<void> connectLiveCamera() async {
    final session = _session;
    if (session == null) {
      return;
    }
    _connectAttempt += 1;
    final attempt = _connectAttempt;
    _stopPreviewSubscription();
    _setState(
      _currentState.copyWith(
        feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
        liveCameraStatus: const LiveCameraConnecting(),
        clearLiveFrame: true,
      ),
    );
    final started = await _cameraService.enableLiveCamera(
      width: AppConstants.viewfinderDefaultWidth,
      height: AppConstants.viewfinderDefaultHeight,
    );
    if (!identical(_session, session) || attempt != _connectAttempt) {
      return;
    }
    final capabilities = _cameraService.capabilities;
    final LiveCameraStatus status = started
        ? const LiveCameraStreaming()
        : LiveCameraUnavailable(
            reason: capabilities.fallbackReason ??
                StringConstants.liveCameraStartFailed,
          );
    if (status is LiveCameraUnavailable) {
      debugPrint('FilmicStudioController: live camera unavailable: '
          '${status.reason}');
    }
    _setState(
      _currentState.copyWith(
        hardwareCapabilities: capabilities,
        liveCameraStatus: status,
      ),
    );
    if (started) {
      _startPreviewSubscription(session, attempt);
    }
  }

  /// Develops every preview frame the camera pushes and listens to gravity
  /// samples for S4 orientation and horizon roll. A stream error or end turns
  /// the state into [LiveCameraUnavailable] (plate + Retry).
  void _startPreviewSubscription(Object session, int attempt) {
    bool isCurrent() =>
        identical(_session, session) && attempt == _connectAttempt;
    _previewSubscription = _cameraService.previewFrames.listen(
      (frame) {
        if (isCurrent()) {
          _developLiveFrame(frame);
        }
      },
      onError: (Object error, StackTrace stack) {
        if (isCurrent()) {
          _markLiveCameraLost(error.toString());
        }
      },
      onDone: () {
        if (isCurrent()) {
          _markLiveCameraLost(StringConstants.liveCameraStreamEnded);
        }
      },
    );
    _gravitySubscription = _cameraService.gravityEvents.listen(
      (vector) {
        if (isCurrent()) {
          updateGravity(vector);
        }
      },
      onError: (Object error, StackTrace stack) {
        debugPrint('FilmicStudioController: gravity sensor error: $error');
      },
    );
  }

  void _markLiveCameraLost(String reason) {
    debugPrint('FilmicStudioController: live camera lost: $reason');
    _stopPreviewSubscription();
    _cameraService.disableLiveCamera();
    _setState(
      _currentState.copyWith(
        liveCameraStatus: LiveCameraUnavailable(reason: reason),
        clearLiveFrame: true,
      ),
    );
  }

  void _stopPreviewSubscription() {
    final subscription = _previewSubscription;
    _previewSubscription = null;
    if (subscription != null) {
      unawaited(subscription.cancel());
    }
    final gravitySub = _gravitySubscription;
    _gravitySubscription = null;
    if (gravitySub != null) {
      unawaited(gravitySub.cancel());
    }
  }

  /// Grades one camera frame with the active recipe into the viewfinder.
  void _developLiveFrame(CapturedRgbCameraFrame cameraFrame) {
    final nextTime =
        _currentState.simulationTimeSec + AppConstants.viewfinderTimeStepS;
    final developed = _bridge.developRgbFrame(
      rgbBytes: cameraFrame.rgbBytes,
      width: cameraFrame.width,
      height: cameraFrame.height,
      recipe: _currentState.activeRecipe.copyWith(time: nextTime),
      stockId: _currentState.activeStockId,
      jpegQuality: AppConstants.livePreviewJpegQuality,
    );
    _setState(
      _currentState.copyWith(
        simulationTimeSec: nextTime,
        liveFrame: LiveViewfinderFrame(
          width: developed.width,
          height: developed.height,
          gradedBmpBytes: developed.previewBmpBytes,
          ungradedBmpBytes: developed.ungradedBmpBytes,
          scopes: developed.scopes,
          executionBackend: developed.executionBackend,
          processingTimeMs: developed.processingTimeMs,
        ),
      ),
    );
  }

  /// Boot-time connect: skipped when the user already switched to the bench
  /// (or started a connect) before this microtask ran.
  Future<void> _connectLiveCameraOnBoot(Object session) async {
    final current = _currentStateOrNull(session);
    if (current == null ||
        current.feedSourceMode != CameraFeedSourceMode.webOrDeviceCamera ||
        _connectAttempt != 0) {
      return;
    }
    await connectLiveCamera();
  }

  FilmicStudioState? _currentStateOrNull(Object session) =>
      identical(_session, session) ? _currentState : null;
}
