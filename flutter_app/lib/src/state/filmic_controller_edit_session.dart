part of 'filmic_controller.dart';

/// Darkroom edit sessions: opening a photo or video in Film Lab, committing
/// or reverting the edit, and stashing/restoring the live camera look.
extension FilmicStudioControllerEditSessionX on FilmicStudioController {
  /// Applies sanitized [recipe] / [stockId] onto [base] without mutating global
  /// Rust `ACTIVE_RECIPE` or emitting an intermediate state transition.
  FilmicStudioState _withEditorLook(
    FilmicStudioState base, {
    required FilmRecipe recipe,
    required FilmStockId stockId,
    FrbPhotoEditDocument? editDocument,
    bool? modifiersBypassed,
  }) {
    final sanitized = _bridge.sanitize(recipe);
    return base.copyWith(
      activeStockId: stockId,
      activeRecipe: sanitized,
      activeEditDocument: editDocument,
      clearActiveEditDocument: editDocument == null,
      modifiersBypassed: modifiersBypassed,
      toneCurveSamples: _bridge.evaluateToneCurves(sanitized),
      lastExportedDeepLink: _bridge.encodeDeepLink(sanitized),
    );
  }

  /// Atomically loads a photo/video item's look and push/pull baseline into
  /// Film Lab state without touching Rust `ACTIVE_RECIPE`.
  void _commitItemLookToEditor({
    required FilmRecipe recipe,
    required FilmStockId stockId,
    required String stockName,
    required FilmPushPullStop pushPullStop,
    required CustomLutSessionSnapshot itemLut,
    FrbPhotoEditDocument? editDocument,
    double cropFactor = LayoutConstants.unscaledCropFactor,
    bool enterFilmLab = false,
    bool resetHistory = false,
    FilmLabSection? nextSection,
  }) {
    _recipeBeforePushPull = pushPullStop == FilmPushPullStop.boxSpeed
        ? null
        : _bridge.sanitize(pushPullStop.removeFromRecipe(recipe));
    final seededHistory = EditHistoryState.seeded(
      recipe: recipe,
      stockId: stockId,
      stockName: stockName,
      pushPullStop: pushPullStop,
      cropFactor: cropFactor,
      customLut: itemLut,
    );
    final base = _currentState.copyWith(
      filmLabGradesSelectedPhoto: enterFilmLab
          ? true
          : _currentState.filmLabGradesSelectedPhoto,
      holdingOriginalCompare: enterFilmLab
          ? false
          : _currentState.holdingOriginalCompare,
      splitCompareBaseline: enterFilmLab
          ? SplitCompareBaseline.ungradedSource
          : _currentState.splitCompareBaseline,
      activePushPullStop: pushPullStop,
      customLutSummary: itemLut.summary,
      clearCustomLutSummary: itemLut.summary == null,
      activeSavedCubeLutId: itemLut.activeSavedCubeLutId,
      clearActiveSavedCubeLutId: itemLut.activeSavedCubeLutId == null,
      proStudioPrefs: _currentState.proStudioPrefs.copyWith(
        customLutMixStrength: itemLut.mixStrength,
      ),
      editHistory:
          (!enterFilmLab &&
              !resetHistory &&
              _currentState.editHistory.entries.isNotEmpty)
          ? _currentState.editHistory.withIndex(0)
          : seededHistory,
      activeWorkspace: enterFilmLab
          ? WorkspaceTab.filmLab
          : _currentState.activeWorkspace,
      activeFilmLabSection: nextSection ?? _currentState.activeFilmLabSection,
    );
    _setState(
      _withEditorLook(
        base,
        recipe: recipe,
        stockId: stockId,
        editDocument: editDocument,
        modifiersBypassed: false,
      ),
    );
  }

  /// Starts (enabled) or ends (disabled, keeping changes) photo editing while
  /// staying in [FilmLabWorkspace].
  void setFilmLabGradesSelectedPhoto(bool enabled) {
    if (_currentState.filmLabGradesSelectedPhoto == enabled) {
      return;
    }
    if (enabled) {
      openSelectedPhotoInFilmLab();
    } else {
      finishPhotoEdit(
        keepChanges: true,
        returnTo: _currentState.activeWorkspace,
      );
    }
  }

  /// Active live-camera [FilmRecipe] stashed while editing a selected photo/video in Film Lab.
  FilmRecipe? get stashedCameraLookRecipe =>
      _currentState.filmLabGradesSelectedPhoto
      ? _cameraRecipeBeforePhotoEdit
      : null;

  /// Pre-edit preview bitmap for [captureId] captured when the Film Lab session opened.
  Uint8List? entryEditCompareBytesForPhoto(String captureId) {
    final before = _photoRecordBeforeEdit;
    if (before == null || before.id != captureId) {
      return null;
    }
    final bytes = before.summary.previewBmpBytes;
    return bytes.isNotEmpty ? bytes : null;
  }

  /// Pre-edit poster bitmap for [clipId] captured when the Film Lab session opened.
  Uint8List? entryEditCompareBytesForVideo(String clipId) {
    final before = _videoClipBeforeEdit;
    if (before == null || before.id != clipId) {
      return null;
    }
    final bytes = before.posterBmpBytes;
    return bytes.isNotEmpty ? bytes : null;
  }

  /// True when the active Film Lab session has a cached entry-edit frame to A/B against.
  bool get canToggleSplitCompareBaseline {
    if (!_currentState.filmLabGradesSelectedPhoto) {
      return false;
    }
    final video = _currentState.selectedVideoClip;
    if (video != null) {
      return entryEditCompareBytesForVideo(video.id) != null;
    }
    final photo = _currentState.selectedCapture;
    return photo != null && entryEditCompareBytesForPhoto(photo.id) != null;
  }

  /// Cycles Film Lab's A/B "Before" side between ungraded source (`RAW`/`LOG`)
  /// and the saved look from when the active edit session opened.
  void toggleSplitCompareBaseline() {
    if (!canToggleSplitCompareBaseline) {
      return;
    }
    _setState(
      _currentState.copyWith(
        splitCompareBaseline: _currentState.splitCompareBaseline.toggled,
      ),
    );
  }

  /// Applies the stashed live-camera stock & recipe to the photo/video currently being edited in Film Lab.
  void applyStashedCameraLookInFilmLab() {
    if (!_currentState.filmLabGradesSelectedPhoto) {
      return;
    }
    final stashedRecipe = _cameraRecipeBeforePhotoEdit;
    final stashedStock = _cameraStockBeforePhotoEdit;
    final stashedLut = _cameraCustomLutBeforePhotoEdit;
    if (stashedRecipe == null) {
      return;
    }
    if (stashedStock != null && stashedStock != _currentState.activeStockId) {
      selectFilmStock(stashedStock);
    }
    updateRecipe(
      _currentState.selectedVideoClip == null
          ? _sanitizeStillPhotoRecipe(stashedRecipe)
          : stashedRecipe,
    );
    if (stashedLut != null && stashedLut.hasActiveLut) {
      final prevLut = _snapshotActiveCustomLut();
      final applied = _applyEngineCustomLutSnapshot(
        stashedLut,
        context: 'applyStashedCameraLookInFilmLab',
      );
      if (applied != null) {
        final nextLut = stashedLut.copyWith(summary: applied);
        final nextHist = _buildCustomLutHistory(
          previousLut: prevLut,
          nextLut: nextLut,
          label: '$_customLutHistoryPrefix${applied.title}',
        );
        _setState(
          _currentState.copyWith(
            customLutSummary: applied,
            activeSavedCubeLutId: nextLut.activeSavedCubeLutId,
            clearActiveSavedCubeLutId: nextLut.activeSavedCubeLutId == null,
            proStudioPrefs: _currentState.proStudioPrefs.copyWith(
              customLutMixStrength: nextLut.mixStrength,
            ),
            editHistory: nextHist,
          ),
        );
        _refreshViewfinder();
      }
    }
  }

  /// Opens the selected Darkroom photo or video clip in [FilmLabWorkspace] for editing.
  ///
  /// The editor is loaded with the item's own recipe and stock (not the
  /// camera's), and the camera look is stashed and restored when the session
  /// ends via [finishPhotoEdit] (Done, back, or switching workspace).
  void openSelectedPhotoInFilmLab() {
    final selectedVideo = _currentState.selectedVideoClip;
    final videoClip = selectedVideo == null
        ? null
        : (_currentState.capturedVideoClips
                  .where((c) => c.id == selectedVideo.id)
                  .firstOrNull ??
              (selectedVideo.isStacked
                  ? selectedVideo.copyWith()
                  : selectedVideo));
    final selected = videoClip == null ? _currentState.selectedCapture : null;
    final capture = videoClip != null
        ? null
        : ((selected != null && !selected.isDeveloping)
              ? selected
              : _currentState.capturedRoll.firstOrNull);
    if (capture == null && videoClip == null) {
      return;
    }
    if (_currentState.focusExposureHud.isMfDialActive ||
        _currentState.focusExposureHud.activeLoupe !=
            FocusLoupeMagnification.off ||
        _peakingSensitivityBeforeLoupe != null) {
      endManualFocusGesture();
    }
    if (!_currentState.filmLabGradesSelectedPhoto) {
      _cameraRecipeBeforePhotoEdit = _currentState.activeRecipe;
      _cameraStockBeforePhotoEdit = _currentState.activeStockId;
      _cameraEditDocumentBeforePhotoEdit = _flushedActiveEditDocument();
      _clearDeferredEditDocResyncTracking();
      _cameraModifiersBypassedBeforePhotoEdit = _currentState.modifiersBypassed;
      _cameraEditHistoryBeforePhotoEdit = _currentState.editHistory;
      _cameraPushPullBeforePhotoEdit = _currentState.activePushPullStop;
      _cameraRecipeBeforePushPullStashed = _recipeBeforePushPull;
      _cameraFilmSimBaselineBeforePhotoEdit = _activeFilmSimBaselineRecipe;
      _photoEditFilmSimBaselineRecipe = null;
      _cameraHasManualEvOverrideBeforePhotoEdit =
          _currentState.hasManualEvOverride;
      _cameraHasManualWbOverrideBeforePhotoEdit =
          _currentState.hasManualWbOverride;
      _cameraCustomLutBeforePhotoEdit = _snapshotActiveCustomLut();
      _photoRecordBeforeEdit = capture;
      _videoClipBeforeEdit = videoClip;
    } else if (_photoRecordBeforeEdit?.id != capture?.id ||
        _videoClipBeforeEdit?.id != videoClip?.id) {
      _clearEncodedPhotoPreviewCache();
      _clearDeferredEditDocResyncTracking();
      _photoEditFilmSimBaselineRecipe = null;
      _photoRecordBeforeEdit = capture;
      _videoClipBeforeEdit = videoClip;
      _cachedUngradedPreviewId = null;
      _cachedUngradedPreviewBytes = null;
    }
    final nextSection =
        _currentState.activeFilmLabSection == FilmLabSection.filmStocks
        ? FilmLabSection.toneCurves
        : _currentState.activeFilmLabSection;
    if (capture != null) {
      if (_activeDngPreviewSessionCaptureId != null &&
          _activeDngPreviewSessionCaptureId != capture.id) {
        _closeActiveDngPreviewSession();
      }
      if (!capture.summary.hasNegative &&
          capture.developed.hasInMemoryUngradedPreview &&
          _cachedUngradedPreviewId != capture.id) {
        _cachedUngradedPreviewId = capture.id;
        _cachedUngradedPreviewBytes = capture.developed.ungradedBmpBytes;
      }
      _activeDngUngradedFramingSignature =
          capture.developed.hasInMemoryUngradedPreview
          ? _previewFramingSignature(
              capture.id,
              capture.showFullNegative
                  ? capture.recipeSnapshot.copyWith(
                      framingMask: FramingAspectRatio.openGate.toRust(),
                    )
                  : capture.recipeSnapshot,
              capture.showFullNegative
                  ? LayoutConstants.unscaledCropFactor
                  : capture.cropFactor,
            )
          : null;
      final captureLut = _activateItemCustomLutForEdit(
        savedCubeLutId: capture.savedCubeLutId,
        customLutMixStrength: capture.customLutMixStrength,
        context: 'openPhotoInFilmLab',
      );
      final cleanCaptureRecipe = _sanitizeStillPhotoRecipe(
        capture.recipeSnapshot,
      );
      _commitItemLookToEditor(
        recipe: cleanCaptureRecipe,
        stockId: capture.stockPreset.id,
        stockName: capture.stockPreset.name,
        pushPullStop: capture.pushPullStop,
        itemLut: captureLut,
        editDocument: capture.editDocument,
        cropFactor: capture.cropFactor,
        enterFilmLab: true,
        nextSection: nextSection,
      );
      if (!capture.hasLoadedPreview || _needsManifestScopesHydration(capture)) {
        unawaited(ensureCapturePreviewLoaded(capture.id));
      }
      return;
    }
    final clip = videoClip!;
    _closeActiveDngPreviewSession();
    final clipLut = _activateItemCustomLutForEdit(
      savedCubeLutId: clip.savedCubeLutId,
      customLutMixStrength: clip.customLutMixStrength,
      context: 'openVideoInFilmLab',
    );
    final clipStockPreset = _bridge.presetForStock(clip.stockId);
    _commitItemLookToEditor(
      recipe: clip.recipeSnapshot,
      stockId: clip.stockId,
      stockName: clipStockPreset.name,
      pushPullStop: clip.pushPullStop,
      itemLut: clipLut,
      enterFilmLab: true,
      nextSection: nextSection,
    );
    _gradeInteractiveVideoPreview(clip, suppressKeyframeWriteback: true);
    unawaited(hydrateVideoScrubFramesForEdit(clip.id));
    final sourcePath = clip.videoFilePath.trim().isNotEmpty
        ? clip.videoFilePath
        : (clip.developedVideoPath ?? '');
    if (_cameraService.supportsVideoDevelop &&
        clip.fileStatus == VideoClipFileStatus.recorded &&
        sourcePath.trim().isNotEmpty) {
      _enqueueCoalescedExactFrameDecode(
        clipId: clip.id,
        videoPath: sourcePath,
        timeMs: _resolvedVideoPreviewTimeMs(clip, clip),
        exactFrame: true,
      );
    }
  }

  /// Discards unsaved slider changes of the current photo/video edit session and
  /// reloads the item's look from when editing began.
  void revertPhotoEdit() {
    if (!_currentState.filmLabGradesSelectedPhoto) {
      return;
    }
    _photoEditFilmSimBaselineRecipe = null;
    final baselineLut =
        _itemCustomLutBeforeEdit ?? CustomLutSessionSnapshot.none;
    final restoredSummary = _applyEngineCustomLutSnapshot(
      baselineLut,
      context: 'revertPhotoEdit',
    );
    final restoredLut = baselineLut.copyWith(
      summary: restoredSummary,
      clearSummary: restoredSummary == null,
      clearActiveSavedCubeLutId: restoredSummary == null,
    );
    final original = _photoRecordBeforeEdit;
    if (original != null) {
      _photoPreviewGeneration++;
      _commitItemLookToEditor(
        recipe: _sanitizeStillPhotoRecipe(original.recipeSnapshot),
        stockId: original.stockPreset.id,
        stockName: original.stockPreset.name,
        pushPullStop: original.pushPullStop,
        itemLut: restoredLut,
        editDocument: original.editDocument,
        cropFactor: original.cropFactor,
        resetHistory: true,
      );
      _replaceRollRecord(original);
      if (!original.hasLoadedPreview ||
          _needsManifestScopesHydration(original)) {
        unawaited(ensureCapturePreviewLoaded(original.id));
      }
      return;
    }
    final originalClip = _videoClipBeforeEdit;
    if (originalClip != null) {
      _photoPreviewGeneration++;
      final stockPreset = _bridge.presetForStock(originalClip.stockId);
      _commitItemLookToEditor(
        recipe: originalClip.recipeSnapshot,
        stockId: originalClip.stockId,
        stockName: stockPreset.name,
        pushPullStop: originalClip.pushPullStop,
        itemLut: restoredLut,
        resetHistory: true,
      );
      _updateVideoClip(originalClip.id, (_) => originalClip);
    }
  }

  void _replaceRollRecord(CapturedFrameRecord record) {
    final idx = _currentState.capturedRoll.indexWhere((r) => r.id == record.id);
    if (idx < 0) {
      return;
    }
    final previous = _currentState.capturedRoll[idx];
    QuickUndoBannerState? fullNegativeUndoBanner;
    String? fullNegativeStackLabel;
    if (!_currentState.filmLabGradesSelectedPhoto &&
        previous.showFullNegative != record.showFullNegative) {
      fullNegativeUndoBanner = _pushPhotoLookOrFrameQuickUndo(
        label: record.showFullNegative
            ? '${StringConstants.undoLabelFullNegativePrefix}${record.id}'
            : '${StringConstants.undoLabelCroppedFramePrefix}${record.id}',
        previousPhoto: previous,
        needsArchiveRedevelop: false,
        coalesceRedevelopForFrameId: record.id,
      );
      fullNegativeStackLabel = fullNegativeUndoBanner.label;
    }
    final updatedRoll = List<CapturedFrameRecord>.of(_currentState.capturedRoll)
      ..[idx] = record;
    _setState(
      _currentState.copyWith(
        capturedRoll: updatedRoll,
        quickUndoBanner: fullNegativeUndoBanner,
        quickUndoStackLabel: fullNegativeStackLabel,
      ),
    );
  }

  /// Ends the photo edit session: restores the camera look, leaves photo mode,
  /// and navigates to [returnTo].
  ///
  /// With [keepChanges], the edited look is committed by redeveloping the
  /// full-resolution negative once (skipped when nothing changed); otherwise
  /// the photo is restored to how it was when editing began.
  void finishPhotoEdit({
    required bool keepChanges,
    WorkspaceTab returnTo = WorkspaceTab.darkroom,
  }) {
    _fullResRedevelopDebounceTimer?.cancel();
    _pendingPhotoPreviewGrade = false;
    _photoPreviewGeneration++;
    if (!_currentState.filmLabGradesSelectedPhoto) {
      _setState(_currentState.copyWith(activeWorkspace: returnTo));
      return;
    }
    final original = _photoRecordBeforeEdit;
    final originalClip = _videoClipBeforeEdit;
    final currentPhoto = original != null
        ? _currentState.capturedRoll
              .where((r) => r.id == original.id)
              .firstOrNull
        : null;
    final currentClip = originalClip != null
        ? _currentState.capturedVideoClips
              .where((c) => c.id == originalClip.id)
              .firstOrNull
        : null;
    final cleanActiveRecipe = _currentState.activeRecipe
        .withoutRangeIsolationPreview();
    final editedRecipe = original != null
        ? _sanitizeStillPhotoRecipe(cleanActiveRecipe)
        : cleanActiveRecipe;
    final editedStock = _currentState.activeStockPreset;
    final editedPushPull = _currentState.activePushPullStop;
    final editedEditDocument = _flushedActiveEditDocument();
    _clearDeferredEditDocResyncTracking();
    final editedLut = _snapshotActiveCustomLut();
    final baselineLut =
        _itemCustomLutBeforeEdit ?? CustomLutSessionSnapshot.none;
    final lutChanged = _hasCustomLutChanged(baselineLut, editedLut);
    final changed = original != null
        ? (original.isRawOnly ||
              lutChanged ||
              editedStock.id != original.stockPreset.id ||
              editedPushPull != original.pushPullStop ||
              (currentPhoto != null &&
                  ((currentPhoto.cropFactor - original.cropFactor).abs() >
                          LayoutConstants.fineFloatComparisonEpsilon ||
                      currentPhoto.showFullNegative !=
                          original.showFullNegative)) ||
              !areFilmRecipesValueEqual(
                editedRecipe,
                _sanitizeStillPhotoRecipe(original.recipeSnapshot),
              ))
        : (originalClip == null ||
              originalClip.isLogOnly ||
              lutChanged ||
              editedStock.id != originalClip.stockId ||
              editedPushPull != originalClip.pushPullStop ||
              (currentClip != null &&
                  (currentClip.selectedPreviewFrameIndex !=
                          originalClip.selectedPreviewFrameIndex ||
                      currentClip.trimStartMs != originalClip.trimStartMs ||
                      currentClip.trimEndMs != originalClip.trimEndMs ||
                      (currentClip.playbackSpeed - originalClip.playbackSpeed)
                              .abs() >
                          VideoPlaybackSpeedPreset.identityEpsilon ||
                      !currentClip.reframe.approximatelyEquals(
                        originalClip.reframe,
                      ) ||
                      !_areVideoGradeKeyframesEqual(
                        currentClip.gradeKeyframes,
                        originalClip.gradeKeyframes,
                      ))) ||
              !areFilmRecipesValueEqual(
                editedRecipe,
                originalClip.recipeSnapshot,
              ));

    if (!keepChanges) {
      if (original != null) {
        if (currentPhoto != null &&
            !identical(
              currentPhoto.developed.previewBmpBytes,
              original.developed.previewBmpBytes,
            )) {
          GaplessBmpImage.evict(currentPhoto.developed.previewBmpBytes);
        }
        if (currentPhoto != null &&
            currentPhoto.developed.hasInMemoryUngradedPreview &&
            !identical(
              currentPhoto.developed.ungradedBmpBytes,
              original.developed.ungradedBmpBytes,
            )) {
          GaplessBmpImage.evict(currentPhoto.developed.ungradedBmpBytes);
        }
        _replaceRollRecord(original);
        if (!original.hasLoadedPreview ||
            _needsManifestScopesHydration(original)) {
          unawaited(ensureCapturePreviewLoaded(original.id));
        }
      } else if (originalClip != null) {
        _updateVideoClip(
          originalClip.id,
          (_) => originalClip,
          persistToDisk: true,
        );
      }
    } else if (original != null) {
      if (currentPhoto != null &&
          currentPhoto.editDocument != editedEditDocument) {
        _replaceRollRecord(
          currentPhoto.copyWith(
            editDocument: editedEditDocument,
            clearEditDocument: editedEditDocument == null,
          ),
        );
      }
      if (changed) {
        if (!identical(
          original.developed.previewBmpBytes,
          currentPhoto?.developed.previewBmpBytes,
        )) {
          GaplessBmpImage.evict(original.developed.previewBmpBytes);
        }
        if (original.developed.hasInMemoryUngradedPreview &&
            !identical(
              original.developed.ungradedBmpBytes,
              currentPhoto?.developed.ungradedBmpBytes,
            )) {
          GaplessBmpImage.evict(original.developed.ungradedBmpBytes);
        }
      }
    }
    final cameraRecipe = _cameraRecipeBeforePhotoEdit;
    final cameraStock = _cameraStockBeforePhotoEdit;
    final cameraEditDocument = _cameraEditDocumentBeforePhotoEdit;
    final cameraModifiersBypassed = _cameraModifiersBypassedBeforePhotoEdit;
    final cameraHistory = _cameraEditHistoryBeforePhotoEdit;
    final cameraPushPull =
        _cameraPushPullBeforePhotoEdit ?? FilmPushPullStop.boxSpeed;
    final restoredEvOverride = _cameraHasManualEvOverrideBeforePhotoEdit;
    final restoredWbOverride = _cameraHasManualWbOverrideBeforePhotoEdit;
    final cameraLut =
        _cameraCustomLutBeforePhotoEdit ?? CustomLutSessionSnapshot.none;
    _recipeBeforePushPull = _cameraRecipeBeforePushPullStashed;
    _activeFilmSimBaselineRecipe = _cameraFilmSimBaselineBeforePhotoEdit;
    _photoEditFilmSimBaselineRecipe = null;
    _cameraRecipeBeforePhotoEdit = null;
    _cameraStockBeforePhotoEdit = null;
    _cameraEditDocumentBeforePhotoEdit = null;
    _cameraModifiersBypassedBeforePhotoEdit = false;
    _cameraEditHistoryBeforePhotoEdit = null;
    _cameraPushPullBeforePhotoEdit = null;
    _cameraRecipeBeforePushPullStashed = null;
    _cameraFilmSimBaselineBeforePhotoEdit = null;
    _cameraHasManualEvOverrideBeforePhotoEdit = false;
    _cameraHasManualWbOverrideBeforePhotoEdit = false;
    _cameraCustomLutBeforePhotoEdit = null;
    _itemCustomLutBeforeEdit = null;
    _photoRecordBeforeEdit = null;
    _videoClipBeforeEdit = null;
    _closeActiveDngPreviewSession();
    _cachedRawNegativeId = null;
    _cachedRawNegativeBytes = null;
    _originalJpegEditCache[this] = null;
    if (original != null && _cachedUngradedPreviewId == original.id) {
      final cachedUngraded = _cachedUngradedPreviewBytes;
      _cachedUngradedPreviewId = null;
      _cachedUngradedPreviewBytes = null;
      if (cachedUngraded != null) {
        GaplessBmpImage.evict(cachedUngraded);
      }
    }
    _clearVideoEditBaselineCache();
    _clearFramedPreviewCache();
    final restoredBase = _currentState.copyWith(
      filmLabGradesSelectedPhoto: false,
      holdingOriginalCompare: false,
      splitCompareBaseline: SplitCompareBaseline.ungradedSource,
      activePushPullStop: cameraPushPull,
      activeEditDocument: cameraEditDocument,
      clearActiveEditDocument: cameraEditDocument == null,
      modifiersBypassed: cameraModifiersBypassed,
      hasManualEvOverride: restoredEvOverride,
      hasManualWbOverride: restoredWbOverride,
      customLutSummary: cameraLut.summary,
      clearCustomLutSummary: cameraLut.summary == null,
      activeSavedCubeLutId: cameraLut.activeSavedCubeLutId,
      clearActiveSavedCubeLutId: cameraLut.activeSavedCubeLutId == null,
      proStudioPrefs: _currentState.proStudioPrefs.copyWith(
        customLutMixStrength: cameraLut.mixStrength,
      ),
      editHistory: cameraHistory ?? _currentState.editHistory,
      activeWorkspace: returnTo,
    );
    _setState(
      cameraRecipe != null && cameraStock != null
          ? _withEditorLook(
              restoredBase,
              recipe: cameraRecipe,
              stockId: cameraStock,
              editDocument: cameraEditDocument,
              modifiersBypassed: cameraModifiersBypassed,
            )
          : restoredBase,
    );
    _dispatchPostEditCommitAndRestoreCameraLut(
      keepChanges: keepChanges,
      changed: changed,
      returnTo: returnTo,
      originalPhoto: original,
      currentPhoto: currentPhoto,
      originalClip: originalClip,
      editedRecipe: editedRecipe,
      editedStock: editedStock,
      editedPushPull: editedPushPull,
      editedLut: editedLut,
      cameraLut: cameraLut,
    );
  }
}
