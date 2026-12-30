part of 'filmic_controller.dart';

const int _customLutMixScrubSessionId = -9001;
const String _customLutHistoryPrefix = '3D LUT: ';
const String _customLutClearedHistoryLabel = 'Clear 3D LUT';
const String _customLutMixHistoryPrefix = 'LUT Mix ';

/// Scoped custom `.cube` 3D LUT session isolation, cold-boot LUT restoration,
/// undo/redo history synchronization, still-photo linear `logMode` sanitization,
/// and ephemeral share-staging cleanup helpers for [FilmicStudioController].
extension FilmicStudioControllerLutSessionX on FilmicStudioController {
  /// Sanitizes a still-photo [FilmRecipe] so a stale non-linear [FilmRecipe.logMode]
  /// from a video session or preset never bakes an unpreviewed flat Log curve on Save.
  /// When [alreadySanitized] is `true` and [recipe] is not already `linearScene`,
  /// clears `logMode` directly without running a redundant second FFI `sanitize`.
  FilmRecipe _sanitizeStillPhotoRecipe(
    FilmRecipe recipe, {
    bool alreadySanitized = true,
  }) => recipe.typedLogMode == SensorLogMode.linearScene
      ? recipe
      : (alreadySanitized
            ? recipe.copyWith(logMode: SensorLogMode.linearScene.toRust())
            : _bridge.sanitize(
                recipe.copyWith(logMode: SensorLogMode.linearScene.toRust()),
              ));

  /// Captures an immutable [CustomLutSessionSnapshot] of the currently active LUT.
  CustomLutSessionSnapshot _snapshotActiveCustomLut({
    FilmicStudioState? fromState,
  }) {
    final s = fromState ?? _currentState;
    final raw = _activeCustomCubeLutRawText;
    final hasRaw = raw != null && raw.trim().isNotEmpty;
    final summary = s.customLutSummary;
    final validSummary = (summary != null && summary.latticePoints > 0)
        ? summary
        : null;
    final savedId = s.activeSavedCubeLutId;
    final validSavedId = (savedId != null && savedId.trim().isNotEmpty)
        ? savedId.trim()
        : null;
    return CustomLutSessionSnapshot(
      rawText: hasRaw ? raw : null,
      summary: validSummary,
      activeSavedCubeLutId: validSavedId,
      mixStrength: s.proStudioPrefs.customLutMixStrength,
    );
  }

  /// Returns `true` when custom `.cube` LUT identity, raw lattice, or active
  /// mix strength differs between [before] and [after].
  bool _hasCustomLutChanged(
    CustomLutSessionSnapshot before,
    CustomLutSessionSnapshot after,
  ) {
    final beforeActive = before.hasActiveLut;
    final afterActive = after.hasActiveLut;
    if (beforeActive != afterActive) {
      return true;
    }
    if (!afterActive) {
      return false;
    }
    if (before.activeSavedCubeLutId != after.activeSavedCubeLutId) {
      return true;
    }
    if ((before.rawText?.trim() ?? '') != (after.rawText?.trim() ?? '')) {
      return true;
    }
    return (before.mixStrength - after.mixStrength).abs() >
        LayoutConstants.fineFloatComparisonEpsilon;
  }

  /// Loads a saved `.cube` LUT by [savedCubeLutId] into a [CustomLutSessionSnapshot],
  /// falling back cleanly to [CustomLutSessionSnapshot.none] (with diagnostic logging)
  /// when absent or deleted from storage.
  CustomLutSessionSnapshot _resolveSavedCubeLutSnapshot({
    required String? savedCubeLutId,
    required double? customLutMixStrength,
    List<SavedCubeLutEntry>? libraryEntries,
  }) {
    final mix = (customLutMixStrength != null && customLutMixStrength.isFinite)
        ? customLutMixStrength.clamp(
            ProStudioPreferences.minCustomLutMixStrength,
            ProStudioPreferences.maxCustomLutMixStrength,
          )
        : ProStudioPreferences.defaultCustomLutMixStrength;
    final cleanId = savedCubeLutId?.trim();
    if (cleanId == null || cleanId.isEmpty) {
      return CustomLutSessionSnapshot(mixStrength: mix);
    }
    final candidates = libraryEntries ?? _currentStateOrNull?.savedCubeLuts;
    var match = candidates?.where((e) => e.id == cleanId).firstOrNull;
    if (match == null) {
      try {
        final diskList = _recipeIo.listSavedCubeLuts();
        match = diskList.where((e) => e.id == cleanId).firstOrNull;
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: listSavedCubeLuts lookup for $cleanId skipped: $err',
        );
      }
    }
    final filePath = match?.filePath ?? cleanId;
    try {
      final rawText = _recipeIo.readSavedCubeLutText(filePath);
      if (rawText.trim().isEmpty) {
        return CustomLutSessionSnapshot(mixStrength: mix);
      }
      return CustomLutSessionSnapshot(
        rawText: rawText,
        activeSavedCubeLutId: match?.id ?? cleanId,
        mixStrength: mix,
      );
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: saved LUT "$cleanId" unavailable ($err); clearing LUT',
      );
      return CustomLutSessionSnapshot(mixStrength: mix);
    }
  }

  /// Clears Rust `ACTIVE_CUSTOM_LUT` on both main isolate and background worker.
  void _clearEngineCustomLut({
    required String context,
    bool invalidatePendingRestore = true,
  }) {
    if (invalidatePendingRestore) {
      _lutRestoreEpoch += 1;
    }
    final hadActiveLut =
        _engineHasActiveCustomLut || _activeCustomCubeLutRawText != null;
    _activeCustomCubeLutRawText = null;
    _engineHasActiveCustomLut = false;
    if (!hadActiveLut) {
      return;
    }
    if (RustLib.instance.initialized) {
      try {
        _bridge.parseCustomCubeLut('');
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: main-isolate LUT clear failed ($context): $err',
        );
      }
      if (kIsWeb || _captureWorker.runsSynchronouslyInTests) {
        _syncOffThreadCustomCubeLut('', context: context);
      }
    }
  }

  /// Applies [snapshot] to Rust `ACTIVE_CUSTOM_LUT` on both main and worker
  /// isolates and updates [_activeCustomCubeLutRawText], returning the active
  /// [CustomLutSummary] (or `null` when cleared).
  CustomLutSummary? _applyEngineCustomLutSnapshot(
    CustomLutSessionSnapshot snapshot, {
    required String context,
    bool invalidatePendingRestore = true,
  }) {
    if (invalidatePendingRestore) {
      _lutRestoreEpoch += 1;
    }
    var rawText = snapshot.rawText;
    if ((rawText == null || rawText.trim().isEmpty) &&
        snapshot.activeSavedCubeLutId != null &&
        snapshot.activeSavedCubeLutId!.trim().isNotEmpty) {
      rawText = _resolveSavedCubeLutSnapshot(
        savedCubeLutId: snapshot.activeSavedCubeLutId,
        customLutMixStrength: snapshot.mixStrength,
      ).rawText;
    }
    if (rawText == null || rawText.trim().isEmpty) {
      _clearEngineCustomLut(context: context, invalidatePendingRestore: false);
      return null;
    }
    if (!RustLib.instance.initialized) {
      _activeCustomCubeLutRawText = rawText;
      return snapshot.summary;
    }
    try {
      final blended = blendCubeLutTextStrength(rawText, snapshot.mixStrength);
      final summary = _bridge.parseCustomCubeLut(blended);
      if (kIsWeb || _captureWorker.runsSynchronouslyInTests) {
        _syncOffThreadCustomCubeLut(blended, context: context);
      }
      if (summary.latticePoints > 0) {
        _activeCustomCubeLutRawText = rawText;
        _engineHasActiveCustomLut = true;
        return summary;
      }
      _activeCustomCubeLutRawText = null;
      _engineHasActiveCustomLut = false;
      return null;
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: failed applying LUT snapshot ($context): $err',
      );
      _clearEngineCustomLut(
        context: '$context:fallback',
        invalidatePendingRestore: false,
      );
      return null;
    }
  }

  /// Runs [task] with [targetLut] loaded into Rust and restores [restoreLut]
  /// cleanly upon completion unless a newer LUT change intervened.
  void _restoreCameraLutAfterAsyncJob(
    Future<Object?> job,
    CustomLutSessionSnapshot cameraLut, {
    required String context,
  }) {
    final epoch = ++_lutRestoreEpoch;
    unawaited(
      job.whenComplete(() {
        if (_session == null ||
            _lutRestoreEpoch != epoch ||
            _currentStateOrNull == null ||
            _currentState.filmLabGradesSelectedPhoto) {
          return;
        }
        _applyEngineCustomLutSnapshot(
          cameraLut,
          context: context,
          invalidatePendingRestore: false,
        );
        if (_currentState.activeWorkspace == WorkspaceTab.viewfinder) {
          _refreshViewfinder();
        }
      }),
    );
  }

  /// Appends (or coalesces for mix-slider scrubs) a custom `.cube` LUT step
  /// onto [EditHistoryState].
  EditHistoryState _buildCustomLutHistory({
    required CustomLutSessionSnapshot previousLut,
    required CustomLutSessionSnapshot nextLut,
    required String label,
    bool coalesceMixScrub = false,
  }) {
    final cur = _currentState;
    if (!_hasCustomLutChanged(previousLut, nextLut)) {
      return cur.editHistory;
    }
    final seededBase = cur.editHistory.entries.isEmpty
        ? EditHistoryState.seeded(
            recipe: cur.activeRecipe,
            stockId: cur.activeStockId,
            pushPullStop: cur.activePushPullStop,
            cropFactor: _activeHistoryCropFactor,
            customLut: previousLut,
            stockName: _stockNameForId(cur.activeStockId, cur.filmStockCatalog),
          )
        : cur.editHistory;
    return seededBase.push(
      label: label,
      recipe: cur.activeRecipe,
      stockId: cur.activeStockId,
      pushPullStop: cur.activePushPullStop,
      cropFactor: _activeHistoryCropFactor,
      customLut: nextLut,
      scrubSessionId: coalesceMixScrub ? _customLutMixScrubSessionId : null,
    );
  }

  /// Synchronizes Rust `ACTIVE_CUSTOM_LUT` and state LUT fields whenever
  /// `undoEdit` / `redoEdit` / `jumpToEditHistory` moves across history steps.
  FilmicStudioState _syncCustomLutFromHistoryJump(
    FilmicStudioState? prev,
    FilmicStudioState next,
  ) {
    if (prev == null ||
        !identical(prev.editHistory.entries, next.editHistory.entries) ||
        prev.editHistory.currentIndex == next.editHistory.currentIndex) {
      return next;
    }
    final targetEntry = next.editHistory.currentEntry;
    if (targetEntry == null) {
      return next;
    }
    final targetLut = targetEntry.customLut;
    final currentLut = _snapshotActiveCustomLut(fromState: next);
    final mixDelta =
        (next.proStudioPrefs.customLutMixStrength - targetLut.mixStrength)
            .abs();
    if (!_hasCustomLutChanged(currentLut, targetLut) &&
        mixDelta <= LayoutConstants.fineFloatComparisonEpsilon &&
        next.customLutSummary == targetLut.summary &&
        next.activeSavedCubeLutId == targetLut.activeSavedCubeLutId) {
      return next;
    }
    final appliedSummary = _applyEngineCustomLutSnapshot(
      targetLut,
      context: 'editHistoryJump',
    );
    final nextSavedId = appliedSummary != null
        ? targetLut.activeSavedCubeLutId
        : null;
    return next.copyWith(
      customLutSummary: appliedSummary,
      clearCustomLutSummary: appliedSummary == null,
      activeSavedCubeLutId: nextSavedId,
      clearActiveSavedCubeLutId: nextSavedId == null,
      proStudioPrefs: next.proStudioPrefs.copyWith(
        customLutMixStrength: targetLut.mixStrength,
      ),
    );
  }

  /// Opens and applies the scoped [CustomLutSessionSnapshot] for a photo or
  /// video item being opened in Film Lab, clearing any active camera LUT when
  /// the item has none so live-camera LUTs never bleed into Darkroom edits.
  CustomLutSessionSnapshot _activateItemCustomLutForEdit({
    required String? savedCubeLutId,
    required double? customLutMixStrength,
    required String context,
  }) {
    final resolved = _resolveSavedCubeLutSnapshot(
      savedCubeLutId: savedCubeLutId,
      customLutMixStrength: customLutMixStrength,
    );
    final appliedSummary = _applyEngineCustomLutSnapshot(
      resolved,
      context: context,
    );
    final activeSnapshot = CustomLutSessionSnapshot(
      rawText: appliedSummary != null ? resolved.rawText : null,
      summary: appliedSummary,
      activeSavedCubeLutId: appliedSummary != null
          ? resolved.activeSavedCubeLutId
          : null,
      mixStrength: resolved.mixStrength,
    );
    _itemCustomLutBeforeEdit = activeSnapshot;
    return activeSnapshot;
  }

  /// Dispatches full-resolution photo or video re-development at the end of a
  /// committed Film Lab session while preserving [editedLut] until completion,
  /// then restoring [cameraLut] on both main and worker isolates.
  void _dispatchPostEditCommitAndRestoreCameraLut({
    required bool keepChanges,
    required bool changed,
    required WorkspaceTab returnTo,
    required CapturedFrameRecord? originalPhoto,
    required CapturedFrameRecord? currentPhoto,
    required VideoRollItem? originalClip,
    required FilmRecipe editedRecipe,
    required FilmStockPreset editedStock,
    required FilmPushPullStop editedPushPull,
    required CustomLutSessionSnapshot editedLut,
    required CustomLutSessionSnapshot cameraLut,
  }) {
    void restoreCameraLutNow(String context) {
      _applyEngineCustomLutSnapshot(cameraLut, context: context);
      if (returnTo == WorkspaceTab.viewfinder) {
        setShutterAnimationActive(false);
        _refreshViewfinder();
      }
    }

    if (keepChanges && changed && originalPhoto != null) {
      final stillRecipe = _sanitizeStillPhotoRecipe(editedRecipe);
      if (returnTo == WorkspaceTab.viewfinder) {
        setShutterAnimationActive(false);
      } else if (returnTo == WorkspaceTab.darkroom) {
        _registerPendingPreEditPhotoSnapshot(originalPhoto);
      }
      final savedLutId = editedLut.hasActiveLut
          ? editedLut.activeSavedCubeLutId
          : null;
      final savedMix = editedLut.hasActiveLut ? editedLut.mixStrength : null;
      final redevFuture = _redevelopCapture(
        captureId: originalPhoto.id,
        recipe: stillRecipe,
        stock: editedStock,
        pushPullStop: editedPushPull,
        cropFactor: currentPhoto?.cropFactor,
        lensFocalMm: currentPhoto?.lensFocalMm,
        ungradedBaselineCropFactor: originalPhoto.cropFactor,
        updateCustomLut: true,
        savedCubeLutId: savedLutId,
        customLutMixStrength: savedMix,
      );
      _restoreCameraLutAfterAsyncJob(
        redevFuture,
        cameraLut,
        context: 'finishPhotoEditAfterRedevelop',
      );
      return;
    }

    if (keepChanges && changed && originalClip != null) {
      final undoBanner = returnTo == WorkspaceTab.darkroom
          ? _pushPhotoLookOrFrameQuickUndo(
              label:
                  '${StringConstants.undoLabelEditedPrefix}${originalClip.id} '
                  '(${editedStock.name})',
              previousVideo: originalClip,
              needsArchiveRedevelop:
                  originalClip.fileStatus == VideoClipFileStatus.recorded &&
                  originalClip.developedVideoPath == null &&
                  !originalClip.isLogOnly,
            )
          : null;
      final savedLutId = editedLut.hasActiveLut
          ? editedLut.activeSavedCubeLutId
          : null;
      final savedMix = editedLut.hasActiveLut ? editedLut.mixStrength : null;
      _runWithImplicitRedevelopSuppressed(() {
        _updateVideoClip(
          originalClip.id,
          (c) => c.copyWith(
            stockId: editedStock.id,
            recipeSnapshot: editedRecipe,
            pushPullStop: editedPushPull,
            savedCubeLutId: savedLutId,
            clearSavedCubeLutId: savedLutId == null,
            customLutMixStrength: savedMix,
            clearCustomLutMixStrength: savedMix == null,
            hasUnsavedEdits: true,
          ),
          persistToDisk: true,
        );
        if (undoBanner != null) {
          _commitTrashOrUndoState(
            _currentState.copyWith(
              quickUndoBanner: undoBanner,
              quickUndoStackLabel: undoBanner.label,
            ),
          );
        }
      });
      if (originalClip.fileStatus == VideoClipFileStatus.recorded &&
          _cameraService.supportsVideoDevelop) {
        if (returnTo == WorkspaceTab.viewfinder) {
          setShutterAnimationActive(false);
        }
        final devFuture = cancelVideoDevelop(
          originalClip.id,
        ).then((_) => developVideoClip(originalClip.id));
        _restoreCameraLutAfterAsyncJob(
          devFuture,
          cameraLut,
          context: 'finishVideoEditAfterDevelop',
        );
        return;
      }
      restoreCameraLutNow('finishVideoEditImmediateRestore');
      return;
    }

    restoreCameraLutNow('finishPhotoEditCancelOrUnchanged');
  }

  /// Tracks and cleans up temporary privacy-scrubbed share staging files.
  void _scheduleDeferredStagedShareCleanup(String stagedPath) {
    MediaMetadataScrubber.sweepExpiredStagedShareFiles();
    if (kIsWeb ||
        stagedPath.trim().isEmpty ||
        _captureWorker.runsSynchronouslyInTests) {
      return;
    }
    late final Timer timer;
    timer = Timer(MediaMetadataScrubber.stagedShareRetention, () {
      _stagedShareCleanupTimers.remove(timer);
      MediaMetadataScrubber.deleteStagedShareFileQuietly(stagedPath);
    });
    _stagedShareCleanupTimers.add(timer);
  }

  void _commitSelectedPhotoFrameOverride(
    PhotoFrameConfig? nextConfig, {
    required bool recordQuickUndo,
    required bool requireActiveFrameForDirty,
  }) {
    final selected = _currentState.selectedCapture;
    if (selected == null || selected.isDeveloping) {
      return;
    }
    if (nextConfig == null && selected.frameConfigOverride == null) {
      return;
    }
    if (nextConfig != null &&
        (selected.frameConfigOverride == nextConfig ||
            (selected.frameConfigOverride == null &&
                frameConfigForCapture(selected) == nextConfig))) {
      return;
    }
    final rollIndex = _currentState.capturedRoll.indexWhere(
      (r) => r.id == selected.id,
    );
    if (rollIndex < 0) {
      return;
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    QuickUndoBannerState? frameUndoBanner;
    String? frameUndoStackLabel;
    if (recordQuickUndo && nextConfig != null) {
      frameUndoBanner = _pushPhotoLookOrFrameQuickUndo(
        label:
            '${StringConstants.undoLabelFramePrefix}${nextConfig.preset.label}',
        previousPhoto: selected,
        needsArchiveRedevelop: false,
      );
      frameUndoStackLabel = frameUndoBanner.label;
    }
    final markDirty =
        nextConfig == null ||
        !requireActiveFrameForDirty ||
        nextConfig.isEnabled;
    final updatedRecord = nextConfig == null
        ? selected.copyWith(
            clearFrameConfigOverride: true,
            hasUnsavedEdits: true,
          )
        : selected.copyWith(
            frameConfigOverride: nextConfig,
            hasUnsavedEdits: markDirty ? true : selected.hasUnsavedEdits,
          );
    final updatedRoll = List<CapturedFrameRecord>.of(_currentState.capturedRoll)
      ..[rollIndex] = updatedRecord;
    _clearFramedPreviewCache();
    _setState(
      _currentState.copyWith(
        capturedRoll: updatedRoll,
        quickUndoBanner: frameUndoBanner,
        quickUndoStackLabel: frameUndoStackLabel,
      ),
    );
    _syncPrintFrameModifierFromConfig(
      nextConfig ?? globalCameraPhotoFrameConfig,
    );
    unawaited(_rollStore.updateFrameSaveMetadata(updatedRecord));
  }

  void _cancelStagedShareCleanupTimers() {
    for (final timer in _stagedShareCleanupTimers) {
      timer.cancel();
    }
    _stagedShareCleanupTimers.clear();
  }
}
