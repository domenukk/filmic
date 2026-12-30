part of 'camera_state.dart';

const String _vulkanTextureBootstrapBackend = 'Vulkan Zero-Copy Texture';
const int _defaultBootstrapLongSide = 1920;
const int _defaultBootstrapShortSide = 1440;
final Uint8List _emptyBootstrapBmp = Uint8List(0);
final Uint32List _emptyBootstrapHist = Uint32List(0);
final Float32List _emptyBootstrapFloats = Float32List(0);
final FrameScopes _emptyBootstrapScopes = FrameScopes(
  lumaHistogram: _emptyBootstrapHist,
  redHistogram: _emptyBootstrapHist,
  greenHistogram: _emptyBootstrapHist,
  blueHistogram: _emptyBootstrapHist,
  waveformColumns: const <WaveformColumn>[],
  shadowClippingRatio: 0.0,
  highlightClippingRatio: 0.0,
  meanLumaIre: 0.0,
  dynamicRangeStops: 0.0,
  focusSharpnessScore: 0.0,
  estimatedTemperatureK: 5500.0,
  estimatedTint: 0.0,
  vectorscopeBins: _emptyBootstrapFloats,
  rgbParadeBins: _emptyBootstrapFloats,
);

/// Trash/prune/export gating, live capability checks, and close-focus
/// auto-handoff planning for [FilmicStudioState].
extension FilmicStudioStateCapabilitiesAndHandoffX on FilmicStudioState {
  /// Total number of soft-deleted photos and video clips in the Trash Bin.
  int get trashedCount => trashedRoll.length + trashedVideoClips.length;

  /// True when at least one photo or video clip is in the Trash Bin.
  bool get hasTrashedItems =>
      trashedRoll.isNotEmpty || trashedVideoClips.isNotEmpty;

  /// True when the selected Darkroom photo has an internal RAW `.dng` negative
  /// AND at least one rendered output so pruning is safe (`S61.2`).
  bool get canPruneSelectedCaptureRaw {
    if (selectedVideoClip != null) {
      return false;
    }
    final selected = selectedCapture;
    if (selected == null ||
        selected.isDeveloping ||
        selected.isRawOnly ||
        !selected.summary.hasNegative) {
      return false;
    }
    return computeDeduplicatedPrunableRawStats(
      capturedRoll,
    ).prunableRawOwnerIds.contains(selected.effectiveRawOwnerId);
  }

  /// Deduplicated count of active shared RAW `.dng` negatives eligible for pruning (`S61.2`).
  int get prunableRawCount =>
      computeDeduplicatedPrunableRawStats(capturedRoll).count;

  /// Reclaimable internal RAW `.dng` byte size for the selected Darkroom photo (`S38.3` / `S61.2`).
  int get selectedCapturePrunableRawBytes =>
      canPruneSelectedCaptureRaw ? (selectedCapture?.dngSizeBytes ?? 0) : 0;

  /// Deduplicated total reclaimable RAW `.dng` bytes across active Darkroom stacks (`S61.2`).
  int get prunableRawBytes =>
      computeDeduplicatedPrunableRawStats(capturedRoll).totalBytes;

  /// True when the selected Darkroom video clip has a saved OS library/disk export that can be removed (`S38.3`).
  /// Always `false` on Web because browser downloads cannot be deleted programmatically.
  bool get canRemoveSelectedVideoExport =>
      !kIsWeb &&
      selectedVideoClip != null &&
      !selectedVideoClip!.isDeveloping &&
      selectedVideoClip!.hasSavedExport;

  /// True when the selected Darkroom item (photo or video clip) has a saved export that can be removed (`S38.3`).
  bool get canRemoveSelectedExport => selectedVideoClip != null
      ? canRemoveSelectedVideoExport
      : canRemoveSelectedCaptureExport;

  /// True when the selected Darkroom photo has a saved OS library/disk export that can be removed.
  /// Always `false` on Web because browser downloads cannot be deleted programmatically.
  bool get canRemoveSelectedCaptureExport {
    if (kIsWeb || selectedVideoClip != null) {
      return false;
    }
    final selected = selectedCapture;
    if (selected == null || selected.isDeveloping) {
      return false;
    }
    if (selected.hasSavedExport) {
      return true;
    }
    final bundle = lastExportedBundle;
    if (bundle == null) {
      return false;
    }
    final safeStem = AppConstants.safeFileStem(
      selected.effectiveExportBasename,
    );
    return bundle.jpgPath.contains(safeStem) ||
        bundle.filmicSidecarPath.contains(safeStem) ||
        (bundle.dngPath?.contains(safeStem) ?? false);
  }

  /// Unified Darkroom Trash Bin entries sorted newest-trashed first.
  List<RollItem> get trashedRollItems {
    final items = <RollItem>[
      for (var i = 0; i < trashedRoll.length; i++)
        PhotoRollItem(
          photo: trashedRoll[i],
          capturedAt:
              trashedRoll[i].capturedAt ??
              _legacyRollEpoch.add(Duration(seconds: trashedRoll.length - i)),
        ),
      ...trashedVideoClips,
    ];
    items.sort(
      (a, b) =>
          (b.trashedAt ?? b.capturedAt).compareTo(a.trashedAt ?? a.capturedAt),
    );
    return items;
  }

  /// Workspace-aware undo availability (`QuickUndo` stack in Darkroom / Settings, `EditHistory` elsewhere).
  bool get canUndo =>
      (activeWorkspace == WorkspaceTab.darkroom ||
          (activeWorkspace == WorkspaceTab.diagnostics && canQuickUndo))
      ? quickUndoStackLabel != null
      : editHistory.canUndo;

  /// Human-readable label of the next undo target in the active workspace.
  String? get undoTargetLabel =>
      (activeWorkspace == WorkspaceTab.darkroom ||
          (activeWorkspace == WorkspaceTab.diagnostics && canQuickUndo))
      ? quickUndoStackLabel
      : (editHistory.canUndo ? editHistory.currentEntry?.label : null);

  /// True when a reversible Darkroom quick-undo action or banner is available.
  bool get canQuickUndo =>
      quickUndoBanner != null || quickUndoStackLabel != null;

  /// Whether the shutter may fire.
  bool get canReleaseShutter {
    final isPhotoCapture =
        captureMode != CaptureMode.video && !isRecordingVideo;
    if (isPhotoCapture &&
        filmRollSession.isRollFinished &&
        filmRollSession.noPeeking) {
      return false;
    }
    return switch (feedSourceMode) {
      CameraFeedSourceMode.calibrationBench => true,
      CameraFeedSourceMode.webOrDeviceCamera =>
        liveCameraStatus is LiveCameraStreaming,
    };
  }

  /// Mirror / split / crop the web GPU viewfinder applies.
  GpuViewfinderView get gpuViewfinderView {
    final cropFactor = effectiveViewfinderCropFactor;
    return GpuViewfinderView(
      mirror: hardwareCapabilities.lensFacing == CameraLensFacing.front,
      splitRatio: logFlatViewEnabled
          ? LayoutConstants.splitCompareFullyUngraded
          : (effectiveSplitCompareEnabled ? effectiveSplitCompareRatio : null),
      cropScale: framingViewMode == FramingViewMode.cropView
          ? cropFactor.clamp(
              LayoutConstants.unscaledCropFactor,
              LayoutConstants.maxViewfinderCropScale,
            )
          : LayoutConstants.unscaledCropFactor,
      onScreen: switch (activeWorkspace) {
        WorkspaceTab.viewfinder ||
        WorkspaceTab.filmLab => captureStatus is! CaptureStatusInProgress,
        WorkspaceTab.darkroom || WorkspaceTab.diagnostics => false,
      },
    );
  }

  /// Plate a live surface shows while [liveFrame] is `null`.
  ViewfinderPlateKind get missingFramePlate => switch (liveCameraStatus) {
    LiveCameraConnecting() => ViewfinderPlateKind.connecting,
    LiveCameraUnavailable() => ViewfinderPlateKind.noCamera,
    LiveCameraStreaming() ||
    LiveCameraIdle() => ViewfinderPlateKind.waitingForFrame,
  };

  /// Whether the zero-copy hardware-graded `FlutterTexture` currently owns the
  /// live viewfinder surface (no split-compare, hold-original, or Log-flat BMP).
  bool get isHardwareFlutterTextureLive {
    final isVideoLogFlat =
        (captureMode == CaptureMode.video ||
            recordingState is RecordingActive) &&
        logFlatViewEnabled;
    return feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera &&
        livePreviewSurface == LivePreviewSurface.flutterTexture &&
        previewTextureId != null &&
        !effectiveSplitCompareEnabled &&
        !holdingOriginalCompare &&
        !isVideoLogFlat;
  }

  /// Authoritative `(width, height)` for sizing [ViewfinderCanvas]'s
  /// `AspectRatio`: when a zero-copy hardware `FlutterTexture` is live and has
  /// reported exact Vulkan/Metal swapchain dimensions, uses those directly so
  /// neither stale cross-lens/cross-rotation `liveFrame` dimensions nor
  /// `160px` even-quantized scope thumbs can stretch or jitter the viewport.
  (int, int) resolvedLiveViewfinderDimensions(LiveViewfinderFrame? frame) {
    final texW = previewTextureWidth;
    final texH = previewTextureHeight;
    if (isHardwareFlutterTextureLive &&
        texW != null &&
        texW > 0 &&
        texH != null &&
        texH > 0) {
      return (texW, texH);
    }
    return (frame?.width ?? 0, frame?.height ?? 0);
  }

  static const int _fullCircleDegrees = 360;
  static const int _quarterTurnDegrees = 90;
  static const int _threeQuarterTurnDegrees = 270;

  /// Relative clockwise preview rotation matching Android
  /// `HardwareCameraPluginRules.computeRelativePreviewRotationDegrees`.
  int get _relativeBootstrapPreviewRotationDegrees {
    final sensorDeg = switch (hardwareCapabilities.sensorOrientation) {
      SensorMountOrientation.deg0 => 0,
      SensorMountOrientation.deg90 => _quarterTurnDegrees,
      SensorMountOrientation.deg180 => 180,
      SensorMountOrientation.deg270 => _threeQuarterTurnDegrees,
    };
    final snappedDisplay =
        ((displayRotationDegrees % _fullCircleDegrees) + _fullCircleDegrees) %
        _fullCircleDegrees;
    if (hardwareCapabilities.lensFacing == CameraLensFacing.front) {
      return (sensorDeg + snappedDisplay) % _fullCircleDegrees;
    }
    return (sensorDeg - snappedDisplay + _fullCircleDegrees) %
        _fullCircleDegrees;
  }

  /// Returns [liveFrame] when available, or a zero-copy GPU-texture bootstrap
  /// frame as soon as [LivePreviewSurface.flutterTexture] starts streaming so
  /// the hardware viewfinder mounts immediately without waiting on the first
  /// background CPU scopes/telemetry readback.
  LiveViewfinderFrame? get effectiveLiveViewfinderFrame {
    if (liveFrame != null) {
      return liveFrame;
    }
    final canBootstrapTexture =
        liveCameraStatus is LiveCameraStreaming && isHardwareFlutterTextureLive;
    if (!canBootstrapTexture) {
      return null;
    }
    final texW = previewTextureWidth;
    final texH = previewTextureHeight;
    final int uprightW;
    final int uprightH;
    if (texW != null && texW > 0 && texH != null && texH > 0) {
      uprightW = texW;
      uprightH = texH;
    } else {
      final rawW = hardwareCapabilities.sensorWidth;
      final rawH = hardwareCapabilities.sensorHeight;
      final hasSensorDims = rawW > 0 && rawH > 0;
      final longSide = hasSensorDims
          ? (rawW >= rawH ? rawW : rawH)
          : _defaultBootstrapLongSide;
      final shortSide = hasSensorDims
          ? (rawW >= rawH ? rawH : rawW)
          : _defaultBootstrapShortSide;
      final relRot = _relativeBootstrapPreviewRotationDegrees;
      final swapsAxes =
          relRot == _quarterTurnDegrees || relRot == _threeQuarterTurnDegrees;
      uprightW = swapsAxes ? shortSide : longSide;
      uprightH = swapsAxes ? longSide : shortSide;
    }
    return LiveViewfinderFrame(
      width: uprightW,
      height: uprightH,
      gradedBmpBytes: _emptyBootstrapBmp,
      ungradedBmpBytes: _emptyBootstrapBmp,
      scopes: _emptyBootstrapScopes,
      executionBackend: _vulkanTextureBootstrapBackend,
      processingTimeMs: 0.0,
    );
  }

  /// Whether UI/control capabilities should be gated by probed live hardware
  /// capabilities (`true` on connected real/browser cameras; `false` on
  /// Calibration Bench or unprobed headless mock state).
  bool get isLiveCapabilityGatedCamera =>
      feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera &&
      hardwareCapabilities.hasCameraHardware;

  /// Whether tapping a point on the viewfinder can steer autofocus.
  bool get canTapToFocus =>
      !isLiveCapabilityGatedCamera || hardwareCapabilities.supportsFocusRegions;

  /// Whether tapping a point on the viewfinder can steer spot auto-exposure.
  bool get canTapToMeterExposure =>
      !isLiveCapabilityGatedCamera ||
      hardwareCapabilities.supportsExposureRegions;

  /// Whether tapping a point on the viewfinder can either focus or spot-meter.
  bool get canTapFocusOrMeter => canTapToFocus || canTapToMeterExposure;

  /// Whether manual focus distance (`MF`) is controllable on the active camera.
  bool get canControlManualFocus =>
      !isLiveCapabilityGatedCamera || hardwareCapabilities.supportsManualFocus;

  /// Whether any focus control (`AF` region, `AF` lock, or `MF`) is available.
  bool get canControlAnyFocus =>
      !isLiveCapabilityGatedCamera ||
      hardwareCapabilities.supportsFocusRegions ||
      hardwareCapabilities.supportsManualFocus ||
      hardwareCapabilities.supportsAfLock;

  /// Whether long-pressing can lock hardware exposure (`AE`) or focus (`AF`).
  bool get canLockAeOrAf =>
      !isLiveCapabilityGatedCamera ||
      hardwareCapabilities.supportsAeLock ||
      hardwareCapabilities.supportsAfLock;

  /// Whether manual sensor shutter speed (`SS`) is controllable on the active camera.
  bool get canControlShutterSpeed =>
      feedSourceMode == CameraFeedSourceMode.calibrationBench ||
      hardwareCapabilities.exposureTimeRangeNs.isSupported;

  /// Whether manual sensor ISO sensitivity is controllable on the active camera.
  bool get canControlIso =>
      feedSourceMode == CameraFeedSourceMode.calibrationBench ||
      hardwareCapabilities.isoRange.isSupported;

  /// Whether the device exposes an alternate camera to flip/switch between
  /// (remains `true` on single-lens selfie cameras when a rear camera exists).
  bool get canFlipCamera =>
      !isLiveCapabilityGatedCamera || hardwareCapabilities.canFlipCamera;

  /// Whether the electronic horizon / plumb-bob level has live gravity sensor
  /// data (or simulated Calibration Bench tilt).
  bool get canUseHorizonLevel =>
      !isLiveCapabilityGatedCamera ||
      horizonLevel.mode != HorizonLevelMode.unavailable;

  /// Whether RAW DNG single-shot, burst stack, and HDR bracket capture modes
  /// are supported by the active sensor or Calibration Bench.
  bool get canUseRawCaptureModes =>
      !isLiveCapabilityGatedCamera || hardwareCapabilities.supportsRawSensor;

  /// Whether the Calibration Bench Bayer RAW sensor simulator toggle applies.
  bool get canToggleBayerRawBench => !isLiveCapabilityGatedCamera;

  /// Calibrated minimum-focus diopters (`1 / minFocusMeters`) for physical [cameraId].
  double? minFocusDioptersForCamera(String? cameraId) {
    if (cameraId == null) {
      return null;
    }
    for (final spec in hardwareCapabilities.physicalCameras) {
      if (spec.cameraId == cameraId && spec.minFocusDistanceDiopters != null) {
        return spec.minFocusDistanceDiopters;
      }
    }
    final activeOrSession =
        hardwareCapabilities.activePhysicalCameraId == cameraId ||
        hardwareCapabilities.cameraId == cameraId;
    if (activeOrSession &&
        hardwareCapabilities.minFocusDistanceDiopters > 0.0) {
      return hardwareCapabilities.minFocusDistanceDiopters;
    }
    return null;
  }

  /// Resolves an automatic close-focus lens handoff plan from rear physical [sourceCameraId]
  /// in Rust (`resolveCloseFocusHandoff`: main -> macro-AF ultrawide or close-limited
  /// telephoto -> closer-focusing wider AF lens, never selecting a `0.0 D` fixed-focus lens),
  /// or `null` when unsupported.
  CloseFocusHandoffPlan? resolveCloseFocusHandoffPlan(
    String? sourceCameraId, {
    LensRoute? defaultStopOverride,
    double? framedFocalMmOverride,
    double? focusDistanceM,
    double? sensorDiopters,
  }) {
    if (sourceCameraId == null ||
        hardwareCapabilities.lensFacing != CameraLensFacing.back ||
        availablePhysicalCameras.length < 2) {
      return null;
    }
    final nativeStops = focalStops
        .where((s) => s.isNativeStop)
        .toList(growable: false);
    if (nativeStops.length < 2) {
      return null;
    }
    final result = rust_ssot_camera.resolveCloseFocusHandoff(
      request: rust_ssot_camera.CloseFocusHandoffRequest(
        isRearCamera: hardwareCapabilities.lensFacing == CameraLensFacing.back,
        sourceCameraId: sourceCameraId,
        defaultMainCameraId:
            defaultStopOverride?.physicalCameraId ??
            hardwareCapabilities.cameraId,
        framedFocalMmOverride: framedFocalMmOverride,
        candidates: <rust_ssot_camera.CameraLensRoutingCandidate>[
          for (final stop in nativeStops)
            rust_ssot_camera.CameraLensRoutingCandidate(
              cameraId: stop.physicalCameraId,
              equivalentFocalMm: stop.equivalentFocalMm,
              effectiveMegapixels: stop.effectiveMegapixels,
              minFocusDistanceDiopters: minFocusDioptersForCamera(
                stop.physicalCameraId,
              ),
            ),
        ],
        focusDistanceM: focusDistanceM,
        sensorDiopters: sensorDiopters,
      ),
    );
    if (result == null) {
      return null;
    }
    final targetStop = nativeStops
        .where((s) => s.physicalCameraId == result.targetCameraId)
        .firstOrNull;
    if (targetStop == null) {
      return null;
    }
    return CloseFocusHandoffPlan(
      targetStop: targetStop,
      exitDistanceM: result.exitDistanceM,
      isTeleCloseFocus: result.isTeleCloseFocus,
      minTriggerDiopters: result.minTriggerDiopters,
      cropFactor: result.cropFactor,
      shouldEnter: result.shouldEnter,
      shouldExit: result.shouldExit,
    );
  }

  /// True when the connected rear camera array exposes at least one eligible
  /// close-focus auto-handoff lens pair (main -> macro-AF ultrawide or
  /// close-limited telephoto -> closer-focusing wider AF lens).
  bool get canUseAutoMacroHandoff {
    if (!isLiveCapabilityGatedCamera ||
        hardwareCapabilities.lensFacing != CameraLensFacing.back ||
        availablePhysicalCameras.length < 2) {
      return false;
    }
    for (final stop in focalStops) {
      if (stop.isNativeStop &&
          resolveCloseFocusHandoffPlan(stop.physicalCameraId) != null) {
        return true;
      }
    }
    return false;
  }
}

/// Resolved close-focus optical handoff plan for a rear multi-camera lens stop.
final class CloseFocusHandoffPlan {
  const CloseFocusHandoffPlan({
    required this.targetStop,
    required this.exitDistanceM,
    required this.isTeleCloseFocus,
    this.minTriggerDiopters,
    this.cropFactor = LayoutConstants.unscaledCropFactor,
    this.shouldEnter = false,
    this.shouldExit = false,
  });

  /// Wider autofocusing native stop to switch to and crop into.
  final LensRoute targetStop;

  /// Schmitt-trigger return distance (meters) restoring the origin camera.
  final double exitDistanceM;

  /// True for telephoto -> wider AF handoff; false for main -> macro-AF ultrawide.
  final bool isTeleCloseFocus;

  /// Minimum settled sensor diopters triggering a telephoto near-limit handoff.
  final double? minTriggerDiopters;

  /// Linear digital crop factor (`>= 1.0`) required on [targetStop] to preserve framing.
  final double cropFactor;

  /// Whether the live AF sample supplied to `resolveCloseFocusHandoffPlan` met entry criteria.
  final bool shouldEnter;

  /// Whether the live AF sample supplied to `resolveCloseFocusHandoffPlan` met exit criteria.
  final bool shouldExit;
}
