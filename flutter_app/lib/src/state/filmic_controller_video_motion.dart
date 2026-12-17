part of 'filmic_controller.dart';

Uint8List Function() _buildDevelopLogPosterTask({
  required Uint8List sourcePosterBmp,
  required FilmRecipe recipe,
  required HardwareLogSource source,
  required FilmStockId stockId,
}) =>
    () => const FilmicBridgeService().developLogPosterBmp(
          sourcePosterBmp: sourcePosterBmp,
          recipe: recipe,
          source: source,
          stockId: stockId,
        );

List<Uint8List> Function() _buildDevelopLogFrameSequenceTask({
  required List<Uint8List> recordedFrameBmps,
  required int fallbackWidth,
  required int fallbackHeight,
  required FilmRecipe recipe,
  required FilmStockId? stockId,
}) =>
    () {
      final decodedFrames = <Uint16List>[];
      var frameWidth = fallbackWidth;
      var frameHeight = fallbackHeight;
      for (final bmp in recordedFrameBmps) {
        final decoded = decodeBmpTo10BitLogFrame(bmp);
        if (decoded != null) {
          decodedFrames.add(decoded.logFrame10Bit);
          frameWidth = decoded.width;
          frameHeight = decoded.height;
        }
      }
      if (decodedFrames.isEmpty) {
        return const <Uint8List>[];
      }
      // `decodeBmpTo10BitLogFrame` always encodes 24-bit sRGB BMPs into 10-bit
      // ACEScct AP1; decode with the matching transfer curve instead of
      // misinterpreting ACEScct as HLG10/AppleLog.
      final gradedRgbFrames =
          const FilmicBridgeService().developLogClipFramesSync(
        logFrames10Bit: decodedFrames,
        width: frameWidth,
        height: frameHeight,
        recipe: recipe,
        source: HardwareLogSource.filmicLogFromRaw,
        stockId: stockId,
      );
      return <Uint8List>[
        for (final rgb in gradedRgbFrames)
          if (rgb.isNotEmpty)
            encodeRgb8ToBmp(
              rgbBytes: rgb,
              width: frameWidth,
              height: frameHeight,
            ),
      ];
    };

Uint8List Function() _buildSimulatedPosterBmpTask({
  required SyntheticScenePreset scene,
  required int width,
  required int height,
  required FilmRecipe recipe,
  required FilmStockId stockId,
  required double shutterSpeedS,
  required double focusDistanceM,
  required double timeSec,
  required bool recordLog,
}) =>
    () {
      final sim = const FilmicBridgeService().renderSimulatedViewfinderFrame(
        scene: scene,
        width: width,
        height: height,
        recipe: recipe,
        stockId: stockId,
        iso: recipe.iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        timeSec: timeSec,
        useBayerRawPipeline: false,
      );
      return recordLog ? sim.ungradedBmpBytes : sim.gradedBmpBytes;
    };

/// Non-destructive video timeline scrubbing, `◆` keyframe look + motion pinning,
/// trim brackets, playback speed retiming, and Undo/Redo-aware zoom/pan reframe.
extension FilmicStudioControllerVideoMotionX on FilmicStudioController {
  /// True when [clip] has a pinned look keyframe at its active preview frame.
  bool hasVideoGradeKeyframeAtCurrentFrame(VideoRollItem clip) =>
      findPinnedVideoKeyframeIndex(
        clip.gradeKeyframes,
        clip.activePreviewFraction,
      ) >=
      0;

  /// Returns the active [KeyframeEasing] when parked on a pinned `◆` keyframe, or `null`.
  KeyframeEasing? activeVideoGradeKeyframeEasing(VideoRollItem clip) {
    final idx = findPinnedVideoKeyframeIndex(
      clip.gradeKeyframes,
      clip.activePreviewFraction,
    );
    return idx >= 0 ? clip.gradeKeyframes[idx].easing : null;
  }

  /// Updates the [KeyframeEasing] on the pinned `◆` keyframe at the current video playhead.
  void setVideoGradeKeyframeEasingAtCurrentFrame(KeyframeEasing easing) {
    final clip = _currentState.selectedVideoClip;
    if (clip == null) {
      return;
    }
    final nextKeyframes = setPinnedVideoKeyframeEasing(
      keyframes: clip.gradeKeyframes,
      fraction: clip.activePreviewFraction,
      easing: easing,
    );
    if (nextKeyframes == null) {
      return;
    }
    _mutateSelectedVideoClipWithDirtyTracking(
      clip,
      (c) => c.copyWith(gradeKeyframes: nextKeyframes),
    );
    final updated = _currentState.selectedVideoClip;
    if (updated != null && _currentState.filmLabGradesSelectedPhoto) {
      _gradeInteractiveVideoPreview(updated, fromTimelineScrub: true);
    }
  }

  int _currentPreviewTimestampMs(VideoRollItem clip) {
    final totalMs = clip.duration.inMilliseconds;
    return totalMs <= 0
        ? 0
        : (clip.activePreviewFraction * totalMs).round().clamp(0, totalMs);
  }

  /// True when [clip]'s non-destructive cut-in matches the current playhead frame.
  bool isVideoTrimStartAtCurrentFrame(VideoRollItem clip) =>
      (clip.trimStartMs ?? 0) > 0 &&
      (clip.activePreviewFraction - clip.trimStartFraction).abs() <=
          videoTimelineMarkerSnapTolerance;

  /// True when [clip]'s non-destructive cut-out matches the current playhead frame.
  bool isVideoTrimEndAtCurrentFrame(VideoRollItem clip) {
    final totalMs = clip.duration.inMilliseconds;
    return clip.trimEndMs != null &&
        totalMs > 0 &&
        clip.trimEndMs! < totalMs &&
        (clip.activePreviewFraction - clip.trimEndFraction).abs() <=
            videoTimelineMarkerSnapTolerance;
  }

  void _mutateSelectedVideoClipWithDirtyTracking(
    VideoRollItem clip,
    VideoRollItem Function(VideoRollItem current) mutate,
  ) {
    final baseline =
        _videoClipBeforeEdit?.id == clip.id ? _videoClipBeforeEdit! : clip;
    _updateVideoClip(clip.id, (c) {
      final drafted = mutate(c);
      return drafted.copyWith(
        hasUnsavedEdits: _computeVideoHasUnsavedEdits(drafted, baseline),
      );
    });
  }

  /// Toggles non-destructive cut-in at the active video preview frame.
  void toggleVideoTrimStartAtCurrentFrame() {
    final clip = _currentState.selectedVideoClip;
    if (clip == null || clip.duration.inMilliseconds <= minVideoTrimSpanMs) {
      return;
    }
    final nextStart = isVideoTrimStartAtCurrentFrame(clip)
        ? null
        : resolveVideoTrimStartMs(
            requestedStartMs: _currentPreviewTimestampMs(clip),
            totalMs: clip.duration.inMilliseconds,
            trimEndMs: clip.trimEndMs,
          );
    _mutateSelectedVideoClipWithDirtyTracking(
      clip,
      (c) => nextStart == null
          ? c.copyWith(clearTrimStartMs: true)
          : c.copyWith(trimStartMs: nextStart),
    );
  }

  /// Toggles non-destructive cut-out at the active video preview frame.
  void toggleVideoTrimEndAtCurrentFrame() {
    final clip = _currentState.selectedVideoClip;
    if (clip == null || clip.duration.inMilliseconds <= minVideoTrimSpanMs) {
      return;
    }
    final nextEnd = isVideoTrimEndAtCurrentFrame(clip)
        ? null
        : resolveVideoTrimEndMs(
            requestedEndMs: _currentPreviewTimestampMs(clip),
            totalMs: clip.duration.inMilliseconds,
            trimStartMs: clip.trimStartMs,
          );
    _mutateSelectedVideoClipWithDirtyTracking(
      clip,
      (c) => nextEnd == null
          ? c.copyWith(clearTrimEndMs: true)
          : c.copyWith(trimEndMs: nextEnd),
    );
  }

  /// Pins or removes a `◆` look & motion keyframe at the current video playhead.
  void toggleVideoGradeKeyframeAtCurrentFrame() {
    final clip = _currentState.selectedVideoClip;
    if (clip == null) {
      return;
    }
    final nextKeyframes = togglePinnedVideoKeyframe(
      keyframes: clip.gradeKeyframes,
      fraction: clip.activePreviewFraction,
      stockId: _currentState.activeStockId,
      recipe: _currentState.activeRecipe,
      reframe: clip.reframe,
    );
    _mutateSelectedVideoClipWithDirtyTracking(
      clip,
      (c) => c.copyWith(gradeKeyframes: nextKeyframes),
    );
    final updated = _currentState.selectedVideoClip;
    if (updated != null && _currentState.filmLabGradesSelectedPhoto) {
      _gradeInteractiveVideoPreview(updated, fromTimelineScrub: true);
    }
  }

  /// Sets non-destructive cut-in bound directly and seeks the preview frame.
  void setVideoTrimStartMs(int? startMs) {
    final clip = _currentState.selectedVideoClip;
    if (clip == null || clip.duration.inMilliseconds <= minVideoTrimSpanMs) {
      return;
    }
    final nextStart = resolveVideoTrimStartMs(
      requestedStartMs: startMs,
      totalMs: clip.duration.inMilliseconds,
      trimEndMs: clip.trimEndMs,
    );
    _mutateSelectedVideoClipWithDirtyTracking(
      clip,
      (c) => nextStart == null
          ? c.copyWith(clearTrimStartMs: true)
          : c.copyWith(trimStartMs: nextStart),
    );
    seekVideoEditPreviewTimeMs(nextStart ?? 0);
  }

  /// Sets non-destructive cut-out bound directly and seeks the preview frame.
  void setVideoTrimEndMs(int? endMs) {
    final clip = _currentState.selectedVideoClip;
    if (clip == null || clip.duration.inMilliseconds <= minVideoTrimSpanMs) {
      return;
    }
    final totalMs = clip.duration.inMilliseconds;
    final nextEnd = resolveVideoTrimEndMs(
      requestedEndMs: endMs,
      totalMs: totalMs,
      trimStartMs: clip.trimStartMs,
    );
    _mutateSelectedVideoClipWithDirtyTracking(
      clip,
      (c) => nextEnd == null
          ? c.copyWith(clearTrimEndMs: true)
          : c.copyWith(trimEndMs: nextEnd),
    );
    seekVideoEditPreviewTimeMs(nextEnd ?? totalMs);
  }

  /// Updates the active video clip's non-destructive playback speed (`0.25×..4.0×`).
  void setVideoPlaybackSpeed(double speed) {
    final clip = _currentState.selectedVideoClip;
    if (clip == null) {
      return;
    }
    final clean = VideoPlaybackSpeedPreset.sanitize(speed);
    if ((clip.playbackSpeed - clean).abs() <=
        VideoPlaybackSpeedPreset.identityEpsilon) {
      return;
    }
    _mutateSelectedVideoClipWithDirtyTracking(
      clip,
      (c) => c.copyWith(playbackSpeed: clean),
    );
  }

  /// Marks the start or end of an interactive video pinch/pan/zoom gesture so
  /// continuous frame updates coalesce into a single Undo/Redo history step.
  void setVideoReframeGestureActive(bool active) {
    final cache = _videoStudioCache;
    if (active) {
      cache.activeReframeGestureToken += 1;
    } else {
      cache
        ..activeReframeGestureToken = 0
        ..recordedGestureToken = null;
    }
  }

  /// Updates the active video clip's non-destructive crop & pan reframe, syncs
  /// any pinned `◆` keyframe at the playhead in-place, and records Undo/Redo.
  void setVideoReframe({
    double? cropZoom,
    double? panX,
    double? panY,
  }) {
    final clip = _currentState.selectedVideoClip;
    if (clip == null) {
      return;
    }
    final prevReframe = clip.reframe;
    final prevKeyframes =
        List<VideoGradeKeyframe>.unmodifiable(clip.gradeKeyframes);
    final next = VideoFrameReframe(
      cropZoom: cropZoom ?? clip.cropZoom,
      panX: panX ?? clip.panX,
      panY: panY ?? clip.panY,
    ).sanitized;
    final resolved = next.isIdentity ? VideoFrameReframe.identity : next;
    final updatedKeyframes = syncPinnedVideoKeyframeReframe(
      keyframes: clip.gradeKeyframes,
      fraction: clip.activePreviewFraction,
      reframe: resolved,
    );
    if (prevReframe.approximatelyEquals(resolved) && updatedKeyframes == null) {
      return;
    }
    final nextKeyframesList = updatedKeyframes ?? clip.gradeKeyframes;
    final nextHistory = _currentState.filmLabGradesSelectedPhoto
        ? _prepareVideoReframeHistory(
            prevReframe: prevReframe,
            prevKeyframes: prevKeyframes,
            nextReframe: resolved,
            nextKeyframes: List<VideoGradeKeyframe>.unmodifiable(
              nextKeyframesList,
            ),
          )
        : null;
    final baseline =
        _videoClipBeforeEdit?.id == clip.id ? _videoClipBeforeEdit! : clip;
    final clips = <VideoRollItem>[
      for (final candidate in _currentState.capturedVideoClips)
        if (candidate.id == clip.id)
          () {
            final drafted = candidate.copyWith(
              cropZoom: resolved.cropZoom,
              panX: resolved.panX,
              panY: resolved.panY,
              gradeKeyframes: updatedKeyframes,
            );
            return drafted.copyWith(
              hasUnsavedEdits: _computeVideoHasUnsavedEdits(drafted, baseline),
            );
          }()
        else
          candidate,
    ];
    _setState(
      _currentState.copyWith(
        capturedVideoClips: clips,
        editHistory: nextHistory,
      ),
    );
  }

  EditHistoryState? _prepareVideoReframeHistory({
    required VideoFrameReframe prevReframe,
    required List<VideoGradeKeyframe> prevKeyframes,
    required VideoFrameReframe nextReframe,
    required List<VideoGradeKeyframe> nextKeyframes,
  }) {
    final cache = _videoStudioCache;
    final afterSnap = _VideoReframeHistorySnapshot(
      reframe: nextReframe,
      keyframes: nextKeyframes,
    );
    final token = cache.activeReframeGestureToken;
    if (token > 0 && cache.recordedGestureToken == token) {
      final curEntry = _currentState.editHistory.currentEntry;
      if (curEntry != null) {
        cache.reframeByHistoryEntry[curEntry] = afterSnap;
      }
      return null;
    }
    final beforeHistory = _currentState.editHistory.entries.isEmpty
        ? EditHistoryState.seeded(
            recipe: _currentState.activeRecipe,
            stockId: _currentState.activeStockId,
            pushPullStop: _currentState.activePushPullStop,
            cropFactor: LayoutConstants.unscaledCropFactor,
            stockName: _stockNameForId(
              _currentState.activeStockId,
              _currentState.filmStockCatalog,
            ),
          )
        : _currentState.editHistory;
    final prevEntry = beforeHistory.currentEntry;
    if (prevEntry != null) {
      cache.reframeByHistoryEntry[prevEntry] = _VideoReframeHistorySnapshot(
        reframe: prevReframe,
        keyframes: prevKeyframes,
      );
    }
    final pushed = beforeHistory.push(
      recipe: _currentState.activeRecipe,
      stockId: _currentState.activeStockId,
      pushPullStop: _currentState.activePushPullStop,
      cropFactor: LayoutConstants.unscaledCropFactor,
      label: FilmicFilmLabStrings.videoReframeHistoryLabel,
    );
    final nextEntry = pushed.currentEntry;
    if (nextEntry != null) {
      cache.reframeByHistoryEntry[nextEntry] = afterSnap;
    }
    cache
      ..lastHistoryIndex = pushed.currentIndex
      ..recordedGestureToken = token > 0 ? token : null;
    return pushed;
  }

  /// Steps the Film Lab video playhead by [deltaFrames] single frames or stops.
  void stepVideoEditSingleFrame(int deltaFrames) {
    final clip = _currentState.selectedVideoClip;
    if (deltaFrames == 0 || clip == null) {
      return;
    }
    if (!clip.supportsExactFrameTimecode) {
      selectVideoEditPreviewFrame(clip.selectedPreviewFrameIndex + deltaFrames);
      return;
    }
    final totalMs = clip.duration.inMilliseconds;
    seekVideoEditPreviewTimeMs(
      (_currentPreviewTimestampMs(clip) + deltaFrames * clip.singleFrameStepMs)
          .clamp(0, totalMs),
      exactFrame: true,
    );
  }

  void _applyVideoTimelineScrub({
    required VideoRollItem clip,
    required VideoRollItem originalClip,
    required int frameIndex,
    required int? exactTimeMs,
    required double fraction,
    bool exactFrame = false,
  }) {
    final eval = clip.gradeKeyframes.isNotEmpty
        ? evaluateVideoGradeTimeline(clip.gradeKeyframes, fraction)
        : null;
    final nextReframe = eval?.reframe ?? clip.reframe;
    final updatedClip = clip.copyWith(
      selectedPreviewFrameIndex: frameIndex,
      selectedPreviewTimeMs: exactTimeMs,
      clearSelectedPreviewTimeMs: exactTimeMs == null,
      cropZoom: nextReframe.cropZoom,
      panX: nextReframe.panX,
      panY: nextReframe.panY,
    );
    var found = false;
    final nextClips = <VideoRollItem>[
      for (final existing in _currentState.capturedVideoClips)
        if (existing.id == clip.id)
          () {
            found = true;
            return updatedClip;
          }()
        else
          existing,
    ];
    if (!found) {
      return;
    }
    final interpolateGrade =
        updatedClip.gradeKeyframes.length >= 2 && eval != null;
    FilmStockId? nextStockId;
    FilmRecipe? nextRecipe;
    ToneCurveSamples? nextToneCurves;
    if (interpolateGrade) {
      final nextStock = eval.stockId != null
          ? _bridge.presetForStock(eval.stockId!)
          : _currentState.activeStockPreset;
      nextStockId = nextStock.id;
      nextRecipe = eval.recipe;
      final needImmediateCurves = _captureWorker.runsSynchronouslyInTests ||
          _currentState.activeFilmLabSection == FilmLabSection.toneCurves;
      nextToneCurves = needImmediateCurves
          ? _bridge.evaluateToneCurves(eval.recipe)
          : _currentState.toneCurveSamples;
    }
    final syncedEditDoc = nextRecipe != null
        ? _resolveUpdatedEditDocument(nextRecipe)
        : (document: null, clear: false);
    _setState(
      _currentState.copyWith(
        capturedVideoClips: nextClips,
        activeStockId: nextStockId,
        activeRecipe: nextRecipe,
        activeEditDocument: syncedEditDoc.document,
        clearActiveEditDocument: syncedEditDoc.clear,
        toneCurveSamples: nextToneCurves,
      ),
    );
    if (!_currentState.filmLabGradesSelectedPhoto) {
      return;
    }
    final canDecodeExact = exactTimeMs != null &&
        _cameraService.supportsVideoDevelop &&
        originalClip.fileStatus == VideoClipFileStatus.recorded &&
        originalClip.videoFilePath.trim().isNotEmpty;
    final frameStopChanged =
        frameIndex != clip.selectedPreviewFrameIndex || interpolateGrade;
    if (!canDecodeExact ||
        frameStopChanged ||
        _captureWorker.runsSynchronouslyInTests) {
      _gradeInteractiveVideoPreview(updatedClip, fromTimelineScrub: true);
    }
    if (canDecodeExact) {
      _enqueueCoalescedExactFrameDecode(
        clipId: clip.id,
        videoPath: originalClip.videoFilePath,
        timeMs: exactTimeMs,
        exactFrame: exactFrame,
      );
    }
  }

  /// Seeks the Film Lab video playhead to normalized [fraction] (`[0.0, 1.0]`),
  /// evaluating live smoothstep recipe (including perspective) and reframe motion.
  void scrubVideoPreviewFraction(double fraction) {
    final clip = _currentState.selectedVideoClip;
    if (clip == null) {
      return;
    }
    final clampedFrac = fraction.isFinite ? fraction.clamp(0.0, 1.0) : 0.0;
    final originalClip =
        _videoClipBeforeEdit?.id == clip.id ? _videoClipBeforeEdit! : clip;
    final totalMs = originalClip.duration.inMilliseconds;
    if (totalMs > 0) {
      seekVideoEditPreviewTimeMs((clampedFrac * totalMs).round());
      return;
    }
    final stopCount = originalClip.effectiveTimelineStopCount;
    final idx = stopCount > 1
        ? (clampedFrac * (stopCount - 1)).round().clamp(0, stopCount - 1)
        : 0;
    _applyVideoTimelineScrub(
      clip: clip,
      originalClip: originalClip,
      frameIndex: idx,
      exactTimeMs: null,
      fraction: clampedFrac,
    );
  }

  /// Seeks the Film Lab video playhead to millisecond [timeMs] with live keyframe interpolation.
  void seekVideoEditPreviewTimeMs(int timeMs, {bool exactFrame = false}) {
    final clip = _currentState.selectedVideoClip;
    if (clip == null) {
      return;
    }
    final originalClip =
        _videoClipBeforeEdit?.id == clip.id ? _videoClipBeforeEdit! : clip;
    final totalMs = originalClip.duration.inMilliseconds;
    if (totalMs <= 0) {
      return;
    }
    final clampedMs = timeMs.clamp(0, totalMs);
    final frac = (clampedMs / totalMs).clamp(0.0, 1.0);
    final stopCount = originalClip.effectiveTimelineStopCount;
    final nearestIdx = stopCount > 1
        ? (frac * (stopCount - 1)).round().clamp(0, stopCount - 1)
        : 0;
    _applyVideoTimelineScrub(
      clip: clip,
      originalClip: originalClip,
      frameIndex: nearestIdx,
      exactTimeMs: clampedMs,
      fraction: frac,
      exactFrame: exactFrame,
    );
  }

  void _enqueueCoalescedExactFrameDecode({
    required String clipId,
    required String videoPath,
    required int timeMs,
    required bool exactFrame,
  }) {
    final cache = _videoStudioCache;
    cache.exactFrameSettleTimer?.cancel();
    cache.exactFrameSettleTimer = null;
    if (cache.exactFrameClipId == clipId &&
        cache.exactFrameTimeMs == timeMs &&
        cache.exactFrameBmp != null &&
        (!exactFrame || cache.exactFrameIsAccurate)) {
      return;
    }
    cache.pendingExactFrameRequest = (
      clipId: clipId,
      videoPath: videoPath,
      timeMs: timeMs,
      exactFrame: exactFrame,
    );
    if (!cache.exactFrameInFlight) {
      _drainPendingExactFrameDecode();
    }
    if (!exactFrame && !_captureWorker.runsSynchronouslyInTests) {
      cache.exactFrameSettleTimer = Timer(_videoScrubExactSettleDelay, () {
        if (_session == null || !_currentState.filmLabGradesSelectedPhoto) {
          return;
        }
        final active = _currentState.selectedVideoClip;
        if (active != null &&
            active.id == clipId &&
            active.selectedPreviewTimeMs == timeMs) {
          _enqueueCoalescedExactFrameDecode(
            clipId: clipId,
            videoPath: videoPath,
            timeMs: timeMs,
            exactFrame: true,
          );
        }
      });
    }
  }

  void _drainPendingExactFrameDecode() {
    final cache = _videoStudioCache;
    final req = cache.pendingExactFrameRequest;
    if (req == null || _session == null) {
      cache.exactFrameInFlight = false;
      return;
    }
    cache
      ..pendingExactFrameRequest = null
      ..exactFrameInFlight = true;
    final maxEdge =
        req.exactFrame ? _videoScrubSettleMaxEdgePx : _videoScrubDragMaxEdgePx;
    unawaited(
      _cameraService
          .extractVideoFrameAtMs(
        videoPath: req.videoPath,
        timeMs: req.timeMs,
        maxEdge: maxEdge,
        exactFrame: req.exactFrame,
      )
          .then<void>((frameBmp) {
        if (frameBmp == null || frameBmp.isEmpty || _session == null) {
          return;
        }
        cache
          ..exactFrameClipId = req.clipId
          ..exactFrameTimeMs = req.timeMs
          ..exactFrameIsAccurate = req.exactFrame
          ..exactFrameBmp = frameBmp;
        final active = _currentState.selectedVideoClip;
        final activeBaseline = _videoClipBeforeEdit?.id == req.clipId
            ? _videoClipBeforeEdit!
            : active;
        final activeTimeMs = active != null
            ? _resolvedVideoPreviewTimeMs(active, activeBaseline ?? active)
            : null;
        if (_currentState.filmLabGradesSelectedPhoto &&
            active != null &&
            active.id == req.clipId &&
            activeTimeMs == req.timeMs &&
            cache.pendingExactFrameRequest == null) {
          _gradeInteractiveVideoPreview(
            active,
            fromTimelineScrub: !req.exactFrame,
          );
        }
      }).catchError((Object err) {
        debugPrint(
          'FilmicStudioController: exact video scrub frame decode failed: $err',
        );
      }).whenComplete(() {
        if (cache.pendingExactFrameRequest != null && _session != null) {
          _drainPendingExactFrameDecode();
        } else {
          cache.exactFrameInFlight = false;
        }
      }),
    );
  }

  /// Selects frame [index] during Film Lab video grading with live keyframe interpolation.
  void selectVideoEditPreviewFrame(int index) {
    final clip = _currentState.selectedVideoClip;
    if (clip == null) {
      return;
    }
    final originalClip =
        _videoClipBeforeEdit?.id == clip.id ? _videoClipBeforeEdit! : clip;
    final stopCount = originalClip.effectiveTimelineStopCount;
    final clamped = stopCount > 0 ? index.clamp(0, stopCount - 1) : 0;
    _applyVideoTimelineScrub(
      clip: clip,
      originalClip: originalClip,
      frameIndex: clamped,
      exactTimeMs: null,
      fraction: originalClip.timelineFractionForIndex(clamped),
    );
  }

  /// Propagates a clip-wide base stock switch across uniform-stock [keyframes],
  /// returning `null` when setting up a crossfade keyframe on an unpinned frame
  /// or when existing keyframes already use distinct stocks.
  List<VideoGradeKeyframe>? _tryPropagateStockToVideoKeyframes({
    required VideoRollItem clip,
    required List<VideoGradeKeyframe> keyframes,
    required double currentFraction,
    required FilmStockId? prevStockId,
    required FilmStockId activeStock,
    required EditHistoryState history,
    required EditHistoryEntry? currentEntry,
    required VideoFrameReframe? nextReframe,
    required _VideoStudioSessionCache cache,
  }) {
    if (prevStockId == null ||
        activeStock == prevStockId ||
        keyframes.isEmpty ||
        !FilmicBridgeService.isInitialized) {
      return null;
    }
    final onPinnedKeyframe =
        findPinnedVideoKeyframeIndex(keyframes, currentFraction) >= 0;
    if (keyframes.length == 1 && !onPinnedKeyframe) {
      return null;
    }
    if (!keyframes.every((kf) => kf.stockId == prevStockId)) {
      return null;
    }
    if (history.currentIndex > 0) {
      cache.reframeByHistoryEntry[history.entries[history.currentIndex - 1]] ??=
          _VideoReframeHistorySnapshot(
        reframe: clip.reframe,
        keyframes: keyframes,
      );
    }
    final mods = _currentState.modifiersBypassed
        ? const <FrbRecipeModifier>[]
        : (_currentState.activeEditDocument?.modifiers ??
            const <FrbRecipeModifier>[]);
    final propagated = _bridge.applyClipLayerChangeToKeyframes(
      keyframes: keyframes,
      newStockRecipe: _currentState.activeStockPreset.recipe,
      modifiersToApply: mods,
    );
    if (currentEntry != null) {
      cache.reframeByHistoryEntry[currentEntry] = _VideoReframeHistorySnapshot(
        reframe: nextReframe ?? clip.reframe,
        keyframes: propagated,
      );
    }
    return propagated;
  }

  /// Cancels any pending video preview LOD or exact-frame settle timers when
  /// the Film Lab workspace is disposed.
  void cancelPendingVideoPreviewTimers() {
    final cache = _videoStudioCacheByController[this];
    if (cache == null) {
      return;
    }
    cache.exactFrameSettleTimer?.cancel();
    cache.exactFrameSettleTimer = null;
    cache.timelineLodSettleTimer?.cancel();
    cache.timelineLodSettleTimer = null;
  }

  /// Auto-pins a single coalesced [VideoGradeKeyframe] when editing a clip
  /// with `2+` keyframes while parked mid-interval (`!onPinnedKeyframe`).
  List<VideoGradeKeyframe>? _tryAutoPinMidIntervalVideoKeyframe({
    required VideoRollItem clip,
    required List<VideoGradeKeyframe> sourceKeyframes,
    required double currentFraction,
    required EditHistoryState history,
    required EditHistoryEntry? currentEntry,
    required _VideoStudioSessionCache cache,
  }) {
    if (sourceKeyframes.length < 2 ||
        findPinnedVideoKeyframeIndex(sourceKeyframes, currentFraction) >= 0) {
      return null;
    }
    final eval = evaluateVideoGradeTimeline(sourceKeyframes, currentFraction);
    if (eval == null) {
      return null;
    }
    final expectedStock = eval.stockId ?? clip.stockId;
    final lookChanged = _currentState.activeStockId != expectedStock ||
        !areFilmRecipesValueEqual(_currentState.activeRecipe, eval.recipe);
    if (!lookChanged) {
      return null;
    }
    final rf = clip.reframe.sanitized;
    final clampedFraction =
        currentFraction.isFinite ? currentFraction.clamp(0.0, 1.0) : 0.0;
    final pinned = List<VideoGradeKeyframe>.of(sourceKeyframes)
      ..add(
        VideoGradeKeyframe(
          timeFraction: clampedFraction,
          stockId: _currentState.activeStockId,
          recipe: _currentState.activeRecipe,
          cropZoom: rf.cropZoom,
          panX: rf.panX,
          panY: rf.panY,
        ),
      )
      ..sort((a, b) => a.clampedFraction.compareTo(b.clampedFraction));
    if (history.currentIndex > 0) {
      final prevEntry = history.entries[history.currentIndex - 1];
      cache.reframeByHistoryEntry[prevEntry] ??= _VideoReframeHistorySnapshot(
        reframe: rf,
        keyframes: sourceKeyframes,
      );
    }
    if (currentEntry != null) {
      cache.reframeByHistoryEntry[currentEntry] = _VideoReframeHistorySnapshot(
        reframe: rf,
        keyframes: pinned,
      );
    }
    return pinned;
  }

  void _syncVideoInteractiveLodRelease({
    required bool isActivelyEditing,
    required bool fromTimelineScrub,
  }) {
    final cache = _videoStudioCache;
    cache.timelineLodSettleTimer?.cancel();
    cache.timelineLodSettleTimer = null;
    if (isActivelyEditing) {
      _armInteractiveLodReleaseRefresh();
      return;
    }
    if (!fromTimelineScrub) {
      return;
    }
    cache.timelineLodSettleTimer = Timer(_videoScrubExactSettleDelay, () {
      cache.timelineLodSettleTimer = null;
      if (_session == null ||
          !_currentState.filmLabGradesSelectedPhoto ||
          isFilmLabActivelyEditingNotifier.value) {
        return;
      }
      _scheduleInteractivePhotoPreviewGrade();
    });
  }

  /// Advances [FilmRecipe.time] using Rust SSOT [FilmicBridgeVideoX.nextVideoGrainSeed]
  /// so colorists see organic per-frame temporal grain evolution while grading video.
  void stepVideoMotionGrainSeed() {
    final stepIndex = ++_videoStudioCache.motionGrainStepCounter;
    final currentRecipe = _currentState.activeRecipe;
    final baseSeed =
        (currentRecipe.time * _motionGrainBaseSeedScale).round().abs() + 1;
    final nextTime = _bridge.nextVideoGrainSeed(
      baseSeed: baseSeed,
      frameIndex: stepIndex,
    );
    updateRecipe(currentRecipe.copyWith(time: nextTime));
  }
}
