part of 'filmic_controller.dart';

const double _motionGrainBaseSeedScale = 1000.0;

final Expando<_VideoStudioSessionCache> _videoStudioCacheByController =
    Expando<_VideoStudioSessionCache>('videoStudioSessionCache');

final class _VideoReframeHistorySnapshot {
  const _VideoReframeHistorySnapshot({
    required this.reframe,
    required this.keyframes,
  });

  final VideoFrameReframe reframe;
  final List<VideoGradeKeyframe> keyframes;
}

const int _minInteractiveVideoFrameLongEdgePx = 640;
const int _videoScrubDragMaxEdgePx = 720;
const int _videoScrubSettleMaxEdgePx = 1080;
const Duration _videoScrubExactSettleDelay = Duration(milliseconds: 120);
const int _bmpHeaderMinBytes = 26;
const int _bmpMagicByteB = 0x42;
const int _bmpMagicByteM = 0x4D;
const int _bmpHeaderWidthOffset = 18;
const int _bmpHeaderHeightOffset = 22;

int _readBmpLongEdgePx(Uint8List bytes) {
  if (bytes.length < _bmpHeaderMinBytes ||
      bytes[0] != _bmpMagicByteB ||
      bytes[1] != _bmpMagicByteM) {
    return 0;
  }
  final header = ByteData.sublistView(bytes, 0, _bmpHeaderMinBytes);
  final width = header.getInt32(_bmpHeaderWidthOffset, Endian.little).abs();
  final height = header.getInt32(_bmpHeaderHeightOffset, Endian.little).abs();
  return width >= height ? width : height;
}

int _resolvedVideoPreviewTimeMs(
  VideoRollItem clip,
  VideoRollItem baselineClip,
) {
  final explicit = clip.selectedPreviewTimeMs;
  if (explicit != null) {
    return explicit;
  }
  final totalMs = baselineClip.duration.inMilliseconds;
  if (totalMs <= 0) {
    return 0;
  }
  return (clip.activePreviewFraction * totalMs).round().clamp(0, totalMs);
}

typedef _ExactVideoScrubRequest = ({
  String clipId,
  String videoPath,
  int timeMs,
  bool exactFrame,
});

final class _VideoStudioSessionCache {
  final Map<(String, int), Uint8List> neutralLogBaselines =
      <(String, int), Uint8List>{};
  final Map<String, Future<void>> inFlightVideoScopeHydrations =
      <String, Future<void>>{};
  final Map<String, Future<void>> inFlightScrubFrameHydrations =
      <String, Future<void>>{};
  final Expando<_VideoReframeHistorySnapshot> reframeByHistoryEntry =
      Expando<_VideoReframeHistorySnapshot>('videoReframeHistory');
  String? exactFrameClipId;
  int? exactFrameTimeMs;
  bool exactFrameIsAccurate = false;
  Uint8List? exactFrameBmp;
  bool exactFrameInFlight = false;
  _ExactVideoScrubRequest? pendingExactFrameRequest;
  Timer? exactFrameSettleTimer;
  Timer? timelineLodSettleTimer;
  int motionGrainStepCounter = 0;
  int lastHistoryIndex = -1;
  int activeReframeGestureToken = 0;
  int? recordedGestureToken;
  String? lastSyncedClipId;
  FilmStockId? lastSyncedClipStockId;
  (String, int, int?)? lastUploadedLogFrameKey;
  bool skipNextPinnedKeyframeWriteback = false;

  void clearEditBaselines() {
    neutralLogBaselines.clear();
    exactFrameSettleTimer?.cancel();
    exactFrameSettleTimer = null;
    timelineLodSettleTimer?.cancel();
    timelineLodSettleTimer = null;
    exactFrameClipId = null;
    exactFrameTimeMs = null;
    exactFrameIsAccurate = false;
    exactFrameBmp = null;
    pendingExactFrameRequest = null;
    lastHistoryIndex = -1;
    recordedGestureToken = null;
    lastSyncedClipId = null;
    lastSyncedClipStockId = null;
    lastUploadedLogFrameKey = null;
    skipNextPinnedKeyframeWriteback = false;
  }
}

/// Unified 10-bit Log & SDR video studio grading, scope hydration, frame
/// scrubbing, temporal motion grain stepping, camera-look transfer, and
/// 1-tap Video -> Still extraction (`S60.2c`).
extension FilmicStudioControllerVideoStudioX on FilmicStudioController {
  _VideoStudioSessionCache get _videoStudioCache =>
      _videoStudioCacheByController[this] ??= _VideoStudioSessionCache();

  void _clearVideoEditBaselineCache() {
    _videoStudioCacheByController[this]?.clearEditBaselines();
  }

  /// Seeds [clips] into [FilmicStudioState.capturedVideoClips] for deterministic
  /// widget & controller integration tests.
  @visibleForTesting
  void seedVideoRollItemsForTest(
    List<VideoRollItem> clips, {
    String? selectedClipId,
  }) {
    _runWithImplicitRedevelopSuppressed(() {
      _setState(
        _currentState.copyWith(
          capturedVideoClips: List<VideoRollItem>.unmodifiable(clips),
          selectedVideoClipId: selectedClipId ?? clips.firstOrNull?.id,
        ),
      );
    });
  }

  void _applyHydratedVideoClipScopes(String clipId, FrameScopes scopes) {
    if (_session == null) {
      return;
    }
    final beforeEdit = _videoClipBeforeEdit;
    if (beforeEdit != null &&
        beforeEdit.id == clipId &&
        (beforeEdit.scopes == null ||
            !FilmicStudioController.hasHydratedScopes(beforeEdit.scopes!))) {
      _videoClipBeforeEdit = beforeEdit.copyWith(scopes: scopes);
    }
    final current = _currentState;
    final activeIdx = current.capturedVideoClips.indexWhere(
      (c) => c.id == clipId,
    );
    if (activeIdx >= 0) {
      final clip = current.capturedVideoClips[activeIdx];
      if (clip.scopes == null ||
          !FilmicStudioController.hasHydratedScopes(clip.scopes!)) {
        final nextClips = List<VideoRollItem>.of(current.capturedVideoClips)
          ..[activeIdx] = clip.copyWith(scopes: scopes);
        _runWithImplicitRedevelopSuppressed(() {
          _setState(current.copyWith(capturedVideoClips: nextClips));
        });
      }
      return;
    }
    final trashedIdx = current.trashedVideoClips.indexWhere(
      (c) => c.id == clipId,
    );
    if (trashedIdx >= 0) {
      final clip = current.trashedVideoClips[trashedIdx];
      if (clip.scopes == null ||
          !FilmicStudioController.hasHydratedScopes(clip.scopes!)) {
        final nextTrashed = List<VideoRollItem>.of(current.trashedVideoClips)
          ..[trashedIdx] = clip.copyWith(scopes: scopes);
        _runWithImplicitRedevelopSuppressed(() {
          _setState(current.copyWith(trashedVideoClips: nextTrashed));
        });
      }
    }
  }

  /// Hydrates [VideoRollItem.scopes] via Rust SSOT
  /// [FilmicBridgeVideoX.computeScopesFromBmpBytes] when missing or unhydrated.
  Future<void> ensureVideoClipScopesHydrated(String clipId) {
    final current = _currentStateOrNull;
    if (current == null) {
      return SynchronousFuture<void>(null);
    }
    VideoRollItem? clip;
    for (final c in current.capturedVideoClips) {
      if (c.id == clipId) {
        clip = c;
        break;
      }
    }
    if (clip == null) {
      for (final c in current.trashedVideoClips) {
        if (c.id == clipId) {
          clip = c;
          break;
        }
      }
    }
    if (clip == null || clip.posterBmpBytes.isEmpty) {
      return SynchronousFuture<void>(null);
    }
    if (clip.scopes != null &&
        FilmicStudioController.hasHydratedScopes(clip.scopes!)) {
      return SynchronousFuture<void>(null);
    }
    final cache = _videoStudioCache;
    final inFlight = cache.inFlightVideoScopeHydrations[clipId];
    if (inFlight != null) {
      return inFlight;
    }
    final posterBytes = clip.posterBmpBytes;
    final awbAlgo = current.awbAlgorithm;
    final future = _captureWorker
        .computePreviewScopes(encodedBytes: posterBytes, awbAlgorithm: awbAlgo)
        .then<void>((scopes) {
          if (scopes == null || _session == null) {
            return null;
          }
          return FilmicStudioControllerRollHydrationX._deliverPostFrameIfPersistentCallbacks(
            () => _applyHydratedVideoClipScopes(clipId, scopes),
          );
        })
        .whenComplete(() {
          cache.inFlightVideoScopeHydrations.remove(clipId);
        });
    cache.inFlightVideoScopeHydrations[clipId] = future;
    return future;
  }

  /// Renders a display-neutral baseline preview BMP from [clip]'s preserved
  /// 10-bit Log source off the UI thread so Darkroom `Compare Original (Log)`
  /// and press-and-hold work smoothly without blocking playback or UI.
  Future<Uint8List> loadUngradedVideoLogPreview(String clipId) {
    final current = _currentStateOrNull;
    if (current == null) {
      return SynchronousFuture<Uint8List>(Uint8List(0));
    }
    final clip = current.capturedVideoClips
        .where((c) => c.id == clipId)
        .firstOrNull;
    if (clip == null || !clip.is10BitLog) {
      return SynchronousFuture<Uint8List>(Uint8List(0));
    }
    final existing = clip.ungradedPosterBmpBytes;
    if (existing != null && existing.isNotEmpty) {
      return SynchronousFuture<Uint8List>(existing);
    }
    final frameIdx = clip.recordedFrameBmps.isNotEmpty
        ? clip.selectedPreviewFrameIndex.clamp(
            0,
            clip.recordedFrameBmps.length - 1,
          )
        : 0;
    final cacheKey = (clip.effectiveStackId, frameIdx);
    final cached = _videoStudioCache.neutralLogBaselines[cacheKey];
    if (cached != null && cached.isNotEmpty) {
      return SynchronousFuture<Uint8List>(cached);
    }
    final sourceBmp = _resolveInteractiveVideoSourceFrame(clip, frameIdx);
    if (sourceBmp.isEmpty) {
      return SynchronousFuture<Uint8List>(Uint8List(0));
    }
    final effectiveSource = _resolveEffectiveLogSource(
      clip.logSource,
      clip.logSourceLabel,
    );
    final neutralRecipe = _bridge.presetForStock(FilmStockId.standard).recipe;
    return _captureWorker
        .developLogVideoPreview(
          sourcePosterBmp: sourceBmp,
          recipe: neutralRecipe,
          source: effectiveSource,
          stockId: FilmStockId.standard,
          awbAlgorithm: current.awbAlgorithm,
          includeNeutralBaseline: false,
        )
        .then((out) {
          if (out.gradedBmpBytes.isNotEmpty) {
            _videoStudioCache.neutralLogBaselines[cacheKey] =
                out.gradedBmpBytes;
          }
          return out.gradedBmpBytes;
        });
  }

  /// Resolves the best ungraded source frame for interactive Film Lab grading of
  /// [originalClip] at [frameIdx], preferring preserved raw Log poster/frames so
  /// repeated edits never re-grade an already-graded poster, and bypassing tiny
  /// live scope thumbnails (`< _minInteractiveVideoFrameLongEdgePx`) when a
  /// sharper ungraded clip poster is available (e.g. during background render).
  static Uint8List _resolveInteractiveVideoSourceFrame(
    VideoRollItem originalClip,
    int frameIdx,
  ) {
    final frames = originalClip.recordedFrameBmps;
    final rawLogPoster = originalClip.rawLogPosterBmpBytes;
    final ungradedPoster = originalClip.is10BitLog
        ? (rawLogPoster != null && rawLogPoster.isNotEmpty
              ? rawLogPoster
              : Uint8List(0))
        : (originalClip.developedVideoPath == null
              ? originalClip.posterBmpBytes
              : Uint8List(0));
    if (frames.isNotEmpty) {
      final clampedIdx = frameIdx.clamp(0, frames.length - 1);
      final frame = frames[clampedIdx];
      final frameEdge = _readBmpLongEdgePx(frame);
      if (clampedIdx == 0 &&
          frameEdge > 0 &&
          frameEdge < _minInteractiveVideoFrameLongEdgePx &&
          _readBmpLongEdgePx(ungradedPoster) > frameEdge) {
        return ungradedPoster;
      }
      return frame;
    }
    if (originalClip.is10BitLog &&
        rawLogPoster != null &&
        rawLogPoster.isNotEmpty) {
      return rawLogPoster;
    }
    return originalClip.posterBmpBytes;
  }

  static bool _hasAdequateResolutionScrubFrames(VideoRollItem clip) {
    if (clip.recordedFrameBmps.length < 2) {
      return false;
    }
    final hasDiskSource =
        clip.videoFilePath.trim().isNotEmpty ||
        (clip.developedVideoPath?.trim().isNotEmpty ?? false);
    if (!hasDiskSource) {
      return true;
    }
    final firstEdge = _readBmpLongEdgePx(clip.recordedFrameBmps.first);
    return firstEdge == 0 || firstEdge >= _minInteractiveVideoFrameLongEdgePx;
  }

  bool _areVideoGradeKeyframesEqual(
    List<VideoGradeKeyframe> aList,
    List<VideoGradeKeyframe> bList,
  ) {
    if (aList.length != bList.length) {
      return false;
    }
    for (var i = 0; i < aList.length; i++) {
      final a = aList[i];
      final b = bList[i];
      if ((a.clampedFraction - b.clampedFraction).abs() >
              LayoutConstants.fineFloatComparisonEpsilon ||
          a.easing != b.easing ||
          a.stockId != b.stockId ||
          !a.reframe.approximatelyEquals(b.reframe) ||
          !areFilmRecipesValueEqual(a.recipe, b.recipe)) {
        return false;
      }
    }
    return true;
  }

  bool _computeVideoHasUnsavedEdits(
    VideoRollItem candidate,
    VideoRollItem baseline, {
    bool includeBaselineFlag = true,
  }) {
    if (includeBaselineFlag && baseline.hasUnsavedEdits) {
      return true;
    }
    if (candidate.stockId != baseline.stockId ||
        candidate.pushPullStop != baseline.pushPullStop ||
        candidate.trimStartMs != baseline.trimStartMs ||
        candidate.trimEndMs != baseline.trimEndMs ||
        (candidate.playbackSpeed - baseline.playbackSpeed).abs() >
            VideoPlaybackSpeedPreset.identityEpsilon ||
        !candidate.reframe.approximatelyEquals(baseline.reframe) ||
        !_areVideoGradeKeyframesEqual(
          candidate.gradeKeyframes,
          baseline.gradeKeyframes,
        )) {
      return true;
    }
    return !areFilmRecipesValueEqual(
      candidate.recipeSnapshot,
      baseline.recipeSnapshot,
    );
  }

  VideoRollItem _syncVideoClipHistoryAndPinnedKeyframe(
    VideoRollItem initialClip, {
    required bool suppressKeyframeWriteback,
  }) {
    final cache = _videoStudioCache;
    final skipPinnedOnce = cache.skipNextPinnedKeyframeWriteback;
    cache.skipNextPinnedKeyframeWriteback = false;
    var clip = initialClip;
    final history = _currentState.editHistory;
    final currentEntry = history.currentEntry;
    final historyStepped = history.currentIndex != cache.lastHistoryIndex;
    cache.lastHistoryIndex = history.currentIndex;
    final restoredSnapshot = historyStepped && currentEntry != null
        ? cache.reframeByHistoryEntry[currentEntry]
        : null;
    final prevStockId = cache.lastSyncedClipId == clip.id
        ? cache.lastSyncedClipStockId
        : clip.stockId;
    cache.lastSyncedClipId = clip.id;
    cache.lastSyncedClipStockId = _currentState.activeStockId;
    final currentFraction = clip.activePreviewFraction;
    List<VideoGradeKeyframe>? nextKeyframes = restoredSnapshot?.keyframes;
    final nextReframe = restoredSnapshot?.reframe;
    if (!suppressKeyframeWriteback &&
        !skipPinnedOnce &&
        restoredSnapshot == null) {
      final sourceKeyframes = nextKeyframes ?? clip.gradeKeyframes;
      final activeStock = _currentState.activeStockId;
      final propagatedStock = _tryPropagateStockToVideoKeyframes(
        clip: clip,
        keyframes: sourceKeyframes,
        currentFraction: currentFraction,
        prevStockId: prevStockId,
        activeStock: activeStock,
        history: history,
        currentEntry: currentEntry,
        nextReframe: nextReframe,
        cache: cache,
      );
      if (propagatedStock != null) {
        nextKeyframes = propagatedStock;
      } else {
        final syncedLook = syncPinnedVideoKeyframeLook(
          keyframes: sourceKeyframes,
          fraction: currentFraction,
          stockId: activeStock,
          recipe: _currentState.activeRecipe,
        );
        if (syncedLook != null) {
          nextKeyframes = syncedLook;
        } else {
          nextKeyframes = _tryAutoPinMidIntervalVideoKeyframe(
            clip: clip,
            sourceKeyframes: sourceKeyframes,
            currentFraction: currentFraction,
            history: history,
            currentEntry: currentEntry,
            cache: cache,
          );
        }
      }
    }
    if (nextReframe == null && nextKeyframes == null) {
      return clip;
    }
    final baseline = _videoClipBeforeEdit?.id == clip.id
        ? _videoClipBeforeEdit!
        : clip;
    _updateVideoClip(clip.id, (c) {
      final drafted = c.copyWith(
        cropZoom: nextReframe?.cropZoom,
        panX: nextReframe?.panX,
        panY: nextReframe?.panY,
        gradeKeyframes: nextKeyframes,
      );
      clip = drafted.copyWith(
        hasUnsavedEdits: _computeVideoHasUnsavedEdits(drafted, baseline),
      );
      return clip;
    });
    return clip;
  }

  void _commitAsyncGradedVideoPreview({
    required int generation,
    required String targetId,
    required int stopCount,
    required int frameIdx,
    required int? exactMs,
    required VideoRollItem baseline,
    required FilmStockId gradedStockId,
    required FilmRecipe gradedRecipe,
    required FilmPushPullStop gradedPushPull,
    required Uint8List gradedBmp,
    required Uint8List ungradedBmp,
    required FrameScopes? scopes,
  }) {
    if (_session == null ||
        generation != _photoPreviewGeneration ||
        !_currentState.filmLabGradesSelectedPhoto) {
      return;
    }
    var frameChangedInFlight = false;
    _updateVideoClip(targetId, (c) {
      final currentFrameIdx = stopCount > 0
          ? c.selectedPreviewFrameIndex.clamp(0, stopCount - 1)
          : 0;
      if (currentFrameIdx != frameIdx || c.selectedPreviewTimeMs != exactMs) {
        frameChangedInFlight = true;
        return c;
      }
      final drafted = c.copyWith(
        selectedPreviewFrameIndex: currentFrameIdx,
        stockId: gradedStockId,
        recipeSnapshot: gradedRecipe,
        pushPullStop: gradedPushPull,
        posterBmpBytes: gradedBmp,
        ungradedPosterBmpBytes: ungradedBmp,
        scopes: scopes,
      );
      return drafted.copyWith(
        hasUnsavedEdits: _computeVideoHasUnsavedEdits(drafted, baseline),
      );
    });
    if (frameChangedInFlight) {
      _pendingPhotoPreviewGrade = true;
    }
  }

  void _finishAsyncGradedVideoPreview() {
    _isGradingPhotoPreview = false;
    if (_pendingPhotoPreviewGrade && _session != null) {
      _pendingPhotoPreviewGrade = false;
      _scheduleInteractivePhotoPreviewGrade();
    }
  }

  void _gradeInteractiveVideoPreview(
    VideoRollItem rawClip, {
    bool fromTimelineScrub = false,
    bool suppressKeyframeWriteback = false,
  }) {
    final videoClip = _syncVideoClipHistoryAndPinnedKeyframe(
      rawClip,
      suppressKeyframeWriteback: fromTimelineScrub || suppressKeyframeWriteback,
    );
    if (_isGradingPhotoPreview) {
      _pendingPhotoPreviewGrade = true;
      return;
    }
    final targetId = videoClip.id;
    final originalClip = _videoClipBeforeEdit?.id == targetId
        ? _videoClipBeforeEdit!
        : videoClip;
    final stopCount = originalClip.effectiveTimelineStopCount;
    final frameIdx = stopCount > 0
        ? videoClip.selectedPreviewFrameIndex.clamp(0, stopCount - 1)
        : 0;
    final exactMs = videoClip.selectedPreviewTimeMs;
    final currentFraction = videoClip.activePreviewFraction;
    final onPinnedKeyframe =
        findPinnedVideoKeyframeIndex(
          videoClip.gradeKeyframes,
          currentFraction,
        ) >=
        0;
    final timelineEval =
        videoClip.gradeKeyframes.length >= 2 && !onPinnedKeyframe
        ? evaluateVideoGradeTimeline(videoClip.gradeKeyframes, currentFraction)
        : null;
    final gradedRecipe = timelineEval?.recipe ?? _currentState.activeRecipe;
    final gradedStock = timelineEval?.stockId != null
        ? _bridge.presetForStock(timelineEval!.stockId!)
        : _currentState.activeStockPreset;
    final gradedPushPull = _currentState.activePushPullStop;
    final cache = _videoStudioCache;
    final effectiveExactMs = _resolvedVideoPreviewTimeMs(
      videoClip,
      originalClip,
    );
    final exactBmp =
        (cache.exactFrameClipId == targetId &&
            cache.exactFrameTimeMs == effectiveExactMs &&
            cache.exactFrameBmp != null &&
            cache.exactFrameBmp!.isNotEmpty)
        ? cache.exactFrameBmp!
        : null;
    final sourceBmp =
        exactBmp ?? _resolveInteractiveVideoSourceFrame(originalClip, frameIdx);
    if (sourceBmp.isEmpty) {
      _updateVideoClip(targetId, (c) {
        final drafted = c.copyWith(
          selectedPreviewFrameIndex: frameIdx,
          stockId: gradedStock.id,
          recipeSnapshot: gradedRecipe,
          pushPullStop: gradedPushPull,
        );
        return drafted.copyWith(
          hasUnsavedEdits: _computeVideoHasUnsavedEdits(drafted, originalClip),
        );
      });
      return;
    }
    _isGradingPhotoPreview = true;
    _pendingPhotoPreviewGrade = false;
    final generation = ++_photoPreviewGeneration;

    final isActivelyEditing = isFilmLabActivelyEditingNotifier.value;
    _syncVideoInteractiveLodRelease(
      isActivelyEditing: isActivelyEditing,
      fromTimelineScrub: fromTimelineScrub,
    );
    final isInteractiveScrub = fromTimelineScrub || isActivelyEditing;
    final lodGradedRecipe = isInteractiveScrub
        ? FilmLabInteractiveEditTracker.resolvePreviewRecipe(
            gradedRecipe,
            modeOverride: FilmLabInteractiveEditTracker.scrubbingLodMode,
          )
        : gradedRecipe;

    if (originalClip.is10BitLog) {
      final effectiveSource = _resolveEffectiveLogSource(
        originalClip.logSource,
        originalClip.logSourceLabel,
      );
      final cacheKey = (
        originalClip.effectiveStackId,
        exactBmp != null && exactMs != null ? -(exactMs + 1) : frameIdx,
      );
      final logUploadKey = (
        targetId,
        frameIdx,
        exactBmp != null ? exactMs : null,
      );
      final cachedNeutral = cache.neutralLogBaselines[cacheKey];
      final needsNeutralNow =
          (cachedNeutral == null || cachedNeutral.isEmpty) &&
          (!fromTimelineScrub ||
              _currentState.splitCompareEnabled ||
              _currentState.holdingOriginalCompare);
      final useLogSentinel =
          kIsWeb &&
          !needsNeutralNow &&
          cache.lastUploadedLogFrameKey == logUploadKey;
      final payloadBmp = useLogSentinel
          ? _cachedEncodedPhotoSentinel
          : sourceBmp;
      unawaited(
        _captureWorker
            .developLogVideoPreview(
              sourcePosterBmp: payloadBmp,
              recipe: lodGradedRecipe,
              source: effectiveSource,
              stockId: gradedStock.id,
              awbAlgorithm: _currentState.awbAlgorithm,
              includeNeutralBaseline: needsNeutralNow,
            )
            .then(
              (previewOut) {
                if (!useLogSentinel && previewOut.gradedBmpBytes.isNotEmpty) {
                  cache.lastUploadedLogFrameKey = logUploadKey;
                }
                final computed = previewOut.neutralBmpBytes;
                if (computed != null && computed.isNotEmpty) {
                  cache.neutralLogBaselines[cacheKey] = computed;
                }
                _commitAsyncGradedVideoPreview(
                  generation: generation,
                  targetId: targetId,
                  stopCount: stopCount,
                  frameIdx: frameIdx,
                  exactMs: exactMs,
                  baseline: originalClip,
                  gradedStockId: gradedStock.id,
                  gradedRecipe: gradedRecipe,
                  gradedPushPull: gradedPushPull,
                  gradedBmp: previewOut.gradedBmpBytes,
                  ungradedBmp: cache.neutralLogBaselines[cacheKey] ?? sourceBmp,
                  scopes: previewOut.scopes,
                );
              },
              onError: (Object err, StackTrace _) {
                cache.lastUploadedLogFrameKey = null;
                debugPrint(
                  'FilmicStudioController: interactive 10-bit Log preview grade failed: $err',
                );
              },
            )
            .whenComplete(_finishAsyncGradedVideoPreview),
      );
      return;
    }

    final needsLinearOrNoDenoise =
        lodGradedRecipe.typedLogMode != SensorLogMode.linearScene ||
        lodGradedRecipe.denoiseLuma != 0.0 ||
        lodGradedRecipe.denoiseChroma != 0.0;
    final previewRecipe = needsLinearOrNoDenoise
        ? lodGradedRecipe.copyWith(
            logMode: SensorLogMode.linearScene.toRust(),
            denoiseLuma: 0.0,
            denoiseChroma: 0.0,
          )
        : lodGradedRecipe;
    final videoCacheCaptureId =
        'vid:$targetId:$frameIdx:${exactBmp != null ? (exactMs ?? -1) : -1}';
    unawaited(
      _developEncodedPreviewWithCache(
            targetId: videoCacheCaptureId,
            sourceKind: _EncodedPreviewSourceKind.ungradedPreview,
            encodedBytes: sourceBmp,
            recipe: previewRecipe,
            stockId: gradedStock.id,
            cropFactor: LayoutConstants.unscaledCropFactor,
            jpegQuality: AppConstants.livePreviewGradedOnlyQuality,
          )
          .then(
            (previewResult) => _commitAsyncGradedVideoPreview(
              generation: generation,
              targetId: targetId,
              stopCount: stopCount,
              frameIdx: frameIdx,
              exactMs: exactMs,
              baseline: originalClip,
              gradedStockId: gradedStock.id,
              gradedRecipe: gradedRecipe,
              gradedPushPull: gradedPushPull,
              gradedBmp: previewResult.previewBmpBytes,
              ungradedBmp: sourceBmp,
              scopes: previewResult.scopes,
            ),
            onError: (Object err, StackTrace _) {
              debugPrint(
                'FilmicStudioController: interactive SDR video preview grade failed: $err',
              );
            },
          )
          .whenComplete(_finishAsyncGradedVideoPreview),
    );
  }

  /// Asynchronously extracts evenly spaced scrub preview frames from the clip's
  /// on-disk `.mp4` so hardware-recorded and reloaded clips scrub through real
  /// frames inside Film Lab without keeping full-resolution frames in RAM.
  Future<void> hydrateVideoScrubFramesForEdit(String clipId) {
    final current = _currentStateOrNull;
    if (current == null || !_cameraService.supportsVideoDevelop) {
      return SynchronousFuture<void>(null);
    }
    final clip = current.capturedVideoClips
        .where((c) => c.id == clipId)
        .firstOrNull;
    if (clip == null || _hasAdequateResolutionScrubFrames(clip)) {
      return SynchronousFuture<void>(null);
    }
    final sourcePath = clip.videoFilePath.trim().isNotEmpty
        ? clip.videoFilePath
        : (clip.developedVideoPath ?? '');
    if (sourcePath.trim().isEmpty) {
      return SynchronousFuture<void>(null);
    }
    final cache = _videoStudioCache;
    final inFlight = cache.inFlightScrubFrameHydrations[clipId];
    if (inFlight != null) {
      return inFlight;
    }
    final future = _cameraService
        .extractVideoScrubFrames(
          videoPath: sourcePath,
          frameCount: VideoRollItem.defaultTimelineScrubStops,
          maxEdge: _videoScrubDragMaxEdgePx,
        )
        .then<void>((frames) {
          if (frames.length < 2 || _session == null) {
            return;
          }
          final beforeEdit = _videoClipBeforeEdit;
          if (beforeEdit != null && beforeEdit.id == clipId) {
            _videoClipBeforeEdit = beforeEdit.copyWith(
              recordedFrameBmps: frames,
            );
          }
          VideoRollItem? updated;
          _updateVideoClip(
            clipId,
            (c) => updated = c.copyWith(
              recordedFrameBmps: frames,
              selectedPreviewFrameIndex: c.selectedPreviewFrameIndex.clamp(
                0,
                frames.length - 1,
              ),
            ),
          );
          if (updated != null &&
              _currentState.filmLabGradesSelectedPhoto &&
              _currentState.selectedVideoClip?.id == clipId) {
            _gradeInteractiveVideoPreview(
              updated!,
              suppressKeyframeWriteback: true,
            );
          }
        })
        .catchError((Object err) {
          debugPrint(
            'FilmicStudioController: hydrateVideoScrubFramesForEdit($clipId) failed: $err',
          );
        })
        .whenComplete(() {
          cache.inFlightScrubFrameHydrations.remove(clipId);
        });
    cache.inFlightScrubFrameHydrations[clipId] = future;
    return future;
  }

  /// Applies the camera's active film stock, recipe, and push/pull stop to the
  /// selected Darkroom [VideoRollItem], re-grading its poster + scopes, queueing
  /// background redevelopment when recorded, and pushing a [QuickUndo] entry.
  Future<void> applyCameraLookToSelectedVideoClip() {
    final selectedClip = _currentStateOrNull?.selectedVideoClip;
    if (selectedClip == null) {
      return SynchronousFuture<void>(null);
    }
    final cameraStock = _currentState.activeStockPreset;
    final cameraRecipe = _currentState.activeRecipe;
    final cameraPushPull = _currentState.activePushPullStop;
    return _applySelectedRollItemQuickLook(
      undoLabel:
          '${StringConstants.undoLabelCameraLookPrefix}${selectedClip.id}',
      forceVideoApply: true,
      resolveTarget: (_, _, _) => (
        stock: cameraStock,
        recipe: cameraRecipe,
        pushPullStop: cameraPushPull,
      ),
    );
  }

  /// Extracts the selected [VideoRollItem]'s active frame (grading through
  /// `SceneLinearRec2020` when [VideoRollItem.is10BitLog]) into a full still
  /// [CapturedFrameRecord] in [FilmicStudioState.capturedRoll], preserving
  /// film stock, recipe, push/pull, timestamp, UTC offset, GPS, caption, and scopes.
  Future<CapturedFrameRecord?> extractStillFromSelectedVideoClip() async {
    final current = _currentStateOrNull;
    final clip = current?.selectedVideoClip;
    if (current == null || clip == null) {
      return null;
    }
    final frameCount = clip.recordedFrameBmps.length;
    final clampedIdx = frameCount > 0
        ? clip.selectedPreviewFrameIndex.clamp(0, frameCount - 1)
        : 0;
    final rawSourceBmp = _resolveInteractiveVideoSourceFrame(clip, clampedIdx);
    if (rawSourceBmp.isEmpty) {
      return null;
    }
    final hasUngradedLogFrame =
        frameCount > 0 ||
        (clip.rawLogPosterBmpBytes != null &&
            clip.rawLogPosterBmpBytes!.isNotEmpty) ||
        clip.developedVideoPath == null;

    final stockPreset = _bridge.presetForStock(clip.stockId);
    final DevelopedPhotoResult developed;
    if (clip.is10BitLog && hasUngradedLogFrame) {
      final effectiveSource = _resolveEffectiveLogSource(
        clip.logSource,
        clip.logSourceLabel,
      );
      final logOut = await _captureWorker.developLogVideoPreview(
        sourcePosterBmp: rawSourceBmp,
        recipe: clip.recipeSnapshot,
        source: effectiveSource,
        stockId: clip.stockId,
        awbAlgorithm: current.awbAlgorithm,
        includeNeutralBaseline: true,
      );
      final gradedBmp = logOut.gradedBmpBytes;
      final neutralBmp = logOut.neutralBmpBytes ?? Uint8List(0);
      final encodedOut = await _captureWorker.developEncodedPhoto(
        encodedBytes: gradedBmp,
        recipe: _bridge.defaultRecipe(),
        stockId: null,
        jpegQuality: current.photoCompressionQuality,
      );
      developed = DevelopedPhotoResult(
        jpegBytes: encodedOut.jpegBytes,
        dngBytes: encodedOut.dngBytes,
        previewBmpBytes: gradedBmp.isNotEmpty
            ? gradedBmp
            : encodedOut.previewBmpBytes,
        ungradedBmpBytes: neutralBmp.isNotEmpty
            ? neutralBmp
            : encodedOut.ungradedBmpBytes,
        width: encodedOut.width > 0 ? encodedOut.width : clip.width,
        height: encodedOut.height > 0 ? encodedOut.height : clip.height,
        scopes: encodedOut.scopes,
        processingTimeMs: encodedOut.processingTimeMs,
        executionBackend: encodedOut.executionBackend,
      );
    } else {
      final bool gradeSource = frameCount > 0;
      final encodeRecipe = gradeSource
          ? (clip.recipeSnapshot.typedLogMode == SensorLogMode.linearScene
                ? clip.recipeSnapshot
                : clip.recipeSnapshot.copyWith(
                    logMode: SensorLogMode.linearScene.toRust(),
                  ))
          : _bridge.defaultRecipe();
      developed = await _captureWorker.developEncodedPhoto(
        encodedBytes: rawSourceBmp,
        recipe: encodeRecipe,
        stockId: gradeSource ? clip.stockId : null,
        jpegQuality: current.photoCompressionQuality,
      );
    }
    if (_session == null) {
      return null;
    }

    final shutterDenom = _bridge.default180DegreeShutterDenominator(clip.fps);
    final shutterSpeedS = shutterDenom > 0
        ? (1.0 / shutterDenom)
        : _currentState.shutterSpeedS;
    final sourceInstant = (
      instant: clip.capturedAt.toUtc(),
      timestamp: FmcMediaNaming.captureTimestampFrom(
        clip.capturedAt.toUtc(),
        utcOffsetMinutes: clip.utcOffsetMinutes,
      ),
    );
    var persistFuture = _recordCapture(
      mode: CaptureMode.singleFilmJpeg,
      stockPreset: stockPreset,
      recipe: clip.recipeSnapshot,
      developed: developed,
      shutterInstant: sourceInstant,
      shutterSpeedOverride: shutterSpeedS,
      gpsOverride: clip.gps,
      isImported: true,
      hasUnsavedEdits: true,
      autoSaveToLibrary: false,
      summary: '${StringConstants.extractedVideoStillSummaryPrefix}${clip.id}',
    );
    final created = _currentState.capturedRoll.firstOrNull;
    if (created == null) {
      return null;
    }
    var extractedRecord = created;
    if (created.pushPullStop != clip.pushPullStop ||
        created.userCaption != clip.userCaption) {
      extractedRecord = created.copyWith(
        pushPullStop: clip.pushPullStop,
        userCaption: clip.userCaption,
      );
      _clearFramedPreviewCache();
      _replaceRollRecordIfPresent(extractedRecord);
      persistFuture = persistFuture.then<void>((_) async {
        if (extractedRecord.userCaption != null) {
          final updatedSizes = await _rollStore.updateFrameEditableMetadata(
            extractedRecord,
          );
          if (_session != null && updatedSizes != null) {
            _applyRestampedSizesToRollRecord(extractedRecord.id, updatedSizes);
          }
        } else {
          await _rollStore.updateFrameSaveMetadata(extractedRecord);
        }
      });
    }
    _trackInFlightCaptureFlush(extractedRecord.id, persistFuture);
    await persistFuture;
    if (_session == null) {
      return null;
    }
    selectCapturedFrame(0);
    return _currentState.capturedRoll
            .where((r) => r.id == extractedRecord.id)
            .firstOrNull ??
        extractedRecord;
  }

  void _finalizeVideoRecording(
    VideoRollItem item,
    String clipId, {
    bool isExternalImport = false,
  }) {
    final current = _currentState;
    final updatedClips = pruneVideoRollRecordedFrameBmps(<VideoRollItem>[
      item,
      ...current.capturedVideoClips,
    ], pinnedClipId: clipId);
    final shouldSelectClip = _shouldSelectNewlyQueuedItem(
      current,
      explicitForegroundAction: true,
    );
    _setState(
      current.copyWith(
        capturedVideoClips: updatedClips,
        selectedRollItemId: shouldSelectClip ? clipId : null,
        selectedVideoClipId: shouldSelectClip
            ? clipId
            : current.selectedVideoClipId,
        clearInspectedDngMetadata: shouldSelectClip,
        recordingState: RecordingSaved(clipId: clipId),
      ),
    );
    unawaited(() async {
      if (kIsWeb &&
          item.fileStatus == VideoClipFileStatus.recorded &&
          item.videoFilePath.isNotEmpty) {
        try {
          await _recipeIo.persistWebVideoClip(
            clipId: clipId,
            blobUrl: item.videoFilePath,
          );
        } on Object catch (err, st) {
          debugPrint(
            '[FilmicStudioController] Web clip persistence failed ($clipId): $err\n$st',
          );
          final cur = _currentStateOrNull;
          if (cur != null) {
            _setState(
              cur.copyWith(
                captureStatus: CaptureStatusFailed(
                  errorMessage:
                      'Browser storage full — download clip or free space ($err)',
                ),
              ),
            );
          }
        }
      }
      await _rollStore.persistVideoRoll(updatedClips);
      await _rollStore.clearPendingVideoRecording();
      if (kIsWeb &&
          !isExternalImport &&
          !_cameraService.supportsVideoDevelop &&
          _currentStateOrNull?.webAutoDownloadCaptures == true &&
          item.fileStatus == VideoClipFileStatus.recorded) {
        await exportVideoClipById(clipId);
      }
      await refreshStorageBreakdown();
    }());
  }

  /// Selects a [VideoRollItem] by ID in the Darkroom (`S7`).
  void selectVideoClip(String clipId) {
    _closeActiveDngPreviewSession();
    _setState(
      _currentState.copyWith(
        selectedRollItemId: clipId,
        selectedVideoClipId: clipId,
        clearInspectedDngMetadata: true,
      ),
    );
  }
}
