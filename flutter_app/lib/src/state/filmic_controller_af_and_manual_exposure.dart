part of 'filmic_controller.dart';

AfTrackingUpdate Function() _buildUpdateAfSubjectTrackerTask({
  required Uint8List rgbBytes,
  required int width,
  required int height,
}) =>
    () => const FilmicBridgeService().updateAfSubjectTracker(
      rgbBytes: rgbBytes,
      width: width,
      height: height,
    );

const int _displayRotationQuarterTurnDeg = 90;
const int _displayRotationHalfTurnDeg = 180;
const int _displayRotationThreeQuarterTurnDeg = 270;

/// S5 AF Subject Tracking (hardware face + Rust template tracker) and
/// Viewfinder-to-Sensor Coordinate Mapping on [FilmicStudioController].
extension FilmicStudioControllerAfAndManualExposureX on FilmicStudioController {
  /// Maps OS display surface rotation (`Surface.ROTATION_*`, CCW degrees) to
  /// the clockwise [CaptureOrientation] consumed by `map_view_point_to_sensor`
  /// so preview mapping matches `yuv_log::compute_relative_preview_rotation_degrees_for_facing`.
  CaptureOrientation _previewSurfaceOrientation() =>
      switch (normalizeDisplayRotationDegrees(
        _currentState.displayRotationDegrees,
      )) {
        _displayRotationQuarterTurnDeg => CaptureOrientation.deg270,
        _displayRotationHalfTurnDeg => CaptureOrientation.deg180,
        _displayRotationThreeQuarterTurnDeg => CaptureOrientation.deg90,
        _ => CaptureOrientation.deg0,
      };

  SensorRegion _mapNormalizedPointToSensorRegion(
    Offset clampedOffset, {
    Size? viewportSize,
  }) {
    final effectiveViewport = viewportSize ?? _lastViewfinderViewportSize;
    final caps = _currentState.hardwareCapabilities;
    final sensorWidth = caps.sensorWidth > 0
        ? caps.sensorWidth
        : LayoutConstants.defaultMainCameraPixelWidth;
    final sensorHeight = caps.sensorHeight > 0
        ? caps.sensorHeight
        : LayoutConstants.defaultMainCameraPixelHeight;
    final effectiveCropFactor =
        _currentState.framingViewMode == FramingViewMode.cropView
        ? _currentState.effectiveViewfinderCropFactor
        : LayoutConstants.unscaledCropFactor;
    final scaledHalfSizeNorm =
        (defaultMeteringRegionHalfSizeNorm /
                effectiveCropFactor.clamp(
                  LayoutConstants.unscaledCropFactor,
                  maxMeteringCropFactorClamp,
                ))
            .clamp(
              minMeteringRegionHalfSizeNorm,
              defaultMeteringRegionHalfSizeNorm,
            );
    final lensFacing = switch (caps.lensFacing) {
      CameraLensFacing.front => LensFacing.front,
      CameraLensFacing.external => LensFacing.external_,
      CameraLensFacing.back => LensFacing.back,
    };

    return mapViewPointToSensor(
      point: ViewPoint(xNorm: clampedOffset.dx, yNorm: clampedOffset.dy),
      transform: ViewTransform(
        viewportWidth: effectiveViewport.width > 0.0
            ? effectiveViewport.width
            : LayoutConstants.darkroomFallbackViewportWidth,
        viewportHeight: effectiveViewport.height > 0.0
            ? effectiveViewport.height
            : LayoutConstants.darkroomFallbackViewportHeight,
        sensorWidth: sensorWidth,
        sensorHeight: sensorHeight,
        fit: PreviewFit.cover,
        cropFactor: effectiveCropFactor,
        aspect: AspectFrame.native,
        sensorOrientationDegrees: caps.sensorOrientation.degrees,
        lensFacing: lensFacing,
        captureOrientation: _previewSurfaceOrientation(),
        regionHalfSizeNorm: scaledHalfSizeNorm,
      ),
    );
  }

  bool _isPointInsideFaceWithMargin(
    Offset screenPoint, {
    required double centerXNorm,
    required double centerYNorm,
    required double widthNorm,
    required double heightNorm,
  }) {
    final halfWidth =
        widthNorm * LayoutConstants.verticalCenterRatio +
        LayoutConstants.afFaceTapHitMarginNorm;
    final halfHeight =
        heightNorm * LayoutConstants.verticalCenterRatio +
        LayoutConstants.afFaceTapHitMarginNorm;
    return (screenPoint.dx - centerXNorm).abs() <= halfWidth &&
        (screenPoint.dy - centerYNorm).abs() <= halfHeight;
  }

  bool _isScreenPointOnDetectedFace(
    Offset screenPoint, {
    List<HardwareFaceRect>? hardwareFaces,
    AfTrackingUpdate? candidateFaceUpdate,
  }) {
    final faces =
        hardwareFaces ??
        _lastLiveCameraFrame?.detectedFaces ??
        const <HardwareFaceRect>[];
    for (final face in faces) {
      if (_isPointInsideFaceWithMargin(
        screenPoint,
        centerXNorm: face.centerXNorm,
        centerYNorm: face.centerYNorm,
        widthNorm: face.widthNorm,
        heightNorm: face.heightNorm,
      )) {
        return true;
      }
    }
    if (candidateFaceUpdate != null &&
        candidateFaceUpdate.trackingLocked &&
        candidateFaceUpdate.subjectKind == TrackedSubjectKind.face) {
      return _isPointInsideFaceWithMargin(
        screenPoint,
        centerXNorm: candidateFaceUpdate.centerXNorm,
        centerYNorm: candidateFaceUpdate.centerYNorm,
        widthNorm: candidateFaceUpdate.widthNorm,
        heightNorm: candidateFaceUpdate.heightNorm,
      );
    }
    return false;
  }

  bool _shouldSuppressFaceHijackForTap(
    FocusExposureHudState hud, {
    List<HardwareFaceRect>? hardwareFaces,
    AfTrackingUpdate? candidateFaceUpdate,
  }) {
    final tapPoint = hud.focusReticleNormalized;
    if (tapPoint == null) {
      return false;
    }
    final isUnlatchedFaceMode =
        hud.afTrackingMode == AfTrackingMode.facePriority ||
        (hud.afTrackingMode == AfTrackingMode.faceAndObject &&
            !_isSubjectTrackerLatched);
    if (!isUnlatchedFaceMode || _tapTargetsDetectedFace) {
      return false;
    }
    if (_isScreenPointOnDetectedFace(
      tapPoint,
      hardwareFaces: hardwareFaces,
      candidateFaceUpdate: candidateFaceUpdate,
    )) {
      _tapTargetsDetectedFace = true;
      return false;
    }
    return true;
  }

  /// Sets the autofocus subject tracking mode (`Off`, `Face`, `Object`, `Face + Object`)
  /// and evaluates subject tracking on the active viewfinder frame (`S5`, `AF-09`).
  Future<void> setAfTrackingMode(AfTrackingMode mode) async {
    if (mode != AfTrackingMode.off && !_currentState.canTapToFocus) {
      return;
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    _isSubjectTrackerLatched = false;
    _bridge.resetAfSubjectTracker();
    if (mode == AfTrackingMode.off) {
      _setState(
        _currentState.copyWith(
          focusExposureHud: _currentState.focusExposureHud.copyWith(
            afTrackingMode: AfTrackingMode.off,
            clearTrackedSubject: true,
            clearTrackingAnchor: true,
          ),
        ),
      );
      _refreshViewfinder();
      await _evaluateAfTrackingOnCurrentLiveFrame();
      return;
    }
    final wasAutoFocus = _currentState.isAutoFocus;
    final currentAnchor =
        _currentState.focusExposureHud.trackingAnchorNormalized ??
        _currentState.focusExposureHud.focusReticleNormalized;
    _tapTargetsDetectedFace =
        currentAnchor != null &&
        _isScreenPointOnDetectedFace(
          currentAnchor,
          candidateFaceUpdate: _currentState.focusExposureHud.trackedSubject,
        );
    _setState(
      _currentState.copyWith(
        isAutoFocus: true,
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          afTrackingMode: mode,
          isMfDialActive: false,
          activeLoupe: FocusLoupeMagnification.off,
          clearTrackedSubject: true,
          trackingAnchorNormalized: mode.includesObjects ? currentAnchor : null,
          clearTrackingAnchor: !mode.includesObjects,
        ),
      ),
    );
    if (!wasAutoFocus) {
      _clearPendingManualFocusQueue();
      await _cameraService.setAutoFocus();
    }
    _refreshViewfinder();
    if (mode.includesObjects && currentAnchor != null) {
      final latched = _tryLatchSubjectTrackerAtScreenPoint(
        currentAnchor,
        mode: mode,
      );
      if (latched != null && latched.trackingLocked) {
        await _applyAfTrackingUpdate(latched);
        return;
      }
    }
    await _evaluateAfTrackingOnCurrentLiveFrame();
  }

  /// Cycles through available [AfTrackingMode]s (`Off` -> `Face` -> `Object` -> `Face+Obj` -> `Off`).
  Future<void> cycleAfTrackingMode() async {
    if (!_currentState.canTapToFocus) {
      return;
    }
    await setAfTrackingMode(
      _currentState.focusExposureHud.afTrackingMode.nextMode,
    );
  }

  Future<void> _evaluateAfTrackingOnCurrentLiveFrame() async {
    if (!_currentState.canTapToFocus) {
      return;
    }
    final hud = _currentState.focusExposureHud;
    final usesSmartDefault = hud.focusReticleNormalized == null;
    if (!hud.afTrackingMode.isEnabled && !usesSmartDefault) {
      return;
    }
    final decoded = _extractLiveRgbFrame();
    if (decoded == null) {
      return;
    }
    final liveCam =
        _currentState.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera
        ? _lastLiveCameraFrame
        : null;
    await _evaluateAndApplyAfTracking(
      rgbBytes: decoded.rgbBytes,
      width: decoded.width,
      height: decoded.height,
      hardwareFaces: liveCam?.detectedFaces ?? const <HardwareFaceRect>[],
    );
  }

  AfTrackingRequest? _buildAfTrackingRequestForFrame({
    required int width,
    required int height,
    List<HardwareFaceRect> hardwareFaces = const <HardwareFaceRect>[],
  }) {
    final hud = _currentState.focusExposureHud;
    final usesSmartDefault = hud.focusReticleNormalized == null;
    if (!_currentState.isAutoFocus ||
        !_currentState.canTapToFocus ||
        hud.aeAfLocked ||
        hud.spotMeterOnly ||
        (!hud.afTrackingMode.isEnabled && !usesSmartDefault) ||
        width <= 0 ||
        height <= 0) {
      return null;
    }
    final suppressFaceHijack = _shouldSuppressFaceHijackForTap(
      hud,
      hardwareFaces: hardwareFaces,
    );
    if (suppressFaceHijack &&
        hud.afTrackingMode == AfTrackingMode.facePriority &&
        hardwareFaces.isNotEmpty) {
      return null;
    }
    final effectiveMode =
        suppressFaceHijack && hud.afTrackingMode == AfTrackingMode.faceAndObject
        ? AfTrackingMode.objectTracking
        : hud.afTrackingMode;
    final effectiveFaces = suppressFaceHijack
        ? const <HardwareFaceRect>[]
        : hardwareFaces;
    final anchor = hud.trackingAnchorNormalized ?? hud.focusReticleNormalized;
    final prevTrack = hud.trackedSubject;
    final hasPrev = prevTrack != null && prevTrack.trackingLocked;
    return AfTrackingRequest(
      mode: effectiveMode,
      width: width,
      height: height,
      hardwareFaces: effectiveFaces,
      hasAnchorPoint: anchor != null,
      anchorXNorm: anchor?.dx ?? LayoutConstants.verticalCenterRatio,
      anchorYNorm: anchor?.dy ?? LayoutConstants.verticalCenterRatio,
      hasPreviousTrack: hasPrev,
      prevCenterXNorm:
          prevTrack?.centerXNorm ?? LayoutConstants.verticalCenterRatio,
      prevCenterYNorm:
          prevTrack?.centerYNorm ?? LayoutConstants.verticalCenterRatio,
      prevWidthNorm: prevTrack?.widthNorm ?? defaultAfTrackingBoxSpanNorm,
      prevHeightNorm: prevTrack?.heightNorm ?? defaultAfTrackingBoxSpanNorm,
    );
  }

  Future<void> _applyAfTrackingUpdate(AfTrackingUpdate update) async {
    final hud = _currentState.focusExposureHud;
    final usesSmartDefault = hud.focusReticleNormalized == null;
    if (!_currentState.isAutoFocus ||
        !_currentState.canTapToFocus ||
        hud.aeAfLocked ||
        hud.spotMeterOnly ||
        (!hud.afTrackingMode.isEnabled && !usesSmartDefault)) {
      return;
    }
    if ((update.subjectKind == TrackedSubjectKind.face ||
            hud.afTrackingMode == AfTrackingMode.facePriority) &&
        _shouldSuppressFaceHijackForTap(hud, candidateFaceUpdate: update)) {
      if (hud.trackedSubject != null) {
        _setState(
          _currentState.copyWith(
            focusExposureHud: _currentState.focusExposureHud.copyWith(
              clearTrackedSubject: true,
            ),
          ),
        );
      }
      return;
    }
    final prevTrack = hud.trackedSubject;
    final prevRegion = hud.lastMappedSensorRegion;
    final hasLiveHardwareDiopters =
        _currentState.feedSourceMode ==
            CameraFeedSourceMode.webOrDeviceCamera &&
        _lastLiveCameraFrame?.sensorFocusDistanceDiopters != null &&
        _lastLiveCameraFrame!.sensorFocusDistanceDiopters! >= 0.0;
    final hasBenchTapReticle =
        _currentState.feedSourceMode == CameraFeedSourceMode.calibrationBench &&
        hud.focusReticleNormalized != null;
    final effectiveFocusDistanceM =
        (hasLiveHardwareDiopters || hasBenchTapReticle)
        ? _currentState.focusDistanceM
        : update.estimatedFocusDistanceM;
    final hasAuthoritativeDistance =
        hasLiveHardwareDiopters ||
        _currentState.feedSourceMode == CameraFeedSourceMode.calibrationBench;
    if (!update.trackingLocked) {
      if (!usesSmartDefault) {
        if (prevTrack != null && prevTrack.trackingLocked) {
          _setState(
            _currentState.copyWith(
              focusExposureHud: _currentState.focusExposureHud.copyWith(
                trackedSubject: update,
              ),
            ),
          );
        }
        return;
      }
      final smartPoint = Offset(update.centerXNorm, update.centerYNorm);
      final region = _mapNormalizedPointToSensorRegion(smartPoint);
      final dofZone = _currentState.computeActiveSensorDofZone(
        _bridge,
        focusDistanceMOverride: effectiveFocusDistanceM,
      );
      final shouldDispatchSmartAf =
          _currentState.feedSourceMode ==
              CameraFeedSourceMode.webOrDeviceCamera &&
          _currentState.canTapToFocus &&
          (prevRegion == null ||
              (prevRegion.normX - region.normX).abs() >=
                  afTrackingHardwareDispatchDeltaThresholdNorm ||
              (prevRegion.normY - region.normY).abs() >=
                  afTrackingHardwareDispatchDeltaThresholdNorm);
      _lastFocusM = effectiveFocusDistanceM;
      _setState(
        _currentState.copyWith(
          focusDistanceM: effectiveFocusDistanceM,
          focusExposureHud: _currentState.focusExposureHud.copyWith(
            trackedSubject: hud.afTrackingMode.isEnabled ? update : null,
            clearTrackedSubject: !hud.afTrackingMode.isEnabled,
            halFocusDistanceM: hasAuthoritativeDistance
                ? effectiveFocusDistanceM
                : null,
            clearHalFocusDistance: !hasAuthoritativeDistance,
            dofZone: dofZone,
            lastMappedSensorRegion: region,
          ),
        ),
      );
      if (shouldDispatchSmartAf) {
        await _cameraService.setFocusMeteringPoint(
          normX: region.normX,
          normY: region.normY,
          sensorLeft: region.left,
          sensorTop: region.top,
          sensorRight: region.right,
          sensorBottom: region.bottom,
          continuousTracking: true,
        );
      }
      return;
    }

    final trackedPoint = Offset(update.centerXNorm, update.centerYNorm);
    final region = _mapNormalizedPointToSensorRegion(trackedPoint);
    final dofZone = _currentState.computeActiveSensorDofZone(
      _bridge,
      focusDistanceMOverride: effectiveFocusDistanceM,
    );
    final shouldDispatchHardwareAf =
        _currentState.canTapToFocus &&
        (prevTrack == null ||
            !prevTrack.trackingLocked ||
            prevTrack.kind != update.kind ||
            (prevTrack.centerXNorm - update.centerXNorm).abs() >=
                afTrackingHardwareDispatchDeltaThresholdNorm ||
            (prevTrack.centerYNorm - update.centerYNorm).abs() >=
                afTrackingHardwareDispatchDeltaThresholdNorm);

    _lastFocusM = effectiveFocusDistanceM;
    _setState(
      _currentState.copyWith(
        focusDistanceM: effectiveFocusDistanceM,
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          trackedSubject: update,
          halFocusDistanceM: hasAuthoritativeDistance
              ? effectiveFocusDistanceM
              : null,
          clearHalFocusDistance: !hasAuthoritativeDistance,
          dofZone: dofZone,
          lastMappedSensorRegion: region,
        ),
      ),
    );
    if (shouldDispatchHardwareAf) {
      await _cameraService.setFocusMeteringPoint(
        normX: region.normX,
        normY: region.normY,
        sensorLeft: region.left,
        sensorTop: region.top,
        sensorRight: region.right,
        sensorBottom: region.bottom,
        continuousTracking: true,
      );
    }
  }

  static double _mirrorXForFrontRgb(double xNorm, {required bool isFront}) =>
      isFront ? (1.0 - xNorm).clamp(0.0, 1.0) : xNorm.clamp(0.0, 1.0);

  static AfTrackingUpdate _mirrorUpdateXIfFront(
    AfTrackingUpdate update, {
    required bool isFront,
  }) => !isFront
      ? update
      : AfTrackingUpdate(
          mode: update.mode,
          subjectKind: update.subjectKind,
          trackingLocked: update.trackingLocked,
          centerXNorm: _mirrorXForFrontRgb(update.centerXNorm, isFront: true),
          centerYNorm: update.centerYNorm,
          widthNorm: update.widthNorm,
          heightNorm: update.heightNorm,
          confidence: update.confidence,
          estimatedDistanceM: update.estimatedDistanceM,
        );

  AfTrackingUpdate? _tryLatchSubjectTrackerAtScreenPoint(
    Offset screenPoint, {
    required AfTrackingMode mode,
  }) {
    final liveCam = _lastLiveCameraFrame;
    final decoded = (liveCam != null && liveCam.width > 0 && liveCam.height > 0)
        ? (BmpRgbDecoder.extractRgb8Frame(
                liveCam.rgbBytes,
                width: liveCam.width,
                height: liveCam.height,
              ) ??
              _extractLiveRgbFrame())
        : _extractLiveRgbFrame();
    if (decoded == null) {
      return null;
    }
    final rgbBytes = decoded.rgbBytes;
    final width = decoded.width;
    final height = decoded.height;
    final isFront =
        _currentState.hardwareCapabilities.lensFacing == CameraLensFacing.front;
    final rgbCenterX = _mirrorXForFrontRgb(screenPoint.dx, isFront: isFront);
    final seedEval = _bridge.evaluateAfSubjectTracking(
      rgbBytes: rgbBytes,
      request: AfTrackingRequest(
        mode: AfTrackingMode.objectTracking,
        width: width,
        height: height,
        hardwareFaces: const <HardwareFaceRect>[],
        hasAnchorPoint: true,
        anchorXNorm: rgbCenterX,
        anchorYNorm: screenPoint.dy.clamp(0.0, 1.0),
        hasPreviousTrack: false,
        prevCenterXNorm: rgbCenterX,
        prevCenterYNorm: screenPoint.dy.clamp(0.0, 1.0),
        prevWidthNorm: defaultAfTrackingBoxSpanNorm,
        prevHeightNorm: defaultAfTrackingBoxSpanNorm,
      ),
    );
    final lockedRaw = _bridge.lockAfSubjectTracker(
      rgbBytes: rgbBytes,
      request: AfSubjectLockRequest(
        width: width,
        height: height,
        mode: mode,
        centerXNorm: seedEval.trackingLocked
            ? seedEval.centerXNorm
            : rgbCenterX,
        centerYNorm: seedEval.trackingLocked
            ? seedEval.centerYNorm
            : screenPoint.dy.clamp(0.0, 1.0),
        widthNorm: seedEval.trackingLocked
            ? seedEval.widthNorm
            : defaultAfTrackingBoxSpanNorm,
        heightNorm: seedEval.trackingLocked
            ? seedEval.heightNorm
            : defaultAfTrackingBoxSpanNorm,
      ),
    );
    _isSubjectTrackerLatched = lockedRaw.trackingLocked;
    return _mirrorUpdateXIfFront(lockedRaw, isFront: isFront);
  }

  Future<AfTrackingUpdate> _evaluateTrackingInScreenSpaceAsync({
    required Uint8List rgbBytes,
    required int width,
    required int height,
    required AfTrackingRequest screenRequest,
  }) async {
    final isFront =
        _currentState.hardwareCapabilities.lensFacing == CameraLensFacing.front;
    if (_isSubjectTrackerLatched &&
        rgbBytes.isNotEmpty &&
        (screenRequest.mode == AfTrackingMode.objectTracking ||
            (screenRequest.mode == AfTrackingMode.faceAndObject &&
                screenRequest.hardwareFaces.isEmpty &&
                screenRequest.hasAnchorPoint))) {
      final updatedRaw =
          (isNativeRustOffloadSynchronous ||
              _captureWorker.runsSynchronouslyInTests)
          ? _bridge.updateAfSubjectTracker(
              rgbBytes: rgbBytes,
              width: width,
              height: height,
            )
          : await runNativeRustOffload(
              _buildUpdateAfSubjectTrackerTask(
                rgbBytes: rgbBytes,
                width: width,
                height: height,
              ),
            );
      if (updatedRaw.trackingLocked) {
        return _mirrorUpdateXIfFront(updatedRaw, isFront: isFront);
      }
      _isSubjectTrackerLatched = false;
    }

    final rgbRequest = !isFront
        ? screenRequest
        : AfTrackingRequest(
            mode: screenRequest.mode,
            width: screenRequest.width,
            height: screenRequest.height,
            hardwareFaces: <HardwareFaceRect>[
              for (final face in screenRequest.hardwareFaces)
                HardwareFaceRect(
                  centerXNorm: _mirrorXForFrontRgb(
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
            anchorXNorm: _mirrorXForFrontRgb(
              screenRequest.anchorXNorm,
              isFront: true,
            ),
            anchorYNorm: screenRequest.anchorYNorm,
            hasPreviousTrack: screenRequest.hasPreviousTrack,
            prevCenterXNorm: _mirrorXForFrontRgb(
              screenRequest.prevCenterXNorm,
              isFront: true,
            ),
            prevCenterYNorm: screenRequest.prevCenterYNorm,
            prevWidthNorm: screenRequest.prevWidthNorm,
            prevHeightNorm: screenRequest.prevHeightNorm,
          );
    final worker = _captureWorker;
    final rawUpdate = worker is AuxiliaryOffThreadCaptureWorker
        ? await worker.evaluateAfSubjectTracking(
            rgbBytes: rgbBytes,
            request: rgbRequest,
          )
        : _bridge.evaluateAfSubjectTracking(
            rgbBytes: rgbBytes,
            request: rgbRequest,
          );
    return _mirrorUpdateXIfFront(rawUpdate, isFront: isFront);
  }

  /// Evaluates face/object autofocus subject tracking on an ungraded RGB frame
  /// (plus optional hardware face detection rects) and updates continuous AF/AE regions.
  Future<void> _evaluateAndApplyAfTracking({
    required Uint8List rgbBytes,
    required int width,
    required int height,
    List<HardwareFaceRect> hardwareFaces = const <HardwareFaceRect>[],
  }) async {
    if (rgbBytes.isEmpty &&
        _currentState.feedSourceMode !=
            CameraFeedSourceMode.webOrDeviceCamera) {
      return;
    }
    final request = _buildAfTrackingRequestForFrame(
      width: width,
      height: height,
      hardwareFaces: hardwareFaces,
    );
    if (request == null) {
      return;
    }
    final update = await _evaluateTrackingInScreenSpaceAsync(
      rgbBytes: rgbBytes,
      width: width,
      height: height,
      screenRequest: request,
    );
    await _applyAfTrackingUpdate(update);
  }
}
