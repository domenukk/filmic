part of 'filmic_controller.dart';

String Function() _buildBlendCubeLutStrengthTask(
  String rawCubeText,
  double strength,
) =>
    () => blendCubeLutTextStrength(rawCubeText, strength);

/// Darkroom batch recipe Copy/Paste, Share privacy metadata stripping,
/// persistent Film Lab `.cube` LUT library + mix strength, and capability-gated
/// Pro Video & Pro Audio controls for [FilmicStudioController].
extension FilmicStudioControllerProStudioX on FilmicStudioController {
  /// Copies the selected Darkroom photo or video's Film Simulation look onto
  /// the studio clipboard for 1-tap single or batch paste across the roll.
  bool copySelectedCaptureLook() {
    final selectedClip = _currentState.selectedVideoClip;
    if (selectedClip != null) {
      final preset = _currentState.filmStockCatalog.firstWhere(
        (p) => p.id == selectedClip.stockId,
        orElse: () => _bridge.presetForStock(selectedClip.stockId),
      );
      final look = CopiedDarkroomLook(
        recipe: selectedClip.recipeSnapshot,
        stockId: selectedClip.stockId,
        label: preset.name,
        savedCubeLutId: selectedClip.savedCubeLutId,
        customLutMixStrength: selectedClip.customLutMixStrength,
      );
      _setState(
        _currentState.copyWith(
          copiedDarkroomLook: look,
          captureStatus: CaptureStatusSucceeded(
            summary: 'Copied look "${look.label}"',
            processingTimeMs: AppConstants.nominalLutProcessingTimeMs,
          ),
        ),
      );
      return true;
    }
    final selected = _currentState.selectedCapture;
    if (selected == null) {
      return false;
    }
    final look = CopiedDarkroomLook(
      recipe: selected.recipeSnapshot,
      stockId: selected.stockPreset.id,
      label: selected.stockPreset.name,
      savedCubeLutId: selected.savedCubeLutId,
      customLutMixStrength: selected.customLutMixStrength,
    );
    _setState(
      _currentState.copyWith(
        copiedDarkroomLook: look,
        captureStatus: CaptureStatusSucceeded(
          summary: 'Copied look "${look.label}"',
          processingTimeMs: AppConstants.nominalLutProcessingTimeMs,
        ),
      ),
    );
    return true;
  }

  /// Pastes [FilmicStudioState.copiedDarkroomLook] onto the currently selected
  /// Darkroom photo or video clip while preserving its source RAW/Log settings
  /// and keeping the live camera's `.cube` LUT cleanly isolated.
  ///
  /// When [categories] is provided, only the chosen [RecipeCopyCategory] groups
  /// are applied (selective sync).
  Future<bool> pasteLookToSelectedCapture({
    Set<RecipeCopyCategory>? categories,
  }) async {
    final copied = _currentState.copiedDarkroomLook;
    if (copied == null) {
      return false;
    }
    final selectedClip = _currentState.selectedVideoClip;
    if (selectedClip != null) {
      final stock = _currentState.filmStockCatalog.firstWhere(
        (p) => p.id == copied.stockId,
        orElse: () => _bridge.presetForStock(copied.stockId),
      );
      final rawTarget = categories == null
          ? copied.recipe.applyFilmSimPreservingRawDevelop(
              selectedClip.recipeSnapshot,
            )
          : selectedClip.recipeSnapshot.mergeSelectiveLookFrom(
              copied.recipe,
              categories,
            );
      final targetRecipe = _bridge.sanitize(
        rawTarget.withoutRangeIsolationPreview(),
      );
      return _applyIsolatedLookToVideoClip(
        clip: selectedClip,
        stock: stock,
        recipe: targetRecipe,
        savedCubeLutId: copied.savedCubeLutId,
        customLutMixStrength: copied.customLutMixStrength,
        undoLabel:
            '${StringConstants.undoLabelEditedPrefix}${selectedClip.id} (${stock.name})',
      );
    }
    final targetRecord = _currentState.selectedCapture;
    if (targetRecord == null) {
      return false;
    }
    final undoBanner = _pushPhotoLookOrFrameQuickUndo(
      label:
          '${StringConstants.undoLabelEditedPrefix}${targetRecord.id} (${copied.label})',
      previousPhoto: targetRecord,
      needsArchiveRedevelop: true,
    );
    final count = await pasteLookToCaptures(<String>[
      targetRecord.id,
    ], categories: categories);
    if (count > 0) {
      _commitTrashOrUndoState(
        _currentState.copyWith(
          quickUndoBanner: undoBanner,
          quickUndoStackLabel: undoBanner.label,
        ),
      );
    }
    return count > 0;
  }

  Future<bool> _applyIsolatedLookToVideoClip({
    required VideoRollItem clip,
    required FilmStockPreset stock,
    required FilmRecipe recipe,
    required String? savedCubeLutId,
    required double? customLutMixStrength,
    required String undoLabel,
  }) async {
    final cameraLut = _snapshotActiveCustomLut();
    final targetLut = _resolveSavedCubeLutSnapshot(
      savedCubeLutId: savedCubeLutId,
      customLutMixStrength: customLutMixStrength,
    );
    final appliedSummary = _applyEngineCustomLutSnapshot(
      targetLut,
      context: 'applyIsolatedLookToVideoClip',
    );
    final persistedLutId = appliedSummary != null
        ? targetLut.activeSavedCubeLutId
        : null;
    final persistedMix = appliedSummary != null ? targetLut.mixStrength : null;
    final undoBanner = _pushPhotoLookOrFrameQuickUndo(
      label: undoLabel,
      previousVideo: clip,
      needsArchiveRedevelop:
          clip.fileStatus == VideoClipFileStatus.recorded &&
          clip.developedVideoPath == null &&
          !clip.isLogOnly,
    );
    _runWithImplicitRedevelopSuppressed(() {
      _updateVideoClip(
        clip.id,
        (c) => c.copyWith(
          stockId: stock.id,
          recipeSnapshot: recipe,
          pushPullStop: FilmPushPullStop.boxSpeed,
          savedCubeLutId: persistedLutId,
          clearSavedCubeLutId: persistedLutId == null,
          customLutMixStrength: persistedMix,
          clearCustomLutMixStrength: persistedMix == null,
          hasUnsavedEdits: true,
        ),
        persistToDisk: true,
      );
      _commitTrashOrUndoState(
        _currentState.copyWith(
          quickUndoBanner: undoBanner,
          quickUndoStackLabel: undoBanner.label,
        ),
      );
    });
    if (clip.fileStatus == VideoClipFileStatus.recorded &&
        _cameraService.supportsVideoDevelop) {
      final devFuture = cancelVideoDevelop(
        clip.id,
      ).then((_) => developVideoClip(clip.id));
      _restoreCameraLutAfterAsyncJob(
        devFuture,
        cameraLut,
        context: 'restoreCameraLutAfterVideoLook',
      );
      await devFuture;
    } else if (!_currentState.filmLabGradesSelectedPhoto) {
      _applyEngineCustomLutSnapshot(
        cameraLut,
        context: 'restoreCameraLutAfterVideoMetadataLook',
      );
    }
    return true;
  }

  /// Batch-applies [FilmicStudioState.copiedDarkroomLook] across all matching
  /// roll capture IDs and returns the number of re-developed captures while
  /// keeping the live camera's active `.cube` LUT uncontaminated.
  ///
  /// When [categories] is provided, only the chosen [RecipeCopyCategory] groups
  /// are merged onto each target photo (selective category sync).
  Future<int> pasteLookToCaptures(
    Iterable<String> frameIds, {
    Set<RecipeCopyCategory>? categories,
  }) async {
    final copied = _currentState.copiedDarkroomLook;
    if (copied == null) {
      return 0;
    }
    final copyLookColor =
        categories == null ||
        categories.contains(RecipeCopyCategory.filmStockAndColor);
    final stock = _currentState.filmStockCatalog.firstWhere(
      (preset) => preset.id == copied.stockId,
      orElse: () => _bridge.presetForStock(copied.stockId),
    );
    final cameraLut = _snapshotActiveCustomLut();
    final pasteLut = _resolveSavedCubeLutSnapshot(
      savedCubeLutId: copied.savedCubeLutId,
      customLutMixStrength: copied.customLutMixStrength,
    );
    final epoch = ++_lutRestoreEpoch;
    final appliedLutSummary = copyLookColor
        ? _applyEngineCustomLutSnapshot(
            pasteLut,
            context: 'pasteLookToCaptures',
            invalidatePendingRestore: false,
          )
        : null;
    final pastedLutId = appliedLutSummary != null
        ? pasteLut.activeSavedCubeLutId
        : null;
    final pastedMix = appliedLutSummary != null ? pasteLut.mixStrength : null;
    var applied = 0;
    try {
      for (final rawId in frameIds) {
        final id = rawId.trim();
        final record = _currentState.capturedRoll
            .where((r) => r.id == id)
            .firstOrNull;
        if (record == null || record.isDeveloping) {
          continue;
        }
        final rawMerged = categories == null
            ? copied.recipe.applyFilmSimPreservingRawDevelop(
                record.recipeSnapshot,
              )
            : record.recipeSnapshot.mergeSelectiveLookFrom(
                copied.recipe,
                categories,
              );
        final mergedRecipe = _sanitizeStillPhotoRecipe(
          rawMerged.withoutRangeIsolationPreview(),
        );
        await _redevelopCapture(
          captureId: record.id,
          recipe: mergedRecipe,
          stock: copyLookColor ? stock : record.stockPreset,
          updateCustomLut: copyLookColor,
          savedCubeLutId: copyLookColor ? pastedLutId : record.savedCubeLutId,
          customLutMixStrength: copyLookColor
              ? pastedMix
              : record.customLutMixStrength,
          clearEditDocument: true,
        );
        applied += 1;
      }
    } finally {
      if (_session != null &&
          _lutRestoreEpoch == epoch &&
          !_currentState.filmLabGradesSelectedPhoto) {
        _applyEngineCustomLutSnapshot(
          cameraLut,
          context: 'pasteLookToCapturesRestore',
          invalidatePendingRestore: false,
        );
      }
    }
    if (applied > 0) {
      _setState(
        _currentState.copyWith(
          captureStatus: CaptureStatusSucceeded(
            summary: applied == 1
                ? 'Pasted "${copied.label}" look'
                : 'Pasted "${copied.label}" to $applied photos',
            processingTimeMs: AppConstants.nominalLutProcessingTimeMs,
          ),
        ),
      );
    }
    return applied;
  }

  /// Sets the privacy metadata stripping policy (`Keep All`, `No GPS`, or
  /// `Strip All`) applied when sharing photos, RAW DNGs, or video clips.
  void setShareMetadataPolicy(ShareMetadataPolicy policy) {
    if (_currentState.proStudioPrefs.shareMetadataPolicy == policy) {
      return;
    }
    _setState(
      _currentState.copyWith(
        proStudioPrefs: _currentState.proStudioPrefs.copyWith(
          shareMetadataPolicy: policy,
        ),
      ),
    );
    _persistActiveCameraSession();
  }

  /// Returns whether tactile haptic feedback is currently enabled.
  bool get currentHapticsEnabled => _currentState.proStudioPrefs.hapticsEnabled;

  /// Enables or disables global tactile haptic feedback across dials, shutters,
  /// and sheet detents, persisting the choice to `studio_settings.json`.
  void setHapticsEnabled(bool enabled) {
    FilmicHapticService.instance.setEnabled(enabled);
    if (_currentState.proStudioPrefs.hapticsEnabled == enabled) {
      return;
    }
    _setState(
      _currentState.copyWith(
        proStudioPrefs: _currentState.proStudioPrefs.copyWith(
          hapticsEnabled: enabled,
        ),
      ),
    );
    if (enabled) {
      unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    }
    _persistActiveCameraSession();
  }

  /// Refreshes the Film Lab persistent `.cube` LUT library list from storage.
  void refreshSavedCubeLutLibrary() {
    try {
      final entries = _recipeIo.listSavedCubeLuts();
      _setState(_currentState.copyWith(savedCubeLuts: entries));
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: refreshSavedCubeLutLibrary skipped: $err',
      );
    }
  }

  /// Refreshes the Film Lab `.cube` LUT library off the UI isolate.
  Future<void> refreshSavedCubeLutLibraryAsync() async {
    if (_captureWorker.runsSynchronouslyInTests ||
        isNativeRustOffloadSynchronous) {
      refreshSavedCubeLutLibrary();
      return;
    }
    try {
      final entries = await _recipeIo.listSavedCubeLutsAsync();
      if (_session != null &&
          !listEquals(_currentState.savedCubeLuts, entries)) {
        _setState(_currentState.copyWith(savedCubeLuts: entries));
      }
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: refreshSavedCubeLutLibraryAsync skipped: $err',
      );
    }
  }

  /// Parses, applies off-UI-thread, and persists a custom `.cube` LUT into the
  /// Film Lab LUT library shelf so it remains one tap away across launches.
  Future<CustomLutSummary?> saveAndApplyCustomCubeLut(String cubeText) async {
    final trimmed = cubeText.trim();
    if (trimmed.isEmpty) {
      return importCustomCubeLutAsync('');
    }
    final previousLut = _snapshotActiveCustomLut();
    final mix = _currentState.proStudioPrefs.customLutMixStrength;
    final blended = blendCubeLutTextStrength(trimmed, mix);
    final summary = await importCustomCubeLutAsync(
      blended,
      rawSourceCubeText: trimmed,
      recordHistory: false,
    );
    if (summary == null || summary.latticePoints == 0) {
      return summary;
    }
    String? savedId;
    List<SavedCubeLutEntry>? updatedList;
    try {
      final saved = _recipeIo.saveCubeLutToLibrary(
        title: summary.title,
        dimension: summary.dimension,
        cubeText: trimmed,
      );
      savedId = saved.id;
      updatedList = _recipeIo.listSavedCubeLuts();
    } on Object catch (err) {
      debugPrint('FilmicStudioController: saveCubeLutToLibrary skipped: $err');
    }
    final nextLut = CustomLutSessionSnapshot(
      rawText: trimmed,
      summary: summary,
      activeSavedCubeLutId: savedId,
      mixStrength: _currentState.proStudioPrefs.customLutMixStrength,
    );
    final nextHistory = _buildCustomLutHistory(
      previousLut: previousLut,
      nextLut: nextLut,
      label: '$_customLutHistoryPrefix${summary.title}',
    );
    _setState(
      _currentState.copyWith(
        savedCubeLuts: updatedList,
        activeSavedCubeLutId: savedId,
        clearActiveSavedCubeLutId: savedId == null,
        editHistory: nextHistory,
      ),
    );
    _syncCustomCubeLutModifierFromSession(
      summary: summary,
      savedLutIdOrPath: savedId,
      mixStrength: _currentState.proStudioPrefs.customLutMixStrength,
    );
    if (!_currentState.filmLabGradesSelectedPhoto) {
      _persistActiveCameraSession();
    }
    return summary;
  }

  /// Loads a `.cube` file from disk off the UI thread, persists it into the
  /// Film Lab LUT shelf, and applies it using the active
  /// [ProStudioPreferences.customLutMixStrength].
  Future<CustomLutSummary?> saveAndApplyCustomCubeLutFromFile(
    String filePath,
  ) async {
    try {
      final rawBytes = await _recipeIo.tryReadBinaryFileAsync(filePath);
      final text = rawBytes != null
          ? utf8.decode(rawBytes)
          : _recipeIo.readTextFile(filePath);
      return await saveAndApplyCustomCubeLut(text);
    } on Object catch (err) {
      _reportIoError('saveAndApplyCustomCubeLutFromFile($filePath)', err);
      return null;
    }
  }

  /// Loads and activates a persisted `.cube` LUT entry from the Film Lab shelf.
  Future<CustomLutSummary?> applySavedCubeLut(SavedCubeLutEntry entry) async {
    try {
      final rawText = _recipeIo.readSavedCubeLutText(entry.filePath);
      final mix = _currentState.proStudioPrefs.customLutMixStrength;
      final blended = blendCubeLutTextStrength(rawText, mix);
      return await importCustomCubeLutAsync(
        blended,
        rawSourceCubeText: rawText,
        savedCubeLutId: entry.id,
      );
    } on Object catch (err) {
      _reportIoError('applySavedCubeLut(${entry.title})', err);
      return null;
    }
  }

  /// Deletes a saved `.cube` LUT entry from persistent library storage.
  void deleteSavedCubeLut(String entryId) {
    final hit = _currentState.savedCubeLuts
        .where((e) => e.id == entryId)
        .firstOrNull;
    if (hit == null) {
      return;
    }
    _recipeIo.deleteSavedCubeLut(hit.filePath);
    final stashedCamera = _cameraCustomLutBeforePhotoEdit;
    if (stashedCamera != null &&
        stashedCamera.activeSavedCubeLutId == entryId) {
      _cameraCustomLutBeforePhotoEdit = CustomLutSessionSnapshot(
        mixStrength: stashedCamera.mixStrength,
      );
    }
    final wasActive = _currentState.activeSavedCubeLutId == entryId;
    final updatedList = _recipeIo.listSavedCubeLuts();
    _setState(_currentState.copyWith(savedCubeLuts: updatedList));
    if (wasActive) {
      clearCustomCubeLut();
    }
  }

  /// Adjusts the active custom `.cube` LUT mix strength (`0.0..=1.0`), blending
  static final Expando<_LutMixCoalescer> _lutMixCoalescers =
      Expando<_LutMixCoalescer>('lutMixCoalescer');

  /// Scales the active `.cube` lattice toward identity, recording undo/redo history,
  /// and re-applying off-UI-thread with latest-wins coalescing so slider drags paint first.
  Future<void> setCustomLutMixStrength(double strength) async {
    final clamped = strength.clamp(
      ProStudioPreferences.minCustomLutMixStrength,
      ProStudioPreferences.maxCustomLutMixStrength,
    );
    if ((_currentState.proStudioPrefs.customLutMixStrength - clamped).abs() <
        LayoutConstants.fineFloatComparisonEpsilon) {
      return;
    }
    final coalescer = _lutMixCoalescers[this] ??= _LutMixCoalescer();
    coalescer.initialPreviousLut ??= _snapshotActiveCustomLut();
    _setState(
      _currentState.copyWith(
        proStudioPrefs: _currentState.proStudioPrefs.copyWith(
          customLutMixStrength: clamped,
        ),
      ),
    );
    if (_currentState.customLutSummary != null) {
      _syncCustomCubeLutModifierFromSession(
        summary: _currentState.customLutSummary,
        savedLutIdOrPath: _currentState.activeSavedCubeLutId,
        mixStrength: clamped,
      );
    }
    final rawText = _activeCustomCubeLutRawText;
    if (rawText == null ||
        rawText.isEmpty ||
        _currentState.customLutSummary == null) {
      coalescer.initialPreviousLut = null;
      if (!_currentState.filmLabGradesSelectedPhoto) {
        _persistActiveCameraSession();
      }
      return;
    }
    coalescer.targetRawText = rawText;
    coalescer.pendingStrength = clamped;
    await (coalescer.activeDrain ??= () async {
      try {
        while (coalescer.pendingStrength != null) {
          final nextStrength = coalescer.pendingStrength!;
          coalescer.pendingStrength = null;
          if (!_captureWorker.runsSynchronouslyInTests) {
            await Future<void>.delayed(Duration.zero);
            if (coalescer.pendingStrength != null) {
              continue;
            }
          }
          final currentRaw = _activeCustomCubeLutRawText;
          if (_session == null ||
              currentRaw == null ||
              currentRaw.isEmpty ||
              !identical(currentRaw, coalescer.targetRawText)) {
            break;
          }
          final blended =
              (isNativeRustOffloadSynchronous ||
                  _captureWorker.runsSynchronouslyInTests)
              ? blendCubeLutTextStrength(currentRaw, nextStrength)
              : await runNativeRustOffload(
                  _buildBlendCubeLutStrengthTask(currentRaw, nextStrength),
                );
          final mixPct = (nextStrength * 100.0).round();
          await importCustomCubeLutAsync(
            blended,
            rawSourceCubeText: currentRaw,
            preserveSavedLutId: true,
            recordHistory: false,
          );
          if (_session == null ||
              coalescer.pendingStrength != null ||
              !identical(
                _activeCustomCubeLutRawText,
                coalescer.targetRawText,
              )) {
            continue;
          }
          final prevLut = coalescer.initialPreviousLut;
          final nextLut = _snapshotActiveCustomLut();
          if (prevLut != null) {
            final nextHistory = _buildCustomLutHistory(
              previousLut: prevLut,
              nextLut: nextLut,
              label: '$_customLutMixHistoryPrefix$mixPct%',
              coalesceMixScrub: true,
            );
            if (!identical(nextHistory, _currentState.editHistory)) {
              _setState(_currentState.copyWith(editHistory: nextHistory));
            }
          }
        }
      } finally {
        coalescer.initialPreviousLut = null;
        coalescer.targetRawText = null;
        coalescer.activeDrain = null;
      }
    }());
  }

  /// Sets the capability-gated Pro Video target frame rate (`24/25/30/60 fps`)
  /// and re-locks exposure time whenever a cinema shutter angle is engaged.
  void setProVideoFrameRate(ProVideoFrameRate rate) {
    if (_currentState.proStudioPrefs.proVideoFrameRate == rate) {
      return;
    }
    final angle = _currentState.proStudioPrefs.proVideoShutterAngle;
    final lockedShutter = angle.shutterSpeedSecondsFor(rate.fps);
    _setState(
      _currentState.copyWith(
        proStudioPrefs: _currentState.proStudioPrefs.copyWith(
          proVideoFrameRate: rate,
        ),
      ),
    );
    if (lockedShutter != null && _currentState.canControlShutterSpeed) {
      setShutterSpeed(lockedShutter);
    }
    _persistActiveCameraSession();
    if (_currentState.captureMode == CaptureMode.video) {
      unawaited(_syncNativeVideoMode());
    }
  }

  /// Sets the rotary cinema shutter-angle lock (`Auto`, `90°`, `180°`, `270°`, `360°`)
  /// and pushes the updated exposure lock to the active video preview session.
  void setProVideoShutterAngle(ProVideoShutterAngle angle) {
    if (_currentState.proStudioPrefs.proVideoShutterAngle == angle) {
      return;
    }
    final fps = _currentState.proStudioPrefs.proVideoFrameRate.fps;
    final lockedShutter = angle.shutterSpeedSecondsFor(fps);
    _setState(
      _currentState.copyWith(
        proStudioPrefs: _currentState.proStudioPrefs.copyWith(
          proVideoShutterAngle: angle,
        ),
      ),
    );
    if (lockedShutter != null && _currentState.canControlShutterSpeed) {
      setShutterSpeed(lockedShutter);
    } else if (!angle.isLocked) {
      setAutoExposure(true);
    }
    _persistActiveCameraSession();
    if (_currentState.captureMode == CaptureMode.video) {
      unawaited(_syncNativeVideoMode());
    }
  }

  /// Sets the capability-gated video stabilization preference (`Off`, `OIS`, `EIS`)
  /// and pushes it immediately to the active native video preview session.
  void setVideoStabilizationMode(VideoStabilizationMode mode) {
    if (_currentState.proStudioPrefs.videoStabilizationMode == mode) {
      return;
    }
    _setState(
      _currentState.copyWith(
        proStudioPrefs: _currentState.proStudioPrefs.copyWith(
          videoStabilizationMode: mode,
        ),
      ),
    );
    _persistActiveCameraSession();
    if (_currentState.captureMode == CaptureMode.video) {
      unawaited(_syncNativeVideoMode());
    }
  }

  /// Switches the microphone input signal path between `Standard` and `Unprocessed` (`RAW`).
  void setProAudioInputMode(ProAudioInputMode mode) {
    if (_currentState.proStudioPrefs.proAudioInputMode == mode) {
      return;
    }
    _setState(
      _currentState.copyWith(
        proStudioPrefs: _currentState.proStudioPrefs.copyWith(
          proAudioInputMode: mode,
        ),
      ),
    );
    _persistActiveCameraSession();
  }

  /// Updates the live tabular dBFS VU meter telemetry during video monitoring/recording.
  void updateLiveAudioTelemetry(LiveAudioLevelTelemetry telemetry) {
    if (_currentState.liveAudioTelemetry == telemetry) {
      return;
    }
    _setState(_currentState.copyWith(liveAudioTelemetry: telemetry));
  }
}

final class _LutMixCoalescer {
  CustomLutSessionSnapshot? initialPreviousLut;
  String? targetRawText;
  double? pendingStrength;
  Future<void>? activeDrain;
}
