part of 'filmic_controller.dart';

const String _logMasterExportSuffix = '_LOG';

/// Non-destructive video multi-version stacking (`saveVideoEditAsNewRender`,
/// `duplicateVideoClipAsNewRender`, `selectVideoStackRender`), independent
/// `Remove Grade — Keep Log` (`removeVideoClipRenderById`), 10-bit Log master
/// save/share (`exportSelectedVideoLogMaster`, `shareSelectedVideoLogMaster`),
/// and unified Film Lab edit-session helpers (`hasUnsavedEditSessionChanges`,
/// `resetEditToNeutralSource`, `resetEditToCurrentStockDefaults`).
extension FilmicStudioControllerVideoVersionsX on FilmicStudioController {
  /// Whether the active Film Lab photo/video edit session has uncommitted edits
  /// relative to the saved snapshot opened from Darkroom.
  bool get hasUnsavedEditSessionChanges {
    if (!_currentState.filmLabGradesSelectedPhoto) {
      return false;
    }
    final editedRecipe = _currentState.activeRecipe;
    final editedStock = _currentState.activeStockId;
    final editedPushPull = _currentState.activePushPullStop;
    final baselineLut =
        _itemCustomLutBeforeEdit ?? CustomLutSessionSnapshot.none;
    if (_hasCustomLutChanged(baselineLut, _snapshotActiveCustomLut())) {
      return true;
    }
    final originalPhoto = _photoRecordBeforeEdit;
    if (originalPhoto != null) {
      final stillEdited = _sanitizeStillPhotoRecipe(editedRecipe);
      final stillOriginal = _sanitizeStillPhotoRecipe(
        originalPhoto.recipeSnapshot,
      );
      final livePhoto = _currentState.capturedRoll
          .where((r) => r.id == originalPhoto.id)
          .firstOrNull;
      if (editedStock != originalPhoto.stockPreset.id ||
          editedPushPull != originalPhoto.pushPullStop) {
        return true;
      }
      if (livePhoto != null &&
          ((livePhoto.cropFactor - originalPhoto.cropFactor).abs() >
                  LayoutConstants.fineFloatComparisonEpsilon ||
              livePhoto.showFullNegative != originalPhoto.showFullNegative)) {
        return true;
      }
      return stillEdited != stillOriginal &&
          _bridge.toJson(stillEdited) != _bridge.toJson(stillOriginal);
    }
    final originalClip = _videoClipBeforeEdit;
    if (originalClip != null) {
      if (editedStock != originalClip.stockId ||
          editedPushPull != originalClip.pushPullStop) {
        return true;
      }
      final liveClip = _currentState.selectedVideoClip;
      if (liveClip != null &&
          liveClip.id == originalClip.id &&
          _computeVideoHasUnsavedEdits(
            liveClip,
            originalClip,
            includeBaselineFlag: false,
          )) {
        return true;
      }
      return editedRecipe != originalClip.recipeSnapshot &&
          _bridge.toJson(editedRecipe) !=
              _bridge.toJson(originalClip.recipeSnapshot);
    }
    return false;
  }

  /// Resets the current Film Lab edit to a clean, neutral `FilmStockId.standard`
  /// grade at box speed so users can immediately inspect or start from the
  /// natural 10-bit Log / 16-bit RAW source (recorded into Undo/Redo history).
  void resetEditToNeutralSource() {
    final isLogVideo =
        _currentState.filmLabGradesSelectedPhoto &&
        (_currentState.selectedVideoClip?.is10BitLog ?? false);
    final isRawPhoto =
        _currentState.filmLabGradesSelectedPhoto &&
        _currentState.selectedVideoClip == null &&
        (_currentState.selectedCapture?.summary.hasNegative ?? false);
    final historyLabel = isLogVideo
        ? FilmicFilmLabStrings.filmLabResetNeutralLogHistoryLabel
        : (isRawPhoto
              ? FilmicFilmLabStrings.filmLabResetNeutralRawHistoryLabel
              : FilmicFilmLabStrings.filmLabResetNeutralHistoryLabel);
    selectFilmStock(
      FilmStockId.standard,
      historyLabel: historyLabel,
      preserveExposureCompensation: false,
    );
  }

  /// Resets tweaked sliders back to the currently selected [FilmStockId]'s
  /// calibrated defaults while keeping the chosen stock (recorded into Undo history).
  void resetEditToCurrentStockDefaults() {
    final stockId = _currentState.activeStockId;
    final stockName = _stockNameForId(stockId, _currentState.filmStockCatalog);
    selectFilmStock(
      stockId,
      historyLabel:
          '${FilmicFilmLabStrings.filmLabResetStockHistoryPrefix}$stockName',
      preserveExposureCompensation: false,
    );
  }

  /// Commits the current Film Lab photo OR video edit as a new non-destructive
  /// stacked copy while keeping the current version 100% untouched.
  Future<bool> saveActiveEditAsNewCopy() async {
    if (!_currentState.filmLabGradesSelectedPhoto) {
      return false;
    }
    if (_currentState.selectedVideoClip != null) {
      final created = await saveVideoEditAsNewRender();
      return created != null;
    }
    final created = await savePhotoEditAsNewRender();
    return created != null;
  }

  /// Switches the active version of video stack [stackId] to [clipId] in place
  /// without jumping the gallery scroll position.
  void selectVideoStackRender(String stackId, String clipId) {
    final cur = _currentState;
    var clipIdx = cur.capturedVideoClips.indexWhere(
      (c) => c.id == clipId && c.effectiveStackId == stackId,
    );
    if (clipIdx < 0) {
      clipIdx = cur.capturedVideoClips.indexWhere((c) => c.id == clipId);
    }
    if (clipIdx < 0) {
      return;
    }
    final target = cur.capturedVideoClips[clipIdx];
    final resolvedStackId = target.effectiveStackId;
    final hasMultiple =
        cur.capturedVideoClips
            .where((c) => c.effectiveStackId == resolvedStackId)
            .length >
        1;
    final nextActiveMap = (hasMultiple || target.id != resolvedStackId)
        ? Map<String, String>.unmodifiable(<String, String>{
            ...cur.activeRenderIdByStackId,
            resolvedStackId: target.id,
          })
        : cur.activeRenderIdByStackId;
    final stoppedOthers =
        cur.capturedVideoClips.any(
          (c) => c.id != target.id && c.isPlayingInline,
        )
        ? <VideoRollItem>[
            for (final c in cur.capturedVideoClips)
              c.id != target.id && c.isPlayingInline
                  ? c.copyWith(isPlayingInline: false)
                  : c,
          ]
        : cur.capturedVideoClips;
    _setState(
      cur.copyWith(
        capturedVideoClips: stoppedOthers,
        activeRenderIdByStackId: nextActiveMap,
        selectedRollItemId: resolvedStackId,
        selectedVideoClipId: target.id,
        clearInspectedDngMetadata: true,
      ),
    );
  }

  String _allocateVideoVariantExportBasename(
    VideoRollItem baseClip,
    int newOrdinal,
  ) {
    final rawBase = baseClip.effectiveExportBasename.replaceFirst(
      _trailingRenderVariantSuffixPattern,
      '',
    );
    final existing = _allExistingExportBasenames().nonNulls.toSet();
    final primaryCandidate =
        '$rawBase${AppConstants.renderVariantIdInfix}$newOrdinal';
    if (!existing.contains(primaryCandidate)) {
      return primaryCandidate;
    }
    var suffix = newOrdinal + 1;
    while (existing.contains(
      '$rawBase${AppConstants.renderVariantIdInfix}$suffix',
    )) {
      suffix += 1;
    }
    return '$rawBase${AppConstants.renderVariantIdInfix}$suffix';
  }

  /// Commits the current Film Lab video edit as a new stacked version (`VID-xxxx_r2`, ...)
  /// sharing the untouched source/10-bit Log file (`videoFilePath`) while leaving
  /// the previous version and its developed `.mp4` 100% intact.
  Future<VideoRollItem?> saveVideoEditAsNewRender() {
    if (!_currentState.filmLabGradesSelectedPhoto ||
        _currentState.selectedVideoClip == null) {
      return SynchronousFuture<VideoRollItem?>(null);
    }
    final selectedClip = _currentState.selectedVideoClip!;
    final liveClip =
        _currentState.capturedVideoClips
            .where((c) => c.id == selectedClip.id)
            .firstOrNull ??
        (selectedClip.isStacked ? selectedClip.copyWith() : selectedClip);
    final baseClip = _videoClipBeforeEdit?.id == liveClip.id
        ? _videoClipBeforeEdit!
        : liveClip;
    final newRecipe = _currentState.activeRecipe;
    final newStockPreset = _currentState.activeStockPreset;
    final newPushPull = _currentState.activePushPullStop;
    final newLut = _snapshotActiveCustomLut();
    final initialPoster = liveClip.posterBmpBytes.isNotEmpty
        ? Uint8List.fromList(liveClip.posterBmpBytes)
        : Uint8List.fromList(baseClip.posterBmpBytes);
    final initialScopes = liveClip.scopes ?? baseClip.scopes;
    final selectedFrameIdx = liveClip.selectedPreviewFrameIndex;
    final editedKeyframes = liveClip.gradeKeyframes;
    final editedTrimStartMs = liveClip.trimStartMs;
    final editedTrimEndMs = liveClip.trimEndMs;
    final editedPlaybackSpeed = liveClip.playbackSpeed;
    final editedCropZoom = liveClip.cropZoom;
    final editedPanX = liveClip.panX;
    final editedPanY = liveClip.panY;
    final previousActiveId =
        _currentState.activeRenderIdByStackId[baseClip.effectiveStackId] ??
        baseClip.id;

    // Restore the existing version untouched and restore the camera's live recipe first.
    finishPhotoEdit(keepChanges: false, returnTo: WorkspaceTab.darkroom);

    return _createAndDevelopStackedVideoRender(
      baseClip: baseClip,
      targetStockPreset: newStockPreset,
      targetRecipe: newRecipe,
      targetPushPullStop: newPushPull,
      targetSavedCubeLutId: newLut.hasActiveLut
          ? newLut.activeSavedCubeLutId
          : null,
      targetCustomLutMixStrength: newLut.hasActiveLut
          ? newLut.mixStrength
          : null,
      initialPosterBytes: initialPoster,
      initialScopes: initialScopes,
      selectedPreviewFrameIndex: selectedFrameIdx,
      previousActiveRenderId: previousActiveId,
      gradeKeyframes: editedKeyframes,
      trimStartMs: editedTrimStartMs,
      trimEndMs: editedTrimEndMs,
      playbackSpeed: editedPlaybackSpeed,
      cropZoom: editedCropZoom,
      panX: editedPanX,
      panY: editedPanY,
    );
  }

  /// Duplicates [sourceClipId] (or the currently selected Darkroom video clip)
  /// as a new stacked version sharing the original `videoFilePath` (10-bit Log
  /// or source master) with zero duplicate source video bytes on disk.
  Future<VideoRollItem?> duplicateVideoClipAsNewRender({
    String? sourceClipId,
    FilmStockId? stockOverride,
  }) {
    final cur = _currentState;
    final VideoRollItem? baseClip;
    if (sourceClipId != null && sourceClipId.trim().isNotEmpty) {
      final targetId = sourceClipId.trim();
      baseClip =
          cur.capturedVideoClips.where((c) => c.id == targetId).firstOrNull ??
          cur.capturedVideoClips
              .where((c) => c.effectiveStackId == targetId)
              .lastOrNull;
    } else {
      baseClip = cur.selectedVideoClip;
    }
    if (baseClip == null || baseClip.isDeveloping) {
      return SynchronousFuture<VideoRollItem?>(null);
    }
    final targetStock = stockOverride != null
        ? _bridge.presetForStock(stockOverride)
        : _bridge.presetForStock(baseClip.stockId);
    final targetPushPull = baseClip.pushPullStop;
    final targetRecipe = stockOverride != null
        ? _bridge.sanitize(
            targetPushPull.applyToBaseRecipe(
              targetStock.recipe.applyFilmSimPreservingRawDevelop(
                targetPushPull.removeFromRecipe(baseClip.recipeSnapshot),
              ),
            ),
          )
        : baseClip.recipeSnapshot;
    final previousActiveId =
        cur.activeRenderIdByStackId[baseClip.effectiveStackId] ?? baseClip.id;
    return _createAndDevelopStackedVideoRender(
      baseClip: baseClip,
      targetStockPreset: targetStock,
      targetRecipe: targetRecipe,
      targetPushPullStop: targetPushPull,
      targetSavedCubeLutId: stockOverride == null
          ? baseClip.savedCubeLutId
          : null,
      targetCustomLutMixStrength: stockOverride == null
          ? baseClip.customLutMixStrength
          : null,
      initialPosterBytes: baseClip.posterBmpBytes,
      initialScopes: baseClip.scopes,
      selectedPreviewFrameIndex: baseClip.selectedPreviewFrameIndex,
      previousActiveRenderId: previousActiveId,
      gradeKeyframes: stockOverride == null
          ? baseClip.gradeKeyframes
          : const <VideoGradeKeyframe>[],
      trimStartMs: baseClip.trimStartMs,
      trimEndMs: baseClip.trimEndMs,
      playbackSpeed: baseClip.playbackSpeed,
      cropZoom: baseClip.cropZoom,
      panX: baseClip.panX,
      panY: baseClip.panY,
    );
  }

  Future<VideoRollItem?> _createAndDevelopStackedVideoRender({
    required VideoRollItem baseClip,
    required FilmStockPreset targetStockPreset,
    required FilmRecipe targetRecipe,
    required FilmPushPullStop targetPushPullStop,
    required Uint8List initialPosterBytes,
    required FrameScopes? initialScopes,
    required int selectedPreviewFrameIndex,
    required String previousActiveRenderId,
    String? targetSavedCubeLutId,
    double? targetCustomLutMixStrength,
    List<VideoGradeKeyframe> gradeKeyframes = const <VideoGradeKeyframe>[],
    int? trimStartMs,
    int? trimEndMs,
    double playbackSpeed = VideoPlaybackSpeedPreset.defaultSpeed,
    double cropZoom = VideoFrameReframe.minZoom,
    double panX = 0.0,
    double panY = 0.0,
  }) async {
    final cur = _currentState;
    final stackId = baseClip.effectiveStackId;
    final allVideos = <VideoRollItem>[
      ...cur.capturedVideoClips,
      ...cur.trashedVideoClips,
    ];
    final newOrdinal = nextVideoRenderVariantOrdinal(stackId, allVideos);
    final newClipId = nextVideoRenderVariantId(stackId, allVideos);
    final variantBasename = _allocateVideoVariantExportBasename(
      baseClip,
      newOrdinal,
    );
    final variantClip = VideoRollItem(
      id: newClipId,
      stackId: stackId,
      renderOrdinal: newOrdinal,
      savedCubeLutId: targetSavedCubeLutId,
      customLutMixStrength: targetCustomLutMixStrength,
      capturedAt: baseClip.capturedAt,
      videoFilePath: baseClip.videoFilePath,
      fileStatus: baseClip.fileStatus,
      xmpSidecarPath: baseClip.xmpSidecarPath,
      posterBmpBytes: initialPosterBytes,
      rawLogPosterBmpBytes:
          baseClip.rawLogPosterBmpBytes ??
          (baseClip.is10BitLog &&
                  baseClip.developedVideoPath == null &&
                  baseClip.posterBmpBytes.isNotEmpty
              ? baseClip.posterBmpBytes
              : null),
      width: baseClip.width,
      height: baseClip.height,
      fps: baseClip.fps,
      duration: baseClip.duration,
      droppedFrames: baseClip.droppedFrames,
      orientationDegrees: baseClip.orientationDegrees,
      is10BitLog: baseClip.is10BitLog,
      logSource: baseClip.logSource,
      logSourceLabel: baseClip.logSourceLabel,
      stockId: targetStockPreset.id,
      pushPullStop: targetPushPullStop,
      recipeSnapshot: targetRecipe,
      recordedFrameBmps: baseClip.recordedFrameBmps,
      exportBasename: variantBasename,
      hasUnsavedEdits: true,
      userCaption: baseClip.userCaption,
      utcOffsetMinutes: baseClip.utcOffsetMinutes,
      gps: baseClip.gps,
      scopes: initialScopes,
      selectedPreviewFrameIndex: selectedPreviewFrameIndex,
      gradeKeyframes: gradeKeyframes,
      trimStartMs: trimStartMs,
      trimEndMs: trimEndMs,
      playbackSpeed: playbackSpeed,
      cropZoom: cropZoom,
      panX: panX,
      panY: panY,
    );

    final anchorIdx = cur.capturedVideoClips.lastIndexWhere(
      (c) => c.effectiveStackId == stackId,
    );
    final insertAt = anchorIdx >= 0 ? anchorIdx + 1 : 0;
    final nextVideos = List<VideoRollItem>.of(cur.capturedVideoClips)
      ..insert(insertAt, variantClip);
    final nextActiveMap = Map<String, String>.unmodifiable(<String, String>{
      ...cur.activeRenderIdByStackId,
      stackId: newClipId,
    });
    final banner = _pushQuickUndoEntry(
      label:
          '${StringConstants.undoLabelNewCopyPrefix}$newClipId (${targetStockPreset.name})',
      actionKind: QuickUndoActionKind.photoLookOrFrameEdit,
      createdVideoRenderId: newClipId,
      previousActiveRenderId: previousActiveRenderId,
    );
    _commitTrashOrUndoState(
      cur.copyWith(
        capturedVideoClips: nextVideos,
        activeRenderIdByStackId: nextActiveMap,
        selectedRollItemId: stackId,
        selectedVideoClipId: newClipId,
        activeWorkspace: WorkspaceTab.darkroom,
        clearInspectedDngMetadata: true,
        quickUndoBanner: banner,
        quickUndoStackLabel: banner.label,
        captureStatus: CaptureStatusSucceeded(
          summary:
              '${StringConstants.savedNewVideoCopyPrefix}$newClipId (${targetStockPreset.name})',
          processingTimeMs: AppConstants.nominalFastActionProcessingTimeMs,
        ),
      ),
    );
    await _rollStore.persistVideoRoll(<VideoRollItem>[
      ...nextVideos,
      ...cur.trashedVideoClips,
    ]);
    if (_session == null || _cancelledOrTrashedFrameIds.contains(newClipId)) {
      return null;
    }
    if (variantClip.fileStatus == VideoClipFileStatus.recorded &&
        _cameraService.supportsVideoDevelop) {
      if (targetSavedCubeLutId != null && targetSavedCubeLutId.isNotEmpty) {
        final cameraLut = _snapshotActiveCustomLut();
        final variantLut = _resolveSavedCubeLutSnapshot(
          savedCubeLutId: targetSavedCubeLutId,
          customLutMixStrength: targetCustomLutMixStrength,
        );
        _applyEngineCustomLutSnapshot(
          variantLut,
          context: 'developStackedVideoRenderLut',
        );
        _restoreCameraLutAfterAsyncJob(
          developVideoClip(newClipId),
          cameraLut,
          context: 'restoreCameraLutAfterStackedVideoDevelop',
        );
      } else {
        unawaited(developVideoClip(newClipId));
      }
    }
    unawaited(refreshStorageBreakdown());
    return _findVideoClip(newClipId) ?? variantClip;
  }

  Future<void> _undoCreatedVideoStackRender(
    String createdClipId,
    String? previousActiveRenderId,
    String? remainingTopLabel,
  ) async {
    _cancelledOrTrashedFrameIds.add(createdClipId);
    await cancelVideoDevelop(createdClipId);
    final current = _currentStateOrNull;
    if (current == null) {
      return;
    }
    final target =
        current.capturedVideoClips
            .where((c) => c.id == createdClipId)
            .firstOrNull ??
        current.trashedVideoClips
            .where((c) => c.id == createdClipId)
            .firstOrNull;
    final stackId = target?.effectiveStackId;
    final nextVideos = current.capturedVideoClips
        .where((c) => c.id != createdClipId)
        .toList(growable: false);
    final nextTrashed = current.trashedVideoClips
        .where((c) => c.id != createdClipId)
        .toList(growable: false);
    final nextActiveMap = Map<String, String>.of(
      current.activeRenderIdByStackId,
    );
    VideoRollItem? fallbackClip;
    if (stackId != null) {
      fallbackClip = previousActiveRenderId != null
          ? nextVideos.where((c) => c.id == previousActiveRenderId).firstOrNull
          : nextVideos.where((c) => c.effectiveStackId == stackId).lastOrNull;
      if (fallbackClip != null) {
        nextActiveMap[stackId] = fallbackClip.id;
      } else {
        nextActiveMap.remove(stackId);
      }
    }
    _commitPoppedUndoState(
      current.copyWith(
        capturedVideoClips: nextVideos,
        trashedVideoClips: nextTrashed,
        activeRenderIdByStackId: Map<String, String>.unmodifiable(
          nextActiveMap,
        ),
        selectedRollItemId: stackId ?? current.selectedRollItemId,
        selectedVideoClipId: fallbackClip?.id,
        clearInspectedDngMetadata: true,
      ),
      remainingTopLabel,
    );
    if (target != null) {
      await _rollStore.deleteVideoClipPermanently(target, <VideoRollItem>[
        ...nextVideos,
        ...nextTrashed,
      ]);
    } else {
      await _rollStore.persistVideoRoll(<VideoRollItem>[
        ...nextVideos,
        ...nextTrashed,
      ]);
    }
    unawaited(refreshStorageBreakdown());
  }

  /// Removes a video's graded positive while preserving its original 10-bit Log
  /// master (`Remove Grade — Keep Log`), or soft-trashes a single version in a
  /// multi-version video stack while keeping sibling versions and the shared
  /// source video intact, with 1-tap `QuickUndo`.
  Future<bool> removeVideoClipRenderById(String clipId) async {
    final trimmed = clipId.trim();
    if (trimmed.isEmpty) {
      return false;
    }
    final cur = _currentStateOrNull;
    if (cur == null) {
      return false;
    }
    final clip = cur.capturedVideoClips
        .where((c) => c.id == trimmed)
        .firstOrNull;
    if (clip == null || clip.isDeveloping) {
      return false;
    }
    final siblings = cur.capturedVideoClips
        .where((c) => c.effectiveStackId == clip.effectiveStackId)
        .toList(growable: false);
    if (siblings.length > 1) {
      await trashVideoClipById(trimmed);
      return true;
    }
    if (!clip.is10BitLog || clip.developedVideoPath == null) {
      return false;
    }
    final rawPoster = clip.rawLogPosterBmpBytes;
    final ungradedPoster = clip.ungradedPosterBmpBytes;
    final nextPoster = (ungradedPoster != null && ungradedPoster.isNotEmpty)
        ? ungradedPoster
        : ((rawPoster != null && rawPoster.isNotEmpty)
              ? rawPoster
              : clip.posterBmpBytes);
    final banner = _pushPhotoLookOrFrameQuickUndo(
      label:
          '${StringConstants.undoLabelRemovedVideoGradePrefix}${clip.id}${StringConstants.undoLabelKeptLogSuffix}',
      previousVideo: clip,
      needsArchiveRedevelop: false,
    );
    final updatedVideos = <VideoRollItem>[
      for (final c in cur.capturedVideoClips)
        c.id == trimmed
            ? c.copyWith(
                clearDevelopedVideoPath: true,
                clearPendingDevelopJobId: true,
                clearDevelopProgress: true,
                clearDevelopError: true,
                posterBmpBytes: nextPoster,
                isPlayingInline: false,
              )
            : c,
    ];
    _commitTrashOrUndoState(
      cur.copyWith(
        capturedVideoClips: updatedVideos,
        quickUndoBanner: banner,
        quickUndoStackLabel: banner.label,
        captureStatus: CaptureStatusSucceeded(
          summary:
              '${StringConstants.undoLabelRemovedVideoGradePrefix}${clip.id}${StringConstants.undoLabelKeptLogSuffix}',
          processingTimeMs: 0.0,
        ),
      ),
    );
    await _rollStore.persistVideoRoll(<VideoRollItem>[
      ...updatedVideos,
      ...cur.trashedVideoClips,
    ]);
    unawaited(refreshStorageBreakdown());
    return true;
  }

  /// Moves every sibling version in a video [stackId] to `trashedVideoClips`
  /// with a single 1-tap `QuickUndo` entry.
  Future<void> trashEntireVideoStackById(String stackId) async {
    final trimmed = stackId.trim();
    if (trimmed.isEmpty) {
      return;
    }
    final current = _currentState;
    final members = current.capturedVideoClips
        .where((c) => c.effectiveStackId == trimmed)
        .toList(growable: false);
    if (members.isEmpty) {
      return;
    }
    if (members.length == 1) {
      await trashVideoClipById(members.single.id);
      return;
    }
    if (current.filmLabGradesSelectedPhoto &&
        current.selectedVideoClip?.effectiveStackId == trimmed) {
      finishPhotoEdit(keepChanges: false, returnTo: current.activeWorkspace);
    }
    for (final m in members) {
      if (m.isDeveloping) {
        await cancelVideoDevelop(m.id);
      }
    }
    final postState = _currentStateOrNull;
    if (postState == null) {
      return;
    }
    final liveMembers = postState.capturedVideoClips
        .where((c) => c.effectiveStackId == trimmed)
        .toList(growable: false);
    if (liveMembers.isEmpty) {
      return;
    }
    final removedIds = <String>{for (final m in liveMembers) m.id};
    final nowUtc = _clockNow().toUtc();
    final cleanSnapshots = <VideoRollItem>[
      for (final m in liveMembers)
        m.copyWith(clearTrashedAt: true, isPlayingInline: false),
    ];
    final trashedMembers = <VideoRollItem>[
      for (final m in cleanSnapshots)
        m.copyWith(trashedAt: nowUtc, pendingLibraryAutoSave: false),
    ];
    final nextCaptured = postState.capturedVideoClips
        .where((c) => !removedIds.contains(c.id))
        .toList(growable: false);
    final nextTrashed = <VideoRollItem>[
      ...trashedMembers,
      for (final existing in postState.trashedVideoClips)
        if (!removedIds.contains(existing.id)) existing,
    ];
    final previousActiveId = postState.activeRenderIdByStackId[trimmed];
    final selection = _resolveSelectionAfterRemovingIds(
      current: postState,
      removedIds: removedIds,
      nextCapturedRoll: postState.capturedRoll,
      nextCapturedVideos: nextCaptured,
    );
    final banner = _pushQuickUndoEntry(
      label:
          'Moved stack $trimmed (${cleanSnapshots.length} versions) to Trash',
      actionKind: QuickUndoActionKind.trashVideo,
      videoSnapshot: cleanSnapshots.first,
      batchTrashedVideos: cleanSnapshots,
      previousActiveRenderId: previousActiveId,
    );
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    _commitTrashOrUndoState(
      _applySelectionAndBanner(
        postState.copyWith(
          capturedVideoClips: nextCaptured,
          trashedVideoClips: nextTrashed,
        ),
        selection: selection,
        banner: banner,
      ),
    );
    _ensureSelectedPhotoPreviewLoaded(selection.newlySelectedPhoto);
    await _rollStore.persistVideoRoll(<VideoRollItem>[
      ...nextCaptured,
      ...nextTrashed,
    ]);
  }

  /// Exports the untouched original 10-bit Log `.mp4` master (`clip.videoFilePath`)
  /// of the selected (or [clipId]) video clip to the system library / downloads
  /// with a `_LOG` filename suffix, leaving the graded positive untouched.
  Future<String?> exportSelectedVideoLogMaster({String? clipId}) async {
    final targetId = (clipId ?? _currentState.selectedVideoClip?.id ?? '')
        .trim();
    final clip = targetId.isEmpty
        ? null
        : _currentState.capturedVideoClips
              .where((c) => c.id == targetId)
              .firstOrNull;
    if (clip == null || !clip.hasLogMaster) {
      _setState(
        _currentState.copyWith(
          captureStatus: const CaptureStatusFailed(
            errorMessage: FilmicDarkroomStrings.darkroomShareLogFailed,
          ),
        ),
      );
      return null;
    }
    final sourcePath = clip.videoFilePath.trim();
    final baseStem = clip.effectiveExportBasename.replaceFirst(
      _trailingRenderVariantSuffixPattern,
      '',
    );
    final logStem = AppConstants.safeFileStem(
      '$baseStem$_logMasterExportSuffix',
    );
    final defaultMime = sourcePath.toLowerCase().endsWith(_movSuffix)
        ? _quicktimeMime
        : _mp4Mime;
    try {
      final webBlob = kIsWeb
          ? await _recipeIo.readWebVideoBlob(sourcePath, clipId: clip.id)
          : null;
      final result = await _systemPhotoLibraryService.saveVideoWithMetadata(
        basename: logStem,
        stem: logStem,
        videoPath: sourcePath,
        videoBytes: webBlob?.bytes,
        mimeType: (webBlob != null && webBlob.mimeType.isNotEmpty)
            ? webBlob.mimeType
            : defaultMime,
        capturedAtEpochMs: clip.capturedAt.millisecondsSinceEpoch,
      );
      final savedLocation =
          result.savedVideoLocation ?? result.destinationFolder;
      _setState(
        _currentState.copyWith(
          captureStatus: CaptureStatusSucceeded(
            summary:
                '${FilmicDarkroomStrings.darkroomSavedLogVideoPrefix}$logStem'
                '${FilmicDarkroomStrings.darkroomSavedVideoToInfix}$savedLocation',
            processingTimeMs: AppConstants.defaultExportProcessingTimeMs,
          ),
        ),
      );
      return savedLocation;
    } on Object catch (err) {
      _reportIoError('exportSelectedVideoLogMaster', err);
      return null;
    }
  }

  /// Alias for [shareSelectedVideoLogMaster] scrubbing privacy metadata when enabled.
  Future<bool> shareLogVideo({String? clipId}) =>
      shareSelectedVideoLogMaster(clipId: clipId);

  /// Shares the original 10-bit Log `.mp4`/`.mov` master (`clip.videoFilePath`)
  /// via the native Share Sheet with a `<stem>_LOG.<ext>` filename, scrubbing
  /// GPS/XMP/timestamps into temporary staging when `stripMetadataOnShare` is on.
  Future<bool> shareSelectedVideoLogMaster({String? clipId}) async {
    final targetId = (clipId ?? _currentState.selectedVideoClip?.id ?? '')
        .trim();
    final clip = targetId.isEmpty
        ? null
        : _currentState.capturedVideoClips
              .where((c) => c.id == targetId)
              .firstOrNull;
    if (clip == null || !clip.hasLogMaster) {
      return false;
    }
    final logPath = clip.videoFilePath.trim();
    final ext = logPath.toLowerCase().endsWith(AppConstants.movFileExtension)
        ? AppConstants.movFileExtension
        : AppConstants.mp4FileExtension;
    final baseStem = clip.effectiveExportBasename.replaceFirst(
      _trailingRenderVariantSuffixPattern,
      '',
    );
    final fileName =
        '${AppConstants.safeFileStem('$baseStem$_logMasterExportSuffix')}$ext';
    return _shareSingleVideoFile(
      sourcePath: logPath,
      clipId: clip.id,
      displayFileName: fileName,
    );
  }

  VideoRollItem? _findLogVideoClip(String? clipId) {
    if (clipId != null) {
      final byId = _findVideoClip(clipId);
      if (byId != null && byId.is10BitLog) {
        return byId;
      }
    }
    final selected = _currentState.selectedVideoClip;
    if (selected != null && selected.is10BitLog) {
      return selected;
    }
    for (final candidate in _currentState.capturedVideoClips) {
      if (candidate.is10BitLog) {
        return candidate;
      }
    }
    return null;
  }

  HardwareLogSource _resolveEffectiveLogSource([
    HardwareLogSource? preferred,
    String? labelOverride,
  ]) {
    if (preferred != null && preferred != HardwareLogSource.none) {
      return preferred;
    }
    final capsSource = _currentState.hardwareCapabilities.supportedLogSource;
    if (capsSource != HardwareLogSource.none) {
      return capsSource;
    }
    return _resolveHardwareLogSource(
      labelOverride ?? _currentState.logSourceLabel,
    );
  }

  /// Resolves the hardware log source from a label string (`S13.3`).
  static HardwareLogSource _resolveHardwareLogSource(String label) {
    final lower = label.toLowerCase();
    if (lower.contains('apple')) {
      return HardwareLogSource.appleLog;
    }
    if (lower.contains('hlg')) {
      return HardwareLogSource.hlg10;
    }
    return HardwareLogSource.filmicLogFromRaw;
  }
}

typedef _StoppedVideoClipData = ({
  int width,
  int height,
  int fps,
  String videoFilePath,
  VideoClipFileStatus fileStatus,
  String? xmpSidecarPath,
  Duration recordedDuration,
  int recordedDroppedFrames,
  int orientationDegrees,
  Uint8List posterBmpBytes,
  bool is10BitLog,
  HardwareLogSource logSource,
});
