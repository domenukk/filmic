part of 'filmic_controller.dart';

final Expando<VoidCallback> _simulatedBenchLodListenerByController =
    Expando<VoidCallback>('simulatedBenchLodListenerByController');

const double _minMeteredShutterSeconds = 1.0 / 32000.0;
const double _maxMeteredShutterSeconds = 30.0;
const double _minValidSensorDiopters = 0.01;
const int _maxAutoExposureHoldElapsedMs = 1 << 30;
final Expando<FilmRecipe> _lastSyncedVulkanLiveRecipe = Expando<FilmRecipe>(
  'lastSyncedVulkanLiveRecipe',
);

/// Throttled live-viewfinder telemetry (logged every ~2 s) used to locate
/// per-frame bottlenecks on device: frame arrival rate, frames actually
/// developed, worker round-trip, and Rust grading time + backend.
final class _LiveFramePerf {
  static const int _perfReportWindowMs = 2000;
  static const double _msPerSec = 1000.0;
  static const int _usPerMs = 1000;

  static final Stopwatch _clock = Stopwatch()..start();
  static int _windowStartMs = 0;
  static int _arrived = 0;
  static int _developed = 0;
  static int _roundTripMsSum = 0;
  static double _rustMsSum = 0.0;
  static String _backend = '';
  static int _applyUsSum = 0;
  static bool _timingsRegistered = false;
  static int _uiFrames = 0;
  static int _buildUsSum = 0;
  static int _rasterUsSum = 0;
  static int _lastAfEvalMs = -1000;
  static const int _liveAfEvalMinIntervalMs = 100;

  static bool shouldEvaluateLiveAf({
    required bool hasHardwareFaces,
    required bool hasTrackedSubject,
    required bool hasSmartDefaultRegion,
  }) {
    final currentMs = now();
    if ((!hasTrackedSubject && !hasSmartDefaultRegion) ||
        hasHardwareFaces ||
        currentMs - _lastAfEvalMs >= _liveAfEvalMinIntervalMs) {
      _lastAfEvalMs = currentMs;
      return true;
    }
    return false;
  }

  static void onArrived() {
    _arrived++;
    if (!_timingsRegistered && !kReleaseMode) {
      _timingsRegistered = true;
      SchedulerBinding.instance.addTimingsCallback((timings) {
        for (final t in timings) {
          _uiFrames++;
          _buildUsSum += t.buildDuration.inMicroseconds;
          _rasterUsSum += t.rasterDuration.inMicroseconds;
        }
      });
    }
  }

  static int now() => _clock.elapsedMilliseconds;

  static void onApplied(int microseconds) => _applyUsSum += microseconds;

  static void onDeveloped({
    required int startedAtMs,
    required double rustMs,
    required String backend,
  }) {
    if (kReleaseMode) {
      return;
    }
    _developed++;
    _roundTripMsSum += now() - startedAtMs;
    _rustMsSum += rustMs;
    _backend = backend;
    final elapsed = now() - _windowStartMs;
    if (elapsed >= _perfReportWindowMs) {
      final secs = elapsed / _msPerSec;
      final frames = _uiFrames == 0 ? 1 : _uiFrames;
      debugPrint(
        'FilmicPerf: arrived ${(_arrived / secs).toStringAsFixed(1)} fps, '
        'developed ${(_developed / secs).toStringAsFixed(1)} fps, '
        'roundTrip ${(_roundTripMsSum / _developed).toStringAsFixed(0)} ms, '
        'rust ${(_rustMsSum / _developed).toStringAsFixed(1)} ms ($_backend), '
        'apply ${(_applyUsSum / _developed / _usPerMs).toStringAsFixed(1)} ms, '
        'ui ${(_uiFrames / secs).toStringAsFixed(1)} fps '
        'build ${(_buildUsSum / frames / _usPerMs).toStringAsFixed(1)} ms '
        'raster ${(_rasterUsSum / frames / _usPerMs).toStringAsFixed(1)} ms',
      );
      _windowStartMs = now();
      _arrived = 0;
      _developed = 0;
      _roundTripMsSum = 0;
      _rustMsSum = 0.0;
      _applyUsSum = 0;
      _uiFrames = 0;
      _buildUsSum = 0;
      _rasterUsSum = 0;
    }
  }
}

/// GPU viewfinder synchronization, rangefinder patch updates, live constituent
/// optics transitions, macro multi-camera auto-handoff, and boot-time live camera
/// connection helpers for [FilmicStudioController].
extension FilmicStudioControllerLiveSyncX on FilmicStudioController {
  AfTrackingRequest? _toWorkerRgbSpaceTrackingRequest(
    AfTrackingRequest? screenRequest,
  ) {
    if (screenRequest == null) {
      return null;
    }
    final isFront =
        _currentState.hardwareCapabilities.lensFacing == CameraLensFacing.front;
    if (!isFront) {
      return screenRequest;
    }
    return AfTrackingRequest(
      mode: screenRequest.mode,
      width: screenRequest.width,
      height: screenRequest.height,
      hardwareFaces: <HardwareFaceRect>[
        for (final face in screenRequest.hardwareFaces)
          HardwareFaceRect(
            centerXNorm:
                FilmicStudioControllerAfAndManualExposureX._mirrorXForFrontRgb(
                  face.centerXNorm,
                  isFront: true,
                ),
            centerYNorm: face.centerYNorm,
            widthNorm: face.widthNorm,
            heightNorm: face.heightNorm,
            confidence: face.confidence,
          ),
      ],
      hasAnchorPoint: screenRequest.hasAnchorPoint,
      anchorXNorm:
          FilmicStudioControllerAfAndManualExposureX._mirrorXForFrontRgb(
            screenRequest.anchorXNorm,
            isFront: true,
          ),
      anchorYNorm: screenRequest.anchorYNorm,
      hasPreviousTrack: screenRequest.hasPreviousTrack,
      prevCenterXNorm:
          FilmicStudioControllerAfAndManualExposureX._mirrorXForFrontRgb(
            screenRequest.prevCenterXNorm,
            isFront: true,
          ),
      prevCenterYNorm: screenRequest.prevCenterYNorm,
      prevWidthNorm: screenRequest.prevWidthNorm,
      prevHeightNorm: screenRequest.prevHeightNorm,
    );
  }

  ({
    FocusExposureHudState hud,
    double? lensFocalMm,
    Map<String, double> cameraApertureFNumbers,
    double? liveApertureFNumber,
  })
  _resolveLiveConstituentOptics({
    required CapturedRgbCameraFrame cameraFrame,
    required FocusExposureHudState hud,
    required double nextFocusDistanceM,
  }) {
    final framePhysId =
        cameraFrame.activePhysicalCameraId ?? cameraFrame.cameraId;
    final frameAperture = cameraFrame.apertureFNumber;
    var apertures = _currentState.cameraApertureFNumbers;
    if (framePhysId != null &&
        frameAperture != null &&
        frameAperture.isFinite &&
        frameAperture > 0.0 &&
        apertures[framePhysId] != frameAperture) {
      apertures = Map<String, double>.unmodifiable(<String, double>{
        ...apertures,
        framePhysId: frameAperture,
      });
    }
    var resolvedActiveId = hud.activePhysicalCameraId;
    var nextFocalMm = _currentState.lensFocalMm;
    final sessionCamId = _currentState.hardwareCapabilities.cameraId;
    final frameCamId = cameraFrame.cameraId;
    final isLogicalParentConstituentFrame =
        frameCamId != null &&
        cameraFrame.activePhysicalCameraId != null &&
        cameraFrame.activePhysicalCameraId != frameCamId &&
        !_currentState.availablePhysicalCameras.any(
          (c) => c.cameraId == frameCamId,
        );
    final isFromCurrentSessionDevice =
        sessionCamId == null ||
        frameCamId == null ||
        frameCamId == sessionCamId ||
        isLogicalParentConstituentFrame;
    final canTrackConstituentSwitch =
        isFromCurrentSessionDevice &&
        framePhysId != null &&
        _activeCameraSwitchFuture == null &&
        !_isRoutingLens &&
        !_isPinchGestureActive;
    final didSwitchConstituent =
        canTrackConstituentSwitch &&
        framePhysId != resolvedActiveId &&
        _currentState.availablePhysicalCameras.any(
          (c) => c.cameraId == framePhysId,
        );
    if (didSwitchConstituent) {
      resolvedActiveId = framePhysId;
      if (cameraFrame.cropFactor <= 1.05 &&
          _macroHandoffReturnFocalMm == null) {
        final constituentEquiv = _currentState.equivalentFocalMmForCamera(
          framePhysId,
        );
        if (constituentEquiv != null && constituentEquiv > 0.0) {
          nextFocalMm = constituentEquiv;
        }
      }
    }
    final resolvedLiveAperture =
        (frameAperture != null && frameAperture.isFinite && frameAperture > 0.0)
        ? frameAperture
        : (didSwitchConstituent
              ? apertures[resolvedActiveId]
              : _currentState.liveApertureFNumber);
    var resolvedHud = resolvedActiveId != hud.activePhysicalCameraId
        ? hud.copyWith(activePhysicalCameraId: resolvedActiveId)
        : hud;
    if (didSwitchConstituent ||
        resolvedLiveAperture != _currentState.liveApertureFNumber) {
      final previewState = _currentState.copyWith(
        lensFocalMm: nextFocalMm,
        cameraApertureFNumbers: apertures,
        liveApertureFNumber: resolvedLiveAperture,
        clearLiveApertureFNumber: resolvedLiveAperture == null,
        focusExposureHud: resolvedHud,
      );
      resolvedHud = resolvedHud.copyWith(
        dofZone: previewState.computeActiveSensorDofZone(
          _bridge,
          focusDistanceMOverride: nextFocusDistanceM,
        ),
      );
    }
    return (
      hud: resolvedHud,
      lensFocalMm: nextFocalMm,
      cameraApertureFNumbers: apertures,
      liveApertureFNumber: resolvedLiveAperture,
    );
  }

  /// Smoothly hands off to a closer-focusing rear autofocus camera (cropped to the photographer's
  /// active equivalent focal length) when settled live AF enters close-focus range — supporting
  /// both main -> macro-AF ultrawide (`>= 5.0 D`, `<= 0.17 m` enter / `>= 0.38 m` exit) and
  /// close-limited telephoto (`<= 4.0 D`) -> closer-focusing wide AF lens (`>= max(5.0 D, 2x)`,
  /// never selecting a `0.0 D` fixed-focus lens) — with Schmitt-trigger hysteresis, sustain,
  /// post-switch dwell, bounce circuit breaker, and user `autoMacroEnabled` control (`AF-14`).
  void _evaluateMacroAutoHandoff(
    double focusDistanceM,
    CapturedRgbCameraFrame cameraFrame,
  ) {
    if (!_currentState.autoMacroEnabled) {
      _macroHandoffConditionSince = null;
      return;
    }
    final now = _clockNow();
    final switchedAt = _macroHandoffSwitchedAt;
    final hud = _currentState.focusExposureHud;
    final activeCamId =
        hud.activePhysicalCameraId ??
        _currentState.activeLensRoute?.physicalCameraId;
    final frameCamId =
        cameraFrame.activePhysicalCameraId ?? cameraFrame.cameraId;
    final sensorDiopters = cameraFrame.sensorFocusDistanceDiopters;
    if (sensorDiopters == null ||
        sensorDiopters < 0.0 ||
        !cameraFrame.hardwareAfState.isFocused ||
        activeCamId == null ||
        frameCamId == null ||
        frameCamId != activeCamId ||
        (switchedAt != null &&
            now.difference(switchedAt).inMilliseconds <
                AppConstants.macroAutoHandoffMinDwellMs)) {
      _macroHandoffConditionSince = null;
      return;
    }
    bool sustained(bool thresholdHolds) {
      if (!thresholdHolds) {
        _macroHandoffConditionSince = null;
        return false;
      }
      final since = _macroHandoffConditionSince ??= now;
      return now.difference(since).inMilliseconds >=
          AppConstants.macroAutoHandoffSustainMs;
    }

    final hasDiscreteTapAfLock =
        hud.focusReticleNormalized != null && hud.afLocked;
    if (!_currentState.isAutoFocus ||
        hud.aeAfLocked ||
        hasDiscreteTapAfLock ||
        _userPinnedCustomZoom ||
        _isPinchGestureActive ||
        _isRoutingLens ||
        _activeCameraSwitchFuture != null ||
        _currentState.isRecordingVideo ||
        _currentState.hardwareCapabilities.lensFacing !=
            CameraLensFacing.back ||
        _currentState.availablePhysicalCameras.length < 2) {
      _macroHandoffConditionSince = null;
      return;
    }
    final returnFocalMm = _macroHandoffReturnFocalMm;
    if (returnFocalMm != null) {
      final exitDistanceM =
          _macroHandoffExitDistanceM ??
          AppConstants.macroAutoHandoffExitDistanceM;
      if (sustained(focusDistanceM >= exitDistanceM)) {
        final returnCameraId = _macroHandoffReturnCameraId;
        _macroHandoffReturnFocalMm = null;
        _macroHandoffReturnCameraId = null;
        _macroHandoffExitDistanceM = null;
        final bounced =
            switchedAt != null &&
            now.difference(switchedAt).inMilliseconds <
                AppConstants.macroAutoHandoffBounceWindowMs;
        _macroHandoffBounceCount = bounced ? _macroHandoffBounceCount + 1 : 0;
        _macroHandoffSwitchedAt = now;
        _macroHandoffConditionSince = null;
        final restoreRoute =
            _currentState.continuousRouteFor(
              returnFocalMm,
              preferredCameraId: returnCameraId,
            ) ??
            _currentState.nativeStopForCamera(returnCameraId) ??
            sessionDefaultFocalStop;
        if (restoreRoute != null) {
          unawaited(
            _routeLensCoalesced(restoreRoute, isManualUserSelection: false),
          );
        }
      }
      return;
    }
    if (_macroHandoffBounceCount >= AppConstants.macroAutoHandoffMaxBounces) {
      _macroHandoffConditionSince = null;
      return;
    }
    final currentFramedFocalMm = _currentState.effectiveLensFocalMm;
    final plan = _currentState.resolveCloseFocusHandoffPlan(
      activeCamId,
      defaultStopOverride: sessionDefaultFocalStop,
      framedFocalMmOverride: currentFramedFocalMm,
      focusDistanceM: focusDistanceM,
      sensorDiopters: sensorDiopters,
    );
    if (plan == null || (!plan.isTeleCloseFocus && _userPinnedNonDefaultLens)) {
      _macroHandoffConditionSince = null;
      return;
    }
    if (sustained(plan.shouldEnter)) {
      final targetNative = plan.targetStop;
      final targetFocalMm = math.max(
        currentFramedFocalMm,
        targetNative.equivalentFocalMm,
      );
      final macroCrop = (targetFocalMm / targetNative.equivalentFocalMm).clamp(
        LayoutConstants.unscaledCropFactor,
        maxHardwareSafeCropFactor,
      );
      final macroRoute =
          (macroCrop - LayoutConstants.unscaledCropFactor).abs() <=
              LayoutConstants.fineFloatComparisonEpsilon
          ? targetNative
          : LensRoute(
              physicalCameraId: targetNative.physicalCameraId,
              cropFactor: macroCrop,
              equivalentFocalMm: targetNative.equivalentFocalMm,
              effectiveMegapixels:
                  targetNative.effectiveMegapixels / (macroCrop * macroCrop),
            );
      _macroHandoffReturnFocalMm = currentFramedFocalMm;
      _macroHandoffReturnCameraId = activeCamId;
      _macroHandoffExitDistanceM = plan.exitDistanceM;
      _macroHandoffSwitchedAt = now;
      _macroHandoffConditionSince = null;
      unawaited(_routeLensCoalesced(macroRoute, isManualUserSelection: false));
    }
  }

  /// Re-evaluates the S5 rangefinder patch from an ungraded frame; skipped while
  /// autofocus holds the focus distance unchanged.
  RangefinderPatchState _updatedRangefinderPatch(
    Uint8List ungradedRgb,
    int width,
    int height,
  ) {
    final focusDeltaM = _currentState.focusDistanceM - _lastFocusM;
    if (_currentState.isAutoFocus &&
        _currentState.focusExposureHud.focusReticleNormalized == null &&
        focusDeltaM.abs() <= AppConstants.rangefinderFocusEpsilonM) {
      return _currentState.rangefinderPatch;
    }
    final computedPatch = _bridge.computeRangefinderPatch(
      rgbBytes: ungradedRgb,
      width: width,
      height: height,
      prevPeakSharpness: _runningPeakSharpness,
      prevSharpness: _lastSharpness,
      dialDeltaM: focusDeltaM,
    );
    _runningPeakSharpness = computedPatch.peakSharpness;
    _lastSharpness = computedPatch.currentSharpness;
    _lastFocusM = _currentState.focusDistanceM;
    return computedPatch;
  }

  /// Turns a web GPU viewfinder readback into scopes, the rangefinder patch and
  /// the [LiveViewfinderFrame] the HUD, scopes and video poster read. The
  /// viewfinder pixels themselves never leave the GPU.
  void _ingestGpuReadback(GpuViewfinderReadback readback) {
    if (EngineFrameStreamPump.pausedOffscreen) {
      return;
    }
    final scopes = _bridge.computeScopes(
      rgbBytes: readback.gradedRgb,
      width: readback.width,
      height: readback.height,
      awbAlgorithm: _currentState.awbAlgorithm,
    );
    if (_currentState.isAutoExposure &&
        readback.width > 0 &&
        readback.height > 0 &&
        readback.ungradedRgb.isNotEmpty) {
      _cameraService.notifyDesktopFrameAvailable(
        CapturedRgbCameraFrame(
          width: readback.width,
          height: readback.height,
          rgbBytes: readback.ungradedRgb,
        ),
      );
    }
    final nextPatch = _updatedRangefinderPatch(
      readback.ungradedRgb,
      readback.width,
      readback.height,
    );
    final liveCameraFrame = CapturedRgbCameraFrame(
      width: readback.width,
      height: readback.height,
      rgbBytes: readback.ungradedRgb,
      sensorFocusDistanceDiopters:
          _cameraService.latestSensorFocusDistanceDiopters ??
          _lastLiveCameraFrame?.sensorFocusDistanceDiopters,
    );
    _lastLiveCameraFrame = liveCameraFrame;
    final synced = _syncSensorExposureAndFocus(liveCameraFrame);
    final nextFocusDistanceM = synced.focusDistanceM;
    final nextHud = synced.hud;
    final nextLiveStatus =
        _currentState.feedSourceMode ==
                CameraFeedSourceMode.webOrDeviceCamera &&
            _currentState.liveCameraStatus is! LiveCameraStreaming
        ? const LiveCameraStreaming()
        : _currentState.liveCameraStatus;
    StartupTrace.markOnce('first live viewfinder frame');
    _setState(
      _currentState.copyWith(
        focusDistanceM: nextFocusDistanceM,
        focusExposureHud: nextHud,
        displayedAutoIso: synced.displayedAutoIso,
        displayedAutoShutterSpeedS: synced.displayedAutoShutterSpeedS,
        autoExposureShortfallEv: 0.0,
        clearAeExposureTargetOffsetEv: true,
        isHardwareAdjustingExposure: false,
        rangefinderPatch: nextPatch,
        liveCameraStatus: nextLiveStatus,
        liveFrame: LiveViewfinderFrame(
          width: readback.width,
          height: readback.height,
          gradedBmpBytes: readback.gradedBmp,
          ungradedBmpBytes: readback.ungradedBmp,
          scopes: scopes,
          executionBackend: readback.backendName,
          processingTimeMs: readback.submitMs,
        ),
      ),
    );
    unawaited(
      _evaluateAndApplyAfTracking(
        rgbBytes: readback.ungradedRgb,
        width: readback.width,
        height: readback.height,
      ),
    );
    _recordLiveVideoFrame(
      (_currentState.logFlatViewEnabled || _currentState.logRecordingEnabled)
          ? readback.ungradedBmp
          : readback.gradedBmp,
    );
    _maybeScanViewfinderFrameForQr(
      rgbBytes: readback.ungradedRgb,
      width: readback.width,
      height: readback.height,
      fallbackEncodedBytes: readback.ungradedBmp.isNotEmpty
          ? readback.ungradedBmp
          : readback.gradedBmp,
      highResWebSampler: kIsWeb
          ? () => _cameraService.captureQrScanRgbFrame(
              maxLongEdge: _webQrScanMaxLongEdgePx,
            )
          : null,
    );
  }

  void _applyGpuViewfinderView(FilmicStudioState targetState) {
    final baseView = targetState.gpuViewfinderView;
    _cameraService.applyGpuViewfinderView(
      GpuViewfinderView(
        mirror: baseView.mirror,
        splitRatio: baseView.splitRatio,
        cropScale: baseView.cropScale,
        onScreen: baseView.onScreen,
      ),
    );
  }

  /// Pushes recipe / stock and view changes to the web GPU viewfinder or the
  /// Android zero-copy Vulkan `FlutterTexture` swapchain; also toggles
  /// `EngineFrameStreamPump` offscreen pause and texture-scope throttling.
  void _syncGpuViewfinder(FilmicStudioState? previous, FilmicStudioState next) {
    final recordingNeedsDartFrames =
        (next.recordingState is RecordingActive ||
            next.recordingState is RecordingArming) &&
        next.livePreviewSurface != LivePreviewSurface.flutterTexture;
    EngineFrameStreamPump.pausedOffscreen =
        !recordingNeedsDartFrames &&
        (next.activeWorkspace == WorkspaceTab.darkroom ||
            next.activeWorkspace == WorkspaceTab.diagnostics ||
            (next.activeWorkspace == WorkspaceTab.filmLab &&
                next.filmLabGradesSelectedPhoto));
    final needsBitmapOverlay =
        FilmicStudioControllerLivePipelineX.needsLiveBitmapOverlay(next);
    EngineFrameStreamPump.setPreferFullRatePolling(
      next.livePreviewSurface != LivePreviewSurface.flutterTexture ||
          needsBitmapOverlay,
    );
    EngineFrameStreamPump.setPreferScopeRatePolling(
      FilmicStudioControllerLivePipelineX.needsLiveScopeOrAfPolling(next),
    );
    _syncVulkanLivePreviewRecipe(previous, next, needsBitmapOverlay);
    if (next.livePreviewSurface != LivePreviewSurface.gpuCanvas) return;
    final surfaceJustStarted =
        previous == null ||
        previous.livePreviewSurface != LivePreviewSurface.gpuCanvas;
    final nextEffectiveRecipe = next.effectiveLivePreviewGradingRecipe;
    if (surfaceJustStarted ||
        previous.effectiveLivePreviewGradingRecipe != nextEffectiveRecipe ||
        previous.activeStockId != next.activeStockId) {
      _cameraService.applyGpuViewfinderRecipe(
        GpuViewfinderRecipe(
          recipeJson: _bridge.toJson(nextEffectiveRecipe),
          stockName: next.activeStockPreset.name,
        ),
      );
    }
    _applyGpuViewfinderView(next);
  }

  /// Sole live writer of Rust's global active recipe (`crate::recipe::get_active_recipe()`):
  /// pushes [FilmicStudioState.effectiveLivePreviewGradingRecipe] (hardware-EV adjusted,
  /// `time = 0.0`, `linearScene`) when Android Vulkan `FlutterTexture` is active, or
  /// [FilmicStudioState.activeRecipe] on non-texture live surfaces; never writes while
  /// Darkroom/Film Lab is editing a selected photo or video clip.
  void _syncVulkanLivePreviewRecipe(
    FilmicStudioState? previous,
    FilmicStudioState next,
    bool needsBitmapOverlay,
  ) {
    if (next.filmLabGradesSelectedPhoto) {
      return;
    }
    final isVulkanTextureLive =
        next.livePreviewSurface == LivePreviewSurface.flutterTexture &&
        next.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera;
    if (!isVulkanTextureLive) {
      final nonTextureTarget = next.activeRecipe;
      final switchedFromTextureOrPhoto =
          previous == null ||
          previous.livePreviewSurface == LivePreviewSurface.flutterTexture ||
          previous.filmLabGradesSelectedPhoto;
      if (switchedFromTextureOrPhoto ||
          _lastSyncedVulkanLiveRecipe[this] != nonTextureTarget) {
        _lastSyncedVulkanLiveRecipe[this] = nonTextureTarget;
        _bridge.syncActiveRecipe(nonTextureTarget);
      }
      return;
    }
    final liveRecipe = next.effectiveLivePreviewGradingRecipe.copyWith(
      time: 0.0,
      exposureTimeNs: BigInt.from(
        AppConstants.stabilizedLivePreviewExposureTimeNs,
      ),
      logMode: SensorLogMode.linearScene.toRust(),
      filmStock: next.activeStockId,
    );
    final surfaceJustActivated =
        previous == null ||
        previous.livePreviewSurface != LivePreviewSurface.flutterTexture ||
        previous.feedSourceMode != CameraFeedSourceMode.webOrDeviceCamera ||
        previous.filmLabGradesSelectedPhoto;
    if (surfaceJustActivated ||
        _lastSyncedVulkanLiveRecipe[this] != liveRecipe) {
      _lastSyncedVulkanLiveRecipe[this] = liveRecipe;
      _bridge.syncActiveRecipe(liveRecipe);
    }
    final enteredBitmapOverlay =
        needsBitmapOverlay &&
        (previous == null ||
            !FilmicStudioControllerLivePipelineX.needsLiveBitmapOverlay(
              previous,
            ));
    if (enteredBitmapOverlay) {
      final liveFrame = next.liveFrame;
      final needsUngraded =
          FilmicStudioControllerLivePipelineX.needsUngradedLiveBmp(next);
      final missingCompareBmps =
          liveFrame == null ||
          liveFrame.gradedBmpBytes.isEmpty ||
          (needsUngraded &&
              (liveFrame.ungradedBmpBytes.isEmpty ||
                  identical(
                    liveFrame.ungradedBmpBytes,
                    liveFrame.gradedBmpBytes,
                  )));
      if (missingCompareBmps) {
        _refreshViewfinder();
      }
    }
  }

  /// Boot-time connect: skipped when the user already switched to the bench
  /// (or started a connect) before this microtask ran. Sequences the
  /// first-launch GPS permission check after live camera connect succeeds so
  /// Android never drops overlapping runtime permission dialogs or prompts
  /// when camera access was denied or timed out.
  Future<void> _connectLiveCameraOnBoot(Object session) async {
    var shouldInitStartupGps = false;
    try {
      final current = _currentStateOrNull(session);
      if (current != null &&
          current.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera &&
          _connectAttempt == 0) {
        await connectLiveCamera();
        final postConnect = _currentStateOrNull(session);
        if (postConnect != null) {
          unawaited(
            _cameraService.setQrScannerEnabled(
              enabled: postConnect.qrScannerEnabled,
            ),
          );
          shouldInitStartupGps =
              _cameraService.isLiveCameraStreaming ||
              postConnect.liveCameraStatus is LiveCameraStreaming;
        }
      }
    } on Object catch (err, st) {
      debugPrint(
        'FilmicStudioController: boot connectLiveCamera failed: $err\n$st',
      );
    }
    if (shouldInitStartupGps) {
      await _initStartupGpsLocation(session);
    }
  }

  FilmicStudioState? _currentStateOrNull(Object session) =>
      identical(_session, session) ? _currentState : null;

  void _refreshSimulatedViewfinderSync(double nextTime) {
    final benchSize = FilmicBridgeService.simulatedBenchFrameSize(
      isLandscape: _currentState.isLandscape,
    );
    final screenAfReq = _buildAfTrackingRequestForFrame(
      width: benchSize.width,
      height: benchSize.height,
    );
    final afTrackingRequest = _toWorkerRgbSpaceTrackingRequest(screenAfReq);
    final output = renderSimulatedViewfinderFrameAndPatchSync(
      _bridge,
      scene: _currentState.scenePreset,
      width: benchSize.width,
      height: benchSize.height,
      recipe: _currentState.effectiveLivePreviewGradingRecipe,
      stockId: _currentState.activeStockId,
      iso: _currentState.activeRecipe.iso,
      shutterSpeedS: _currentState.shutterSpeedS,
      focusDistanceM: _currentState.focusDistanceM,
      timeSec: nextTime,
      useBayerRawPipeline: _currentState.useBayerRawPipeline,
      prevPeakSharpness: _runningPeakSharpness,
      prevSharpness: _lastSharpness,
      dialDeltaM: _currentState.focusDistanceM - _lastFocusM,
      afTrackingRequest: afTrackingRequest,
    );
    _applySimulatedViewfinderOutput(output: output, nextTime: nextTime);
  }

  void _applySimulatedViewfinderOutput({
    required SimulatedFrameDevelopOutput output,
    required double nextTime,
  }) {
    _runningPeakSharpness = output.patchState.peakSharpness;
    _lastSharpness = output.patchState.currentSharpness;
    _lastFocusM = _currentState.focusDistanceM;
    _setState(
      _currentState.copyWith(
        simulationTimeSec: nextTime,
        liveFrame: output.liveFrame,
        liveFrameCropFactor: LayoutConstants.unscaledCropFactor,
        clearLiveFrameCameraId: true,
        rangefinderPatch: output.patchState,
      ),
    );
    if (_isSubjectTrackerLatched) {
      final decodedUngraded = BmpRgbDecoder.extractRgb8Frame(
        output.liveFrame.ungradedBmpBytes,
        width: output.liveFrame.width,
        height: output.liveFrame.height,
      );
      if (decodedUngraded != null) {
        unawaited(
          _evaluateAndApplyAfTracking(
            rgbBytes: decodedUngraded.rgbBytes,
            width: decodedUngraded.width,
            height: decodedUngraded.height,
          ),
        );
        return;
      }
    }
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

  void _scheduleSimulatedViewfinderRefresh() {
    if (_isDevelopingSimulatedFrame) {
      _pendingSimulatedRefresh = true;
      return;
    }
    _isDevelopingSimulatedFrame = true;
    final nextTime =
        _currentState.simulationTimeSec + AppConstants.viewfinderTimeStepS;
    final isActivelyScrubbing =
        kIsWeb && isFilmLabActivelyEditingNotifier.value;
    if (isActivelyScrubbing) {
      _armSimulatedBenchLodReleaseRefresh();
    }
    final ({int width, int height}) benchSize;
    if (kIsWeb) {
      final isLand = _currentState.isLandscape;
      benchSize = isActivelyScrubbing
          ? (
              width: isLand
                  ? AppConstants.viewfinderDefaultLandscapeWidth
                  : AppConstants.viewfinderDefaultWidth,
              height: isLand
                  ? AppConstants.viewfinderDefaultLandscapeHeight
                  : AppConstants.viewfinderDefaultHeight,
            )
          : (
              width: isLand
                  ? AppConstants.viewfinderBitmapHighResLandscapeWidth
                  : AppConstants.viewfinderBitmapHighResWidth,
              height: isLand
                  ? AppConstants.viewfinderBitmapHighResLandscapeHeight
                  : AppConstants.viewfinderBitmapHighResHeight,
            );
    } else {
      benchSize = FilmicBridgeService.simulatedBenchFrameSize(
        isLandscape: _currentState.isLandscape,
      );
    }
    final effectiveRecipe = isActivelyScrubbing
        ? FilmLabInteractiveEditTracker.resolvePreviewRecipe(
            _currentState.effectiveLivePreviewGradingRecipe,
            modeOverride: FilmLabInteractiveEditTracker.scrubbingLodMode,
          )
        : _currentState.effectiveLivePreviewGradingRecipe;
    final screenAfReq = isActivelyScrubbing
        ? null
        : _buildAfTrackingRequestForFrame(
            width: benchSize.width,
            height: benchSize.height,
          );
    final afTrackingRequest = _toWorkerRgbSpaceTrackingRequest(screenAfReq);
    unawaited(
      _captureWorker
          .renderSimulatedViewfinderFrameAndPatch(
            scene: _currentState.scenePreset,
            width: benchSize.width,
            height: benchSize.height,
            recipe: effectiveRecipe,
            stockId: _currentState.activeStockId,
            iso: _currentState.activeRecipe.iso,
            shutterSpeedS: _currentState.shutterSpeedS,
            focusDistanceM: _currentState.focusDistanceM,
            timeSec: nextTime,
            useBayerRawPipeline: _currentState.useBayerRawPipeline,
            prevPeakSharpness: _runningPeakSharpness,
            prevSharpness: _lastSharpness,
            dialDeltaM: _currentState.focusDistanceM - _lastFocusM,
            afTrackingRequest: afTrackingRequest,
          )
          .then(
            (output) {
              if (_session == null ||
                  _currentState.feedSourceMode !=
                      CameraFeedSourceMode.calibrationBench) {
                return;
              }
              final outputIsLandscape =
                  output.liveFrame.width > output.liveFrame.height;
              if (_pendingSimulatedRefresh &&
                  outputIsLandscape != _currentState.isLandscape) {
                return;
              }
              _applySimulatedViewfinderOutput(
                output: output,
                nextTime: nextTime,
              );
            },
            onError: (Object error, StackTrace stack) {
              debugPrint(
                'FilmicStudioController: simulated viewfinder refresh failed: $error\n$stack',
              );
            },
          )
          .whenComplete(() {
            _isDevelopingSimulatedFrame = false;
            if (_pendingSimulatedRefresh &&
                _session != null &&
                _currentState.feedSourceMode ==
                    CameraFeedSourceMode.calibrationBench) {
              _pendingSimulatedRefresh = false;
              _scheduleSimulatedViewfinderRefresh();
            } else {
              _pendingSimulatedRefresh = false;
            }
          }),
    );
  }

  void _armSimulatedBenchLodReleaseRefresh() {
    if (_simulatedBenchLodListenerByController[this] != null) {
      return;
    }
    late final VoidCallback onEditStateChanged;
    onEditStateChanged = () {
      if (isFilmLabActivelyEditingNotifier.value) {
        return;
      }
      isFilmLabActivelyEditingNotifier.removeListener(onEditStateChanged);
      if (identical(
        _simulatedBenchLodListenerByController[this],
        onEditStateChanged,
      )) {
        _simulatedBenchLodListenerByController[this] = null;
      }
      if (_session != null &&
          _currentState.feedSourceMode ==
              CameraFeedSourceMode.calibrationBench &&
          !_currentState.filmLabGradesSelectedPhoto) {
        _scheduleSimulatedViewfinderRefresh();
      }
    };
    _simulatedBenchLodListenerByController[this] = onEditStateChanged;
    isFilmLabActivelyEditingNotifier.addListener(onEditStateChanged);
  }

  void _resetDisplayedAutoExposureTimers() {
    _lastDisplayAutoIsoChangedAt = null;
    _lastDisplayAutoShutterChangedAt = null;
  }

  ({
    double shutterSpeedS,
    FilmRecipe recipe,
    double focusDistanceM,
    FocusExposureHudState hud,
    bool isBounded,
    bool isShutterBounded,
    bool isIsoBounded,
    int? displayedAutoIso,
    double? displayedAutoShutterSpeedS,
  })
  _syncSensorExposureAndFocus(CapturedRgbCameraFrame cameraFrame) {
    var nextShutterSpeedS = _currentState.shutterSpeedS;
    var nextRecipe = _currentState.activeRecipe;
    var nextBounded = _currentState.isAutoExposureBounded;
    var nextShutterBounded = _currentState.isAutoExposureShutterBounded;
    var nextIsoBounded = _currentState.isAutoExposureIsoBounded;
    var nextDisplayedAutoIso = _currentState.displayedAutoIso;
    var nextDisplayedAutoShutterSpeedS =
        _currentState.displayedAutoShutterSpeedS;
    if (_currentState.isAutoExposure) {
      final sensorExpNs = cameraFrame.sensorExposureTimeNs;
      final sensorIso = cameraFrame.sensorIso;
      if ((sensorExpNs != null && sensorExpNs > 0) ||
          (sensorIso != null && sensorIso > 0)) {
        final meteredSeconds = sensorExpNs != null && sensorExpNs > 0
            ? (sensorExpNs / nanosecondsPerSecond).clamp(
                _minMeteredShutterSeconds,
                _maxMeteredShutterSeconds,
              )
            : nextShutterSpeedS;
        final meteredIso = sensorIso != null && sensorIso > 0
            ? sensorIso.clamp(IsoRange.engineMinIso, IsoRange.engineMaxIso)
            : nextRecipe.iso;
        final caps = _currentState.hardwareCapabilities;
        final expRange = caps.exposureTimeRangeNs;
        final isoRange = caps.isoRange;
        final rustLimits = _effectiveAutoExposureLimits();
        final focalLengthMm = _currentState.effectiveLensFocalMm;
        final bounded = _bridge.solveBoundedAutoExposure(
          meteredShutterS: meteredSeconds,
          meteredIso: meteredIso,
          focalLengthMm: focalLengthMm,
          sensorMinShutterS: expRange.isSupported
              ? expRange.minNs / nanosecondsPerSecond
              : _minMeteredShutterSeconds,
          sensorMaxShutterS: expRange.isSupported
              ? expRange.maxNs / nanosecondsPerSecond
              : _maxMeteredShutterSeconds,
          sensorMinIso: isoRange.effectiveMinIso,
          sensorMaxIso: isoRange.effectiveMaxIso,
          limits: rustLimits,
        );
        nextShutterSpeedS = bounded.shutterSpeedS;
        nextBounded = bounded.clampedIso || bounded.clampedShutter;
        nextShutterBounded = bounded.clampedShutter;
        nextIsoBounded = bounded.clampedIso;
        final now = _clockNow();
        final elapsedIsoMs = _lastDisplayAutoIsoChangedAt == null
            ? 0
            : now
                  .difference(_lastDisplayAutoIsoChangedAt!)
                  .inMilliseconds
                  .clamp(0, _maxAutoExposureHoldElapsedMs);
        final elapsedShutterMs = _lastDisplayAutoShutterChangedAt == null
            ? 0
            : now
                  .difference(_lastDisplayAutoShutterChangedAt!)
                  .inMilliseconds
                  .clamp(0, _maxAutoExposureHoldElapsedMs);
        final stabilized = _bridge.stabilizeAutoExposureReadout(
          rawIso: bounded.iso,
          rawShutterS: bounded.shutterSpeedS,
          prevDisplayIso: nextDisplayedAutoIso ?? 0,
          prevDisplayShutterS: nextDisplayedAutoShutterSpeedS ?? 0.0,
          elapsedSinceIsoChangeMs: elapsedIsoMs,
          elapsedSinceShutterChangeMs: elapsedShutterMs,
          limits: rustLimits,
          focalLengthMm: focalLengthMm,
        );
        nextDisplayedAutoIso = stabilized.displayIso;
        nextDisplayedAutoShutterSpeedS = stabilized.displayShutterS;
        if (stabilized.isoChanged || _lastDisplayAutoIsoChangedAt == null) {
          _lastDisplayAutoIsoChangedAt = now;
        }
        if (stabilized.shutterChanged ||
            _lastDisplayAutoShutterChangedAt == null) {
          _lastDisplayAutoShutterChangedAt = now;
        }
        final exposureChanged =
            nextRecipe.exposureTimeNs != bounded.exposureTimeNs;
        final isoChanged = nextRecipe.iso != bounded.iso;
        if (exposureChanged || isoChanged) {
          final baseRecipe = nextRecipe;
          nextRecipe = baseRecipe.copyWith(
            exposureTimeNs: bounded.exposureTimeNs,
            iso: bounded.iso,
          );
          _meteringBaseRecipe = baseRecipe;
          _meteringDerivedRecipe = nextRecipe;
        }
      }
    }
    var nextFocusDistanceM = _currentState.focusDistanceM;
    var nextHud = _currentState.focusExposureHud;
    final prevFocusM = _currentState.focusDistanceM;
    var focusChangedMeaningfully = false;
    final sensorDiopters = cameraFrame.sensorFocusDistanceDiopters;
    if (_currentState.isAutoFocus &&
        sensorDiopters != null &&
        sensorDiopters >= 0.0) {
      final rawFocusDistanceM = sensorDiopters <= _minValidSensorDiopters
          ? AppConstants.maxFocusDistanceM
          : (1.0 / sensorDiopters).clamp(
              AppConstants.minSensorFocusDistanceM,
              AppConstants.maxFocusDistanceM,
            );
      focusChangedMeaningfully =
          nextHud.halFocusDistanceM == null ||
          (rawFocusDistanceM - prevFocusM).abs() > prevFocusM * 0.005;
      if (focusChangedMeaningfully) {
        nextFocusDistanceM = rawFocusDistanceM;
        nextHud = nextHud.copyWith(
          halFocusDistanceM: nextFocusDistanceM,
          dofZone: _currentState.computeActiveSensorDofZone(
            _bridge,
            focusDistanceMOverride: nextFocusDistanceM,
          ),
        );
      }
    }
    if (_currentState.isAutoFocus && !nextHud.aeAfLocked) {
      nextHud = _syncLiveAfConvergenceState(
        cameraFrame: cameraFrame,
        hud: nextHud,
        nextFocusDistanceM: nextFocusDistanceM,
        focusChangedMeaningfully: focusChangedMeaningfully,
      );
    }
    return (
      shutterSpeedS: nextShutterSpeedS,
      recipe: nextRecipe,
      focusDistanceM: nextFocusDistanceM,
      hud: nextHud,
      isBounded: nextBounded,
      isShutterBounded: nextShutterBounded,
      isIsoBounded: nextIsoBounded,
      displayedAutoIso: nextDisplayedAutoIso,
      displayedAutoShutterSpeedS: nextDisplayedAutoShutterSpeedS,
    );
  }
}
