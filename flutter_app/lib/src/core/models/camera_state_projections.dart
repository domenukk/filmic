part of 'camera_state.dart';

final DateTime _legacyRollEpoch = DateTime.fromMillisecondsSinceEpoch(
  AppConstants.legacyRollEpochMs,
  isUtc: true,
);

typedef _SyncedCopySelection = ({
  int selectedCaptureIndex,
  String? selectedVideoClipId,
  String? selectedRollItemId,
  Map<String, String> activeRenderIdByStackId,
});

/// Roll item projections, software manual exposure fallback, GPU viewfinder
/// view configuration, and missing-frame plate selection on [FilmicStudioState].
extension FilmicStudioStateProjectionsX on FilmicStudioState {
  /// Synthetic base time for photos persisted before `capturedAt` was recorded.

  static const String _framePrefix = 'FRM-';
  static const String _videoPrefix = 'VID-';
  static const String _devVideoPrefix = 'DEV-';
  static const int _frameIdPadWidth = 4;

  static int? _parseRollItemOrderNumber(String id) {
    for (final prefix in const <String>[
      _framePrefix,
      _videoPrefix,
      _devVideoPrefix,
    ]) {
      if (id.startsWith(prefix)) {
        final tail = id.substring(prefix.length);
        final variantIdx = tail.indexOf(AppConstants.renderVariantIdInfix);
        final numericPart = variantIdx > 0
            ? tail.substring(0, variantIdx)
            : tail;
        return int.tryParse(numericPart);
      }
    }
    return null;
  }

  static int _compareUnifiedRollItems(RollItem a, RollItem b) {
    final byTime = b.capturedAt.compareTo(a.capturedAt);
    if (byTime != 0) {
      return byTime;
    }
    final aKey = switch (a) {
      PhotoRollItem(:final stackId) => stackId,
      VideoRollItem(:final effectiveStackId) => effectiveStackId,
    };
    final bKey = switch (b) {
      PhotoRollItem(:final stackId) => stackId,
      VideoRollItem(:final effectiveStackId) => effectiveStackId,
    };
    final aNum = _parseRollItemOrderNumber(aKey);
    final bNum = _parseRollItemOrderNumber(bKey);
    if (aNum != null && bNum != null && aNum != bNum) {
      return bNum.compareTo(aNum);
    }
    return bKey.compareTo(aKey);
  }

  static bool _rollItemMatchesId(RollItem item, String targetId) =>
      switch (item) {
        PhotoRollItem(:final id, :final stackId, :final stackRenders) =>
          stackId == targetId ||
              id == targetId ||
              stackRenders.any((r) => r.id == targetId),
        VideoRollItem(
          :final id,
          :final effectiveStackId,
          :final stackRenders,
        ) =>
          effectiveStackId == targetId ||
              id == targetId ||
              stackRenders.any((r) => r.id == targetId),
      };

  static int _resolveActiveRenderIndexForStack({
    required List<CapturedFrameRecord> roll,
    required String stackId,
    required Map<String, String> activeRenderByStack,
    required int fallbackIndex,
  }) {
    if (roll.isEmpty) {
      return 0;
    }
    final preferredId = activeRenderByStack[stackId];
    if (preferredId != null) {
      final preferredIdx = roll.indexWhere(
        (r) => r.id == preferredId && r.effectiveStackId == stackId,
      );
      if (preferredIdx >= 0) {
        return preferredIdx;
      }
    }
    var bestIdx = -1;
    var bestOrdinal = -1;
    for (var i = 0; i < roll.length; i++) {
      final r = roll[i];
      if (r.effectiveStackId == stackId || r.id == stackId) {
        if (bestIdx < 0 || r.renderOrdinal >= bestOrdinal) {
          bestIdx = i;
          bestOrdinal = r.renderOrdinal;
        }
      }
    }
    return bestIdx >= 0 ? bestIdx : fallbackIndex.clamp(0, roll.length - 1);
  }

  static _SyncedCopySelection _syncCopySelection({
    required FilmicStudioState prev,
    required List<CapturedFrameRecord> nextCapturedRoll,
    required List<VideoRollItem> nextCapturedVideos,
    required int? selectedCaptureIndex,
    required String? selectedVideoClipId,
    required bool clearSelectedVideoClipId,
    required String? selectedRollItemId,
    required bool clearSelectedRollItemId,
    required Map<String, String>? activeRenderIdByStackId,
    required String? inFlightCaptureFrameId,
    required bool clearInFlightCaptureFrameId,
  }) {
    var nextActiveMap = activeRenderIdByStackId ?? prev.activeRenderIdByStackId;
    final effectiveInFlightId = clearInFlightCaptureFrameId
        ? null
        : (inFlightCaptureFrameId ?? prev.inFlightCaptureFrameId);
    final rawVideoId = clearSelectedVideoClipId
        ? null
        : (selectedVideoClipId ?? prev.selectedVideoClipId);

    if (clearSelectedRollItemId) {
      return (
        selectedCaptureIndex: selectedCaptureIndex ?? 0,
        selectedVideoClipId: clearSelectedVideoClipId
            ? null
            : selectedVideoClipId,
        selectedRollItemId: null,
        activeRenderIdByStackId: nextActiveMap,
      );
    }

    if (selectedRollItemId != null) {
      final matchingVideo = nextCapturedVideos
          .where(
            (c) =>
                c.id == selectedRollItemId ||
                c.effectiveStackId == selectedRollItemId,
          )
          .toList(growable: false);
      if (matchingVideo.isNotEmpty) {
        final exact = matchingVideo
            .where((c) => c.id == selectedRollItemId)
            .firstOrNull;
        final stackId = (exact ?? matchingVideo.first).effectiveStackId;
        final specificVariantId = (exact != null && exact.id != stackId)
            ? exact.id
            : null;
        final preferredId =
            specificVariantId ??
            selectedVideoClipId ??
            nextActiveMap[stackId] ??
            exact?.id;
        final activeClip =
            (preferredId != null
                ? matchingVideo.where((c) => c.id == preferredId).firstOrNull
                : null) ??
            matchingVideo.last;
        if (matchingVideo.length > 1 || activeClip.id != stackId) {
          nextActiveMap = Map<String, String>.unmodifiable(<String, String>{
            ...nextActiveMap,
            stackId: activeClip.id,
          });
        }
        final fallbackIdx =
            selectedCaptureIndex ??
            (nextCapturedRoll.isEmpty
                ? 0
                : prev.selectedCaptureIndex.clamp(
                    0,
                    nextCapturedRoll.length - 1,
                  ));
        return (
          selectedCaptureIndex: fallbackIdx,
          selectedVideoClipId: activeClip.id,
          selectedRollItemId: stackId,
          activeRenderIdByStackId: nextActiveMap,
        );
      }
      final directIdx = nextCapturedRoll.indexWhere(
        (r) => r.id == selectedRollItemId,
      );
      if (directIdx >= 0) {
        final target = nextCapturedRoll[directIdx];
        final stackId = target.effectiveStackId;
        if (selectedRollItemId != stackId) {
          nextActiveMap = Map<String, String>.unmodifiable(<String, String>{
            ...nextActiveMap,
            stackId: target.id,
          });
          return (
            selectedCaptureIndex: directIdx,
            selectedVideoClipId: null,
            selectedRollItemId: stackId,
            activeRenderIdByStackId: nextActiveMap,
          );
        }
      }
      final resolvedIdx = _resolveActiveRenderIndexForStack(
        roll: nextCapturedRoll,
        stackId: selectedRollItemId,
        activeRenderByStack: nextActiveMap,
        fallbackIndex: selectedCaptureIndex ?? prev.selectedCaptureIndex,
      );
      return (
        selectedCaptureIndex: resolvedIdx,
        selectedVideoClipId: null,
        selectedRollItemId: selectedRollItemId,
        activeRenderIdByStackId: nextActiveMap,
      );
    }

    if (selectedVideoClipId != null) {
      final targetClip = nextCapturedVideos
          .where((c) => c.id == selectedVideoClipId)
          .firstOrNull;
      final stackId = targetClip?.effectiveStackId ?? selectedVideoClipId;
      if (targetClip != null &&
          (targetClip.id != stackId ||
              nextCapturedVideos
                      .where((c) => c.effectiveStackId == stackId)
                      .length >
                  1)) {
        nextActiveMap = Map<String, String>.unmodifiable(<String, String>{
          ...nextActiveMap,
          stackId: targetClip.id,
        });
      }
      final fallbackIdx =
          selectedCaptureIndex ??
          (nextCapturedRoll.isEmpty
              ? 0
              : prev.selectedCaptureIndex.clamp(
                  0,
                  nextCapturedRoll.length - 1,
                ));
      return (
        selectedCaptureIndex: fallbackIdx,
        selectedVideoClipId: selectedVideoClipId,
        selectedRollItemId: stackId,
        activeRenderIdByStackId: nextActiveMap,
      );
    }

    if (selectedCaptureIndex != null) {
      if (nextCapturedRoll.isEmpty) {
        return (
          selectedCaptureIndex: 0,
          selectedVideoClipId: clearSelectedVideoClipId ? null : rawVideoId,
          selectedRollItemId: clearSelectedVideoClipId
              ? effectiveInFlightId
              : (rawVideoId ?? effectiveInFlightId),
          activeRenderIdByStackId: nextActiveMap,
        );
      }
      final clamped = selectedCaptureIndex.clamp(
        0,
        nextCapturedRoll.length - 1,
      );
      final target = nextCapturedRoll[clamped];
      final stackId = target.effectiveStackId;
      final stackCount = nextCapturedRoll
          .where((r) => r.effectiveStackId == stackId)
          .length;
      if (stackCount > 1 || nextActiveMap.containsKey(stackId)) {
        nextActiveMap = Map<String, String>.unmodifiable(<String, String>{
          ...nextActiveMap,
          stackId: target.id,
        });
      }
      final effectiveVideo = clearSelectedVideoClipId ? null : rawVideoId;
      return (
        selectedCaptureIndex: clamped,
        selectedVideoClipId: effectiveVideo,
        selectedRollItemId: effectiveVideo ?? stackId,
        activeRenderIdByStackId: nextActiveMap,
      );
    }

    var retainedId = prev.selectedRollItemId;
    if (clearSelectedVideoClipId &&
        prev.selectedVideoClipId != null &&
        (retainedId == prev.selectedVideoClipId ||
            prev.capturedVideoClips.any(
              (c) =>
                  c.id == prev.selectedVideoClipId &&
                  c.effectiveStackId == retainedId,
            ))) {
      retainedId = null;
    }
    if (retainedId != null &&
        (prev.selectedVideoClipId == retainedId ||
            prev.capturedVideoClips.any(
              (c) => c.effectiveStackId == retainedId,
            )) &&
        !nextCapturedVideos.any(
          (c) => c.id == retainedId || c.effectiveStackId == retainedId,
        )) {
      retainedId = null;
    }
    if (retainedId != null &&
        clearInFlightCaptureFrameId &&
        retainedId == prev.inFlightCaptureFrameId &&
        !nextCapturedRoll.any(
          (r) => r.id == retainedId || r.effectiveStackId == retainedId,
        )) {
      retainedId = null;
    }
    final syncedVideoId =
        (rawVideoId != null &&
            nextCapturedVideos.any((c) => c.id == rawVideoId))
        ? rawVideoId
        : null;
    final resolvedIdx = (retainedId != null && syncedVideoId == null)
        ? _resolveActiveRenderIndexForStack(
            roll: nextCapturedRoll,
            stackId: retainedId,
            activeRenderByStack: nextActiveMap,
            fallbackIndex: prev.selectedCaptureIndex,
          )
        : (nextCapturedRoll.isEmpty
              ? 0
              : prev.selectedCaptureIndex.clamp(
                  0,
                  nextCapturedRoll.length - 1,
                ));
    return (
      selectedCaptureIndex: resolvedIdx,
      selectedVideoClipId: syncedVideoId,
      selectedRollItemId: retainedId ?? syncedVideoId,
      activeRenderIdByStackId: nextActiveMap,
    );
  }

  static const double _aeTargetOffsetDeadbandEv = 0.08;
  static const double _aeSensorCeilingFraction = 0.98;
  static const double _aeSensorFloorFraction = 1.02;
  static const double _exposureNanosPerSecond = 1e9;

  /// Computes the unmet portion (in EV) of [hwTargetBiasEv] that hardware AE
  /// could not satisfy because the sensor hit its physical ISO/shutter limit.
  ///
  /// Requires a live metered sample, a finite native [aeExposureTargetOffsetEv]
  /// (iOS `AVCaptureDevice.exposureTargetOffset`), unlocked AE
  /// (`!isExposureLocked`), AND physical sensor saturation (`sensorIsoAtCeiling`
  /// for `+EV`; `sensorIsoAtFloor && sensorShutterAtFloor` for `-EV`):
  /// - Requiring physical sensor bounds even when settled eliminates bright-room
  ///   AE hysteresis flicker (`±0.10–0.25 EV`), pre-slew `+EV` flashes, and
  ///   bright-room tap-to-meter recompose jumps.
  /// - Ignoring user `Max ISO` guardrails avoids slew-then-snap-back strobing
  ///   when iOS transitions bounded AE from `.continuousAutoExposure` to `.custom`.
  /// - Returns `0.0` when [aeExposureTargetOffsetEv] is absent (Android/macOS/
  ///   Web) or within `±_aeTargetOffsetDeadbandEv`.
  static double resolveAutoExposureSaturatedSpillEv({
    required double hwTargetBiasEv,
    required double? aeExposureTargetOffsetEv,
    required bool isExposureLocked,
    required int meteredIso,
    required double meteredShutterS,
    required IsoRange isoRange,
    required ExposureTimeRange exposureTimeRangeNs,
    required bool hasLiveMeteredSample,
  }) {
    if (!hwTargetBiasEv.isFinite ||
        hwTargetBiasEv == 0.0 ||
        isExposureLocked ||
        !hasLiveMeteredSample ||
        aeExposureTargetOffsetEv == null ||
        !aeExposureTargetOffsetEv.isFinite) {
      return 0.0;
    }
    if (hwTargetBiasEv > 0.0) {
      if (aeExposureTargetOffsetEv >= -_aeTargetOffsetDeadbandEv ||
          !isoRange.isSupported) {
        return 0.0;
      }
      final physicalMaxIso = isoRange.effectiveMaxIso;
      if (physicalMaxIso <= 0 ||
          meteredIso < (physicalMaxIso * _aeSensorCeilingFraction).round()) {
        return 0.0;
      }
      return (-aeExposureTargetOffsetEv).clamp(0.0, hwTargetBiasEv);
    }
    if (aeExposureTargetOffsetEv <= _aeTargetOffsetDeadbandEv ||
        !isoRange.isSupported ||
        !exposureTimeRangeNs.isSupported ||
        meteredIso <= 0 ||
        !meteredShutterS.isFinite ||
        meteredShutterS <= 0.0) {
      return 0.0;
    }
    final physicalMinIso = isoRange.effectiveMinIso;
    final minShutterS = exposureTimeRangeNs.minNs / _exposureNanosPerSecond;
    if (physicalMinIso <= 0 ||
        minShutterS <= 0.0 ||
        meteredIso > (physicalMinIso * _aeSensorFloorFraction).round() ||
        meteredShutterS > minShutterS * _aeSensorFloorFraction) {
      return 0.0;
    }
    return -aeExposureTargetOffsetEv.clamp(0.0, -hwTargetBiasEv);
  }

  /// True when live Auto-Exposure is active and the sensor reading is pegged at
  /// its physical ISO ceiling.
  bool get isAutoExposureAtPhysicalIsoCeiling {
    final isoRange = hardwareCapabilities.isoRange;
    if (!isAutoExposure ||
        !isoRange.isSupported ||
        (displayedAutoIso == null && !isAutoExposureIsoBounded)) {
      return false;
    }
    final physicalMaxIso = isoRange.effectiveMaxIso;
    return physicalMaxIso > 0 &&
        activeRecipe.iso >= (physicalMaxIso * _aeSensorCeilingFraction).round();
  }

  /// Single-source-of-truth software exposure spill for [hwTargetBiasEv]
  /// (defaulting to [activeRecipe]'s hardware-clamped bias), optionally
  /// evaluated directly against an incoming [liveFrameTelemetry] sample to
  /// avoid 1-frame telemetry lag during grading.
  double autoExposureSaturatedSpillEv({
    double? hwTargetBiasEv,
    CapturedRgbCameraFrame? liveFrameTelemetry,
  }) {
    if (!isAutoExposure || isAutoExposureBounded) {
      return 0.0;
    }
    final hwEvRange = hardwareCapabilities.exposureCompensationRangeStops;
    final targetBias =
        hwTargetBiasEv ??
        (hwEvRange.isSupported
            ? activeRecipe.exposureCompensation.clamp(
                hwEvRange.minEv,
                hwEvRange.maxEv,
              )
            : 0.0);
    if (targetBias == 0.0) {
      return 0.0;
    }
    final effectiveOffsetEv = liveFrameTelemetry != null
        ? liveFrameTelemetry.aeExposureTargetOffsetEv
        : aeExposureTargetOffsetEv;
    final frameIso = liveFrameTelemetry?.sensorIso;
    final effectiveIso = frameIso ?? activeRecipe.iso;
    final frameExposureNs = liveFrameTelemetry?.sensorExposureTimeNs;
    final effectiveShutterS = frameExposureNs != null
        ? frameExposureNs / _exposureNanosPerSecond
        : shutterSpeedS;
    final hasSample =
        (frameIso != null && frameIso > 0) ||
        displayedAutoIso != null ||
        isAutoExposureIsoBounded;
    return resolveAutoExposureSaturatedSpillEv(
      hwTargetBiasEv: targetBias,
      aeExposureTargetOffsetEv: effectiveOffsetEv,
      isExposureLocked: focusExposureHud.aeAfLocked,
      meteredIso: effectiveIso,
      meteredShutterS: effectiveShutterS,
      isoRange: hardwareCapabilities.isoRange,
      exposureTimeRangeNs: hardwareCapabilities.exposureTimeRangeNs,
      hasLiveMeteredSample: hasSample,
    );
  }

  /// Unified Single-Source-of-Truth Auto-Exposure sensor-limit software spill
  /// combining live `exposureTargetOffset` saturation ([autoExposureSaturatedSpillEv])
  /// and settled native shortfall tracking ([autoExposureShortfallEv]) monotonically
  /// without double-counting, `-0.08 EV` deadband cliffs, 1-frame settle flashes,
  /// guardrail overrides, or `NaN` leaks.
  double effectiveAutoExposureSpillEv({
    double? hwTargetBiasEv,
    CapturedRgbCameraFrame? liveFrameTelemetry,
  }) {
    if (!isAutoExposure ||
        focusExposureHud.aeAfLocked ||
        isAutoExposureBounded) {
      return 0.0;
    }
    final hwEvRange = hardwareCapabilities.exposureCompensationRangeStops;
    final targetBias =
        hwTargetBiasEv ??
        (hwEvRange.isSupported
            ? activeRecipe.exposureCompensation.clamp(
                hwEvRange.minEv,
                hwEvRange.maxEv,
              )
            : 0.0);
    if (!targetBias.isFinite || targetBias == 0.0) {
      return 0.0;
    }
    final saturatedSpillEv = autoExposureSaturatedSpillEv(
      hwTargetBiasEv: targetBias,
      liveFrameTelemetry: liveFrameTelemetry,
    );
    if (targetBias < 0.0) {
      return saturatedSpillEv;
    }
    final rawShortfallEv = liveFrameTelemetry != null
        ? liveFrameTelemetry.sensorExposureShortfallEv
        : autoExposureShortfallEv;
    final shortfallFillEv = rawShortfallEv.isFinite && rawShortfallEv > 0.0
        ? math.min(targetBias, rawShortfallEv)
        : 0.0;
    return math.max(saturatedSpillEv, shortfallFillEv);
  }

  /// Returns [sourceRecipe] (defaulting to [activeRecipe]) adjusted so hardware
  /// and software exposure never double-apply, while spilling unmet AE bias
  /// into software gain whenever the physical sensor hits its ISO/shutter limit.
  FilmRecipe applySoftwareManualExposureFallback([
    FilmRecipe? sourceRecipe,
    CapturedRgbCameraFrame? liveFrameTelemetry,
  ]) {
    final target = sourceRecipe ?? activeRecipe;
    if (feedSourceMode == CameraFeedSourceMode.calibrationBench ||
        filmLabGradesSelectedPhoto) {
      return target;
    }
    if (isAutoExposure) {
      final hwEvRange = hardwareCapabilities.exposureCompensationRangeStops;
      if ((liveCameraStatus is LiveCameraStreaming ||
              hardwareCapabilities.hasCameraHardware) &&
          hwEvRange.isSupported) {
        final hwAppliedEv = target.exposureCompensation.clamp(
          hwEvRange.minEv,
          hwEvRange.maxEv,
        );
        if (hwAppliedEv == 0.0) {
          return target;
        }
        final effectiveSpillEv = effectiveAutoExposureSpillEv(
          hwTargetBiasEv: hwAppliedEv,
          liveFrameTelemetry: liveFrameTelemetry,
        );
        final residualEv =
            (target.exposureCompensation - hwAppliedEv + effectiveSpillEv)
                .clamp(
                  AppConstants.minExposureCompEv,
                  AppConstants.maxExposureCompEv,
                );
        return target.copyWith(exposureCompensation: residualEv);
      }
      return target;
    }
    return SoftwareManualExposureFallback.apply(
      target: target,
      hwHandlesShutter: hardwareCapabilities.exposureTimeRangeNs.isSupported,
      hwHandlesIso: hardwareCapabilities.isoRange.isSupported,
      nativeStockIso: activeStockPreset.isoNative,
      shutterSpeedS: shutterSpeedS,
    );
  }

  /// Convenience getter applying [applySoftwareManualExposureFallback] to [activeRecipe].
  FilmRecipe get effectiveLiveOrCaptureRecipe =>
      applySoftwareManualExposureFallback(activeRecipe);

  /// Live viewfinder preview grading recipe: suppresses burned-in 1.0x black matte bars
  /// when [FramingViewMode.frameLines] is active so `ViewfinderGridPainter` draws brightlines
  /// and outside dimming at the exact `1 / cropFactor` scope/aspect rectangle (`A3`).
  FilmRecipe get effectiveLivePreviewGradingRecipe =>
      effectiveLivePreviewGradingRecipeForFrame(null);

  /// Same as [effectiveLivePreviewGradingRecipe], optionally evaluating
  /// hardware AE saturation spill against [liveFrameTelemetry] (frame `N`)
  /// rather than the previous frame's persisted state (eliminating 1-frame
  /// `+2 EV` double-exposure flashes on AE settle).
  FilmRecipe effectiveLivePreviewGradingRecipeForFrame(
    CapturedRgbCameraFrame? liveFrameTelemetry,
  ) {
    final base = applySoftwareManualExposureFallback(
      activeRecipe,
      liveFrameTelemetry,
    );
    if (framingViewMode == FramingViewMode.frameLines &&
        base.typedFramingMask != FramingAspectRatio.openGate &&
        base.typedFramingMaskMode != FramingMaskOpacity.linesOnly) {
      return base.copyWith(
        framingMaskMode: FramingMaskOpacity.linesOnly.toRust(),
      );
    }
    return base;
  }

  /// Whether switching [FramingViewMode] changes anything on screen right now.
  ///
  /// Crop View and Frame Lines only differ while the view is digitally
  /// cropped (zoomed past the streaming lens) or a matte-style aspect mask is
  /// active; at 1x with the full frame both modes render identically.
  bool get framingViewModeHasVisibleEffect {
    final isDigitallyCropped =
        effectiveViewfinderCropFactor >
        LayoutConstants.unscaledCropFactor +
            LayoutConstants.floatComparisonEpsilon;
    final recipe = activeRecipe;
    final hasMatteAspectMask =
        recipe.typedFramingMask != FramingAspectRatio.openGate &&
        recipe.typedFramingMaskMode != FramingMaskOpacity.linesOnly;
    return isDigitallyCropped || hasMatteAspectMask;
  }

  /// Resolves the physical [PhysicalCamera] currently backing [routeOverride] or [activeLensRoute].
  PhysicalCamera resolveActivePhysicalCamera([LensRoute? routeOverride]) {
    final route = routeOverride ?? activeLensRoute;
    final preferredId =
        route?.physicalCameraId ?? focusExposureHud.activePhysicalCameraId;
    if (preferredId != null) {
      for (final cam in availablePhysicalCameras) {
        if (cam.cameraId == preferredId) {
          return cam;
        }
      }
    }
    return availablePhysicalCameras.firstOrNull ??
        FilmicStudioState.defaultPhysicalCameras.first;
  }

  /// Computes the Rust SSOT physical-sensor [DepthOfFieldZone] (`B8`) for the active camera,
  /// aperture, digital crop factor, and [focusDistanceMOverride] (defaulting to [focusDistanceM]).
  DepthOfFieldZone computeActiveSensorDofZone(
    FilmicBridgeService bridge, {
    double? focusDistanceMOverride,
    LensRoute? routeOverride,
  }) {
    final route = routeOverride ?? activeLensRoute;
    final cam = resolveActivePhysicalCamera(route);
    final crop = (route?.cropFactor ?? LayoutConstants.unscaledCropFactor)
        .clamp(LayoutConstants.unscaledCropFactor, maxHardwareSafeCropFactor);
    final aperture =
        (route != null ? apertureFNumberForStop(route) : null) ??
        cameraApertureFNumbers[cam.cameraId] ??
        activeLensApertureF ??
        AppConstants.defaultBenchApertureFNumber;
    return bridge.calculateDepthOfFieldZoneForSensor(
      focusDistanceM: focusDistanceMOverride ?? focusDistanceM,
      apertureFNumber: aperture,
      focalLengthMm: cam.focalLengthMm,
      sensorWidthMm: cam.sensorWidthMm / crop,
      sensorHeightMm: cam.sensorHeightMm / crop,
    );
  }

  CapturedFrameRecord _buildPreviewCaptureRecord({
    required String frameId,
    required LiveViewfinderFrame live,
    required String timestampIso,
    DateTime? capturedAt,
    bool isDeveloping = false,
  }) {
    return CapturedFrameRecord(
      id: frameId,
      timestampIso: timestampIso,
      captureMode: captureMode,
      stockPreset: activeStockPreset,
      recipeSnapshot: effectiveLiveOrCaptureRecipe,
      baseRecipeSnapshot: isDeveloping ? activeStockPreset.recipe : null,
      developed: DevelopedFrameSummary(
        width: live.width,
        height: live.height,
        previewBmpBytes: live.gradedBmpBytes,
        ungradedBmpBytes: live.ungradedBmpBytes,
        scopes: live.scopes,
        executionBackend: live.executionBackend,
        processingTimeMs: live.processingTimeMs,
        developedSizeBytes: live.gradedBmpBytes.length,
        negativeSizeBytes: null,
      ),
      shutterSpeedS: shutterSpeedS,
      focusDistanceM: focusDistanceM,
      lensFocalMm: effectiveLensFocalMm,
      hasCalibratedFocalLength: hasCalibratedFocalLength,
      lensApertureF: activeLensApertureF,
      cropFactor: effectiveViewfinderCropFactor,
      capturedAt: capturedAt,
      captureOrientation: captureOrientation,
      rollNumber: isDeveloping ? filmRollSession.rollNumber : null,
      rollFrameNumber: isDeveloping ? capturedRoll.length + 1 : null,
      isDeveloping: isDeveloping,
    );
  }

  /// Builds an immediate snapshot record from [inFlightPreviewFrame] or [liveFrame]
  /// for the viewfinder shutter animation before the full capture finishes developing.
  CapturedFrameRecord? buildInFlightSnapshotRecord() {
    final live = inFlightPreviewFrame ?? liveFrame;
    if (live == null) {
      return null;
    }
    final frameId =
        inFlightCaptureFrameId ??
        '$_framePrefix${(capturedRoll.length + 1).toString().padLeft(_frameIdPadWidth, '0')}';
    return _buildPreviewCaptureRecord(
      frameId: frameId,
      live: live,
      timestampIso: frameId,
      capturedAt: inFlightCapturedAt,
    );
  }

  CapturedFrameRecord? get inFlightDevelopingCapture {
    final frameId = inFlightCaptureFrameId;
    final live = inFlightPreviewFrame ?? liveFrame;
    if (frameId == null || live == null) {
      return null;
    }
    if (capturedRoll.any(
      (r) => r.id == frameId || r.effectiveStackId == frameId,
    )) {
      return null;
    }
    return _buildPreviewCaptureRecord(
      frameId: frameId,
      live: live,
      timestampIso:
          '${captureMode.code} · ${activeStockPreset.code} · ISO ${activeRecipe.iso}',
      capturedAt: inFlightCapturedAt ?? _legacyRollEpoch,
      isDeveloping: true,
    );
  }

  static final Expando<List<RollItem>> _unifiedRollItemsCache =
      Expando<List<RollItem>>('unifiedRollItems');

  /// Unified timeline interleaving developing photo, stacked [PhotoRollItem]s, and
  /// [VideoRollItem]s sorted deterministically newest-first by `(capturedAt, id)` (`S61.2`).
  List<RollItem> get unifiedRollItems {
    final cached = _unifiedRollItemsCache[this];
    if (cached != null) {
      return cached;
    }
    final stackItems = groupCapturesIntoStackItems(
      capturedRoll,
      activeRenderIdByStackId: activeRenderIdByStackId,
    );
    final videoStackItems = groupVideoClipsIntoStackItems(
      capturedVideoClips,
      activeRenderIdByStackId: activeRenderIdByStackId,
    );
    final inFlight = inFlightDevelopingCapture;
    if (stackItems.isEmpty && videoStackItems.isEmpty && inFlight == null) {
      _unifiedRollItemsCache[this] = const <RollItem>[];
      return const <RollItem>[];
    }
    final items = <RollItem>[
      if (inFlight != null)
        PhotoRollItem(
          photo: inFlight,
          capturedAt: inFlight.capturedAt ?? _legacyRollEpoch,
        ),
      ...stackItems,
      ...videoStackItems,
    ];
    final result = items.length <= 1
        ? List<RollItem>.unmodifiable(items)
        : List<RollItem>.unmodifiable(items..sort(_compareUnifiedRollItems));
    _unifiedRollItemsCache[this] = result;
    return result;
  }

  /// Exclusive Darkroom selection resolved canonically by [selectedRollItemId]
  /// in [unifiedRollItems] (falling back to `unifiedRollItems.firstOrNull` when
  /// [selectedRollItemId] is null or absent) (`S61.2`).
  RollItem? get selectedRollItem {
    final items = unifiedRollItems;
    if (items.isEmpty) {
      return null;
    }
    final targetId = selectedRollItemId;
    if (targetId != null && targetId.isNotEmpty) {
      for (final item in items) {
        if (_rollItemMatchesId(item, targetId)) {
          return item;
        }
      }
    }
    final legacyVideoId = selectedVideoClipId;
    if (legacyVideoId != null && legacyVideoId.isNotEmpty) {
      for (final item in items) {
        if (item is VideoRollItem && item.id == legacyVideoId) {
          return item;
        }
      }
    }
    if (targetId == null &&
        selectedCaptureIndex > 0 &&
        selectedCaptureIndex < capturedRoll.length) {
      final legacyPhoto = capturedRoll[selectedCaptureIndex];
      for (final item in items) {
        if (item is PhotoRollItem &&
            item.stackId == legacyPhoto.effectiveStackId) {
          return item;
        }
      }
    }
    return items.first;
  }

  /// The [VideoRollItem] explicitly selected in the Darkroom roll (`S7` & `S7b`),
  /// or `null` while a photo stack is selected.
  VideoRollItem? get selectedVideoClip => switch (selectedRollItem) {
    final VideoRollItem clip => clip,
    PhotoRollItem() || null => null,
  };

  /// Active [CapturedFrameRecord] for the selected Darkroom photo stack (falling
  /// back to clamped [capturedRoll] / [inFlightDevelopingCapture] when viewing video).
  CapturedFrameRecord? get selectedCapture {
    if (selectedRollItem case PhotoRollItem(:final photo)) {
      return photo;
    }
    final index = _clampedSelectedCaptureIndex;
    return index == null ? inFlightDevelopingCapture : capturedRoll[index];
  }

  int? get _clampedSelectedCaptureIndex => capturedRoll.isEmpty
      ? null
      : selectedCaptureIndex.clamp(0, capturedRoll.length - 1);
}
