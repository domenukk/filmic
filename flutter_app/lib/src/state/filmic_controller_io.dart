part of 'filmic_controller.dart';

/// `.filmic` recipe I/O, custom `.cube` LUT import, clipboard export,
/// deep-link import, and file-picker import methods for [FilmicStudioController].
extension FilmicStudioControllerIoX on FilmicStudioController {
  void _reportIoError(String contextLabel, Object err) {
    debugPrint('FilmicStudioController: $contextLabel failed: $err');
    _setState(
      _currentState.copyWith(
        captureStatus: CaptureStatusFailed(
          errorMessage: FilmicErrorSanitizer.sanitizeMessage(err),
        ),
      ),
    );
  }

  CustomLutSummary _commitCustomCubeLutSummary(
    CustomLutSummary summary, {
    required String? nextSavedCubeLutId,
    required EditHistoryState nextHistory,
  }) {
    final hasLattice = summary.latticePoints > 0;
    final effectiveSavedId = hasLattice ? nextSavedCubeLutId : null;
    _setState(
      _currentState.copyWith(
        customLutSummary: hasLattice ? summary : null,
        clearCustomLutSummary: !hasLattice,
        activeSavedCubeLutId: effectiveSavedId,
        clearActiveSavedCubeLutId: effectiveSavedId == null,
        editHistory: nextHistory,
        captureStatus: CaptureStatusSucceeded(
          summary: hasLattice
              ? 'Applied 3D LUT "${summary.title}" (${summary.dimension}³)'
              : 'Cleared custom 3D LUT; restored built-in film stock LUT',
          processingTimeMs: AppConstants.nominalLutProcessingTimeMs,
        ),
      ),
    );
    _syncCustomCubeLutModifierFromSession(
      summary: hasLattice ? summary : null,
      savedLutIdOrPath: effectiveSavedId,
      mixStrength: _currentState.proStudioPrefs.customLutMixStrength,
    );
    if (!_currentState.filmLabGradesSelectedPhoto) {
      _userModifiedCameraLookBeforeRestore = true;
      _persistActiveCameraSession();
    }
    _refreshViewfinder();
    return summary;
  }

  void _syncOffThreadCustomCubeLut(String cubeText, {required String context}) {
    final worker = _captureWorker;
    if (worker is! AuxiliaryOffThreadCaptureWorker) {
      return;
    }
    try {
      unawaited(
        worker
            .parseCustomCubeLut(cubeText)
            .then<void>(
              (_) {},
              onError: (Object err, StackTrace st) => debugPrint(
                'FilmicStudioController: off-thread LUT failed ($context): $err\n$st',
              ),
            ),
      );
    } on Object catch (err, st) {
      debugPrint(
        'FilmicStudioController: off-thread LUT failed ($context): $err\n$st',
      );
    }
  }

  String? _resolveNextSavedCubeLutId({
    required CustomLutSummary summary,
    required String? savedCubeLutId,
    required bool preserveSavedLutId,
  }) {
    if (summary.latticePoints <= 0) {
      return null;
    }
    final explicitId = savedCubeLutId?.trim();
    if (explicitId != null && explicitId.isNotEmpty) {
      return explicitId;
    }
    return preserveSavedLutId ? _currentState.activeSavedCubeLutId : null;
  }

  EditHistoryState _resolveImportedLutHistory({
    required CustomLutSessionSnapshot previousLut,
    required CustomLutSummary summary,
    required String? rawText,
    required String? nextSavedId,
    required bool recordHistory,
    required bool coalesceMixScrub,
    required String? historyLabel,
  }) {
    if (!recordHistory) {
      return _currentState.editHistory;
    }
    final hasLattice = summary.latticePoints > 0;
    final nextLut = CustomLutSessionSnapshot(
      rawText: hasLattice ? rawText : null,
      summary: hasLattice ? summary : null,
      activeSavedCubeLutId: nextSavedId,
      mixStrength: _currentState.proStudioPrefs.customLutMixStrength,
    );
    final label =
        historyLabel ??
        (hasLattice
            ? '$_customLutHistoryPrefix${summary.title}'
            : _customLutClearedHistoryLabel);
    return _buildCustomLutHistory(
      previousLut: previousLut,
      nextLut: nextLut,
      label: label,
      coalesceMixScrub: coalesceMixScrub,
    );
  }

  /// Parses, validates, and activates a custom `.cube` 3D LUT in Rust on both
  /// main and worker isolates, records undo/redo history, and refreshes preview.
  CustomLutSummary? importCustomCubeLut(
    String cubeText, {
    String? rawSourceCubeText,
    String? savedCubeLutId,
    bool preserveSavedLutId = false,
    bool recordHistory = true,
    bool coalesceMixScrub = false,
    String? historyLabel,
  }) {
    try {
      final previousLut = _snapshotActiveCustomLut();
      _lutRestoreEpoch += 1;
      final trimmed = cubeText.trim();
      final effectiveCubeText = trimmed.isEmpty
          ? ''
          : (rawSourceCubeText != null
                ? cubeText
                : blendCubeLutTextStrength(
                    cubeText,
                    _currentState.proStudioPrefs.customLutMixStrength,
                  ));
      final summary = _bridge.parseCustomCubeLut(effectiveCubeText);
      final nextRaw = (trimmed.isNotEmpty && summary.latticePoints > 0)
          ? (rawSourceCubeText ?? cubeText)
          : null;
      _activeCustomCubeLutRawText = nextRaw;
      _engineHasActiveCustomLut = summary.latticePoints > 0;
      if (kIsWeb || _captureWorker.runsSynchronouslyInTests) {
        _syncOffThreadCustomCubeLut(
          effectiveCubeText,
          context: 'importCustomCubeLut',
        );
      }
      final nextSavedId = _resolveNextSavedCubeLutId(
        summary: summary,
        savedCubeLutId: savedCubeLutId,
        preserveSavedLutId: preserveSavedLutId,
      );
      final nextHistory = _resolveImportedLutHistory(
        previousLut: previousLut,
        summary: summary,
        rawText: nextRaw,
        nextSavedId: nextSavedId,
        recordHistory: recordHistory,
        coalesceMixScrub: coalesceMixScrub,
        historyLabel: historyLabel,
      );
      return _commitCustomCubeLutSummary(
        summary,
        nextSavedCubeLutId: nextSavedId,
        nextHistory: nextHistory,
      );
    } on Object catch (err) {
      _reportIoError('importCustomCubeLut', err);
      return null;
    }
  }

  /// Parses and activates a custom `.cube` 3D LUT off the UI thread (syncing
  /// both worker and main isolate engines) so 65³ LUTs never jank animations.
  Future<CustomLutSummary?> importCustomCubeLutAsync(
    String cubeText, {
    String? rawSourceCubeText,
    String? savedCubeLutId,
    bool preserveSavedLutId = false,
    bool recordHistory = true,
    bool coalesceMixScrub = false,
    String? historyLabel,
  }) async {
    try {
      final previousLut = _snapshotActiveCustomLut();
      final epoch = ++_lutRestoreEpoch;
      final trimmed = cubeText.trim();
      final effectiveCubeText = trimmed.isEmpty
          ? ''
          : (rawSourceCubeText != null
                ? cubeText
                : blendCubeLutTextStrength(
                    cubeText,
                    _currentState.proStudioPrefs.customLutMixStrength,
                  ));
      final worker = _captureWorker;
      final CustomLutSummary summary;
      if (worker is AuxiliaryOffThreadCaptureWorker) {
        summary = await worker.parseCustomCubeLut(effectiveCubeText);
        if (_session == null || _lutRestoreEpoch != epoch) {
          return summary;
        }
        // Native IO isolates share the process-global Rust `ACTIVE_CUSTOM_LUT`
        // inside `libfilmic_engine.so`, so re-parsing synchronously on the UI
        // isolate would duplicate 33^3/65^3 parsing on every LUT load or scrub.
        if (worker.runsSynchronouslyInTests) {
          _bridge.parseCustomCubeLut(effectiveCubeText);
        }
      } else {
        summary = _bridge.parseCustomCubeLut(effectiveCubeText);
      }
      final nextRaw = (trimmed.isNotEmpty && summary.latticePoints > 0)
          ? (rawSourceCubeText ?? cubeText)
          : null;
      _activeCustomCubeLutRawText = nextRaw;
      _engineHasActiveCustomLut = summary.latticePoints > 0;
      final nextSavedId = _resolveNextSavedCubeLutId(
        summary: summary,
        savedCubeLutId: savedCubeLutId,
        preserveSavedLutId: preserveSavedLutId,
      );
      final nextHistory = _resolveImportedLutHistory(
        previousLut: previousLut,
        summary: summary,
        rawText: nextRaw,
        nextSavedId: nextSavedId,
        recordHistory: recordHistory,
        coalesceMixScrub: coalesceMixScrub,
        historyLabel: historyLabel,
      );
      return _commitCustomCubeLutSummary(
        summary,
        nextSavedCubeLutId: nextSavedId,
        nextHistory: nextHistory,
      );
    } on Object catch (err) {
      _reportIoError('importCustomCubeLutAsync', err);
      return null;
    }
  }

  /// Loads a `.cube` 3D LUT file from disk and applies it to the grading pipeline.
  CustomLutSummary? importCustomCubeLutFromFile(String filePath) {
    try {
      final text = _recipeIo.readTextFile(filePath);
      return importCustomCubeLut(text);
    } on Object catch (err) {
      _reportIoError('importCustomCubeLutFromFile($filePath)', err);
      return null;
    }
  }

  /// Clears any active custom `.cube` 3D LUT and restores the selected stock's 33³ LUT.
  void clearCustomCubeLut() => importCustomCubeLut('');

  FilmRecipe? _selectedRollItemRecipeOrNull(FilmicStudioState state) =>
      switch (state.selectedRollItem) {
        PhotoRollItem(:final photo) => photo.recipeSnapshot,
        VideoRollItem(:final recipeSnapshot) => recipeSnapshot,
        null => null,
      };

  bool _shouldTargetSelectedDarkroomRollItem({required bool forceSelected}) {
    final state = _currentState;
    if (state.filmLabGradesSelectedPhoto || state.selectedRollItem == null) {
      return false;
    }
    return forceSelected || state.activeWorkspace == WorkspaceTab.darkroom;
  }

  FilmRecipe _resolveExportTargetRecipe({
    required bool preferSelectedRollItem,
  }) {
    if (_shouldTargetSelectedDarkroomRollItem(
      forceSelected: preferSelectedRollItem,
    )) {
      final selectedRecipe = _selectedRollItemRecipeOrNull(_currentState);
      if (selectedRecipe != null) {
        return selectedRecipe;
      }
    }
    return _currentState.activeRecipe;
  }

  /// Saves/exports the active [FilmRecipe] to a `.filmic` file on disk (or browser download)
  /// and refreshes the saved `.filmic` recipe library.
  ///
  /// When [asFilmSim] is `true`, strips shot-specific RAW development adjustments
  /// (per-shot exposure compensation, white balance, dynamic range recovery, and sensor NR)
  /// via [FilmRecipeCopyAndTypedAccessX.extractFilmSim] so the exported `.filmic` file
  /// acts as a universal reusable Film Simulation on any future shot.
  String? saveActiveRecipeAsFilmicFile({
    String? customPath,
    String? customName,
    String? customDescription,
    String? accentColorHex,
    bool asFilmSim = false,
    bool preferSelectedRollItem = false,
    FilmRecipe? recipeOverride,
  }) {
    try {
      final exportingDarkroomItem =
          recipeOverride == null &&
          _shouldTargetSelectedDarkroomRollItem(
            forceSelected: preferSelectedRollItem,
          );
      final baseRecipe =
          recipeOverride ??
          (exportingDarkroomItem
              ? (_selectedRollItemRecipeOrNull(_currentState) ??
                    _currentState.activeRecipe)
              : _currentState.activeRecipe);
      final preserveLiveCameraRecipe =
          recipeOverride != null || exportingDarkroomItem;
      final trimmedName = customName?.trim();
      final trimmedDescription = customDescription?.trim();
      final namedOnly = (trimmedName != null && trimmedName.isNotEmpty)
          ? baseRecipe.copyWith(name: trimmedName)
          : baseRecipe;
      final namedBase =
          (trimmedDescription != null && trimmedDescription.isNotEmpty)
          ? namedOnly.copyWith(description: trimmedDescription)
          : namedOnly;
      final namedRecipe =
          (!asFilmSim &&
              !preserveLiveCameraRecipe &&
              !_currentState.filmLabGradesSelectedPhoto &&
              namedBase.exposureCompensation.isFinite)
          ? namedBase.copyWith(
              defaultExposureEv: namedBase.exposureCompensation.clamp(
                AppConstants.minDefaultExposureEv,
                AppConstants.maxDefaultExposureEv,
              ),
            )
          : namedBase;
      final candidateRecipe = asFilmSim
          ? namedRecipe.extractFilmSim(defaultNeutral: _bridge.defaultRecipe())
          : namedRecipe;
      final activeRecipe = _bridge.sanitize(candidateRecipe);
      final serialized = embedPresetAccentColorInFilmicJson(
        _bridge.toJson(activeRecipe),
        accentColorHex,
      );
      final savedPath = _recipeIo.saveRecipeToFilmicFile(
        recipe: activeRecipe,
        serializedFilmicJson: serialized,
        customPath: customPath,
      );
      final updatedList = _refreshSavedFilmicRecipesWithOptimisticUpsert(
        savedPath: savedPath,
        recipe: activeRecipe,
        rawFilmicContent: serialized,
      );
      final nextEditorRecipe = preserveLiveCameraRecipe
          ? _currentState.activeRecipe
          : ((_currentState.filmLabGradesSelectedPhoto && asFilmSim)
                ? _bridge.sanitize(namedRecipe)
                : activeRecipe);
      _setStateResyncingEditDocument(
        _currentState.copyWith(
          activeRecipe: nextEditorRecipe,
          savedFilmicRecipes: updatedList,
          lastSavedFilmicPath: savedPath,
          lastExportedDeepLink: _bridge.encodeDeepLink(activeRecipe),
          captureStatus: CaptureStatusSucceeded(
            summary: asFilmSim
                ? 'Saved "${activeRecipe.name}" as Film Sim to library'
                : 'Saved "${activeRecipe.name}" to library',
            processingTimeMs: AppConstants.nominalRecipeProcessingTimeMs,
          ),
        ),
      );
      return savedPath;
    } on Object catch (err) {
      _reportIoError('saveActiveRecipeAsFilmicFile', err);
      return null;
    }
  }

  FilmRecipe _resolveShareableFilmSimRecipe({
    required bool preferSelectedRollItem,
  }) {
    final targetRecipe = _resolveExportTargetRecipe(
      preferSelectedRollItem: preferSelectedRollItem,
    );
    return _bridge.sanitize(
      targetRecipe.extractFilmSim(defaultNeutral: _bridge.defaultRecipe()),
    );
  }

  /// Copies the active (or selected Darkroom item's) Film Sim `.filmic` recipe JSON
  /// to the clipboard, stripping per-shot masks, spot heals, monitoring overlays,
  /// and shot-specific EXIF/RAW develop state via [extractFilmSim].
  Future<String> copyActiveRecipeFilmicJsonToClipboard({
    bool preferSelectedRollItem = false,
  }) async {
    final targetRecipe = _resolveShareableFilmSimRecipe(
      preferSelectedRollItem: preferSelectedRollItem,
    );
    final json = _bridge.toJson(targetRecipe);
    await _recipeIo.copyTextToClipboard(json);
    _setState(
      _currentState.copyWith(
        captureStatus: CaptureStatusSucceeded(
          summary:
              'Copied "${targetRecipe.name}${AppConstants.filmicFileExtension}" recipe to clipboard',
          processingTimeMs: AppConstants.nominalFastActionProcessingTimeMs,
        ),
      ),
    );
    return json;
  }

  /// Copies the `filmic://recipe?json=...` Film Sim share link for the active
  /// (or selected Darkroom item's) recipe after stripping per-shot state.
  Future<String> copyActiveRecipeDeepLinkToClipboard({
    bool preferSelectedRollItem = false,
  }) async {
    final targetRecipe = _resolveShareableFilmSimRecipe(
      preferSelectedRollItem: preferSelectedRollItem,
    );
    final link = _bridge.encodeDeepLink(targetRecipe);
    await _recipeIo.copyTextToClipboard(link);
    _setState(
      _currentState.copyWith(
        lastExportedDeepLink: link,
        captureStatus: CaptureStatusSucceeded(
          summary:
              'Copied filmic:// share link for "${targetRecipe.name}" to clipboard',
          processingTimeMs: AppConstants.nominalFastActionProcessingTimeMs,
        ),
      ),
    );
    return link;
  }

  static const String _cubeFileExtension = '.cube';
  static const String _rawPhotoFileExtension = '.raw';
  static const String _recipeHistoryPrefix = 'Recipe: ';
  static const String _importRecipeHistoryLabel = 'Import Recipe';

  void _applyImportedRecipeToEditor(
    FilmRecipe imported, {
    bool respectManualOverrides = false,
  }) {
    final previousState = _currentState;
    final previousRecipe = previousState.activeRecipe;
    final previousLut = _snapshotActiveCustomLut(fromState: previousState);
    final isGradingPhoto = previousState.filmLabGradesSelectedPhoto;
    final isGradingStill =
        isGradingPhoto && previousState.selectedVideoClip == null;
    final nextStockId = imported.filmStock ?? previousState.activeStockId;
    if (isGradingPhoto) {
      _photoEditFilmSimBaselineRecipe = imported;
    } else {
      _activeFilmSimBaselineRecipe = imported;
    }
    final keepEv =
        !isGradingPhoto &&
        respectManualOverrides &&
        previousState.hasManualEvOverride;
    final keepWb =
        !isGradingPhoto &&
        respectManualOverrides &&
        previousState.hasManualWbOverride;
    final FilmRecipe rawNextRecipe;
    if (isGradingPhoto) {
      rawNextRecipe = imported.applyFilmSimPreservingRawDevelop(previousRecipe);
    } else if (respectManualOverrides) {
      rawNextRecipe = imported.copyWith(
        exposureCompensation: keepEv
            ? previousRecipe.exposureCompensation
            : imported.defaultExposureEv,
        smartAwb: keepWb ? previousRecipe.smartAwb : imported.smartAwb,
        awbShiftKelvin: keepWb
            ? previousRecipe.awbShiftKelvin
            : imported.awbShiftKelvin,
        awbShiftTint: keepWb
            ? previousRecipe.awbShiftTint
            : imported.awbShiftTint,
        temperature: keepWb ? previousRecipe.temperature : imported.temperature,
        tint: keepWb ? previousRecipe.tint : imported.tint,
      );
    } else {
      rawNextRecipe = imported;
    }
    // Loading any preset/recipe clears any active custom `.cube` LUT on both
    // main and worker isolates so the imported preset's stock LUT takes effect.
    _clearEngineCustomLut(context: 'applyImportedRecipeToEditor');
    final clearedLut = CustomLutSessionSnapshot(
      mixStrength: previousState.proStudioPrefs.customLutMixStrength,
    );
    _recipeBeforePushPull = null;
    _clearDeferredEditDocResyncTracking();
    final sanitized = _bridge.sanitize(
      isGradingStill && rawNextRecipe.typedLogMode != SensorLogMode.linearScene
          ? rawNextRecipe.copyWith(logMode: SensorLogMode.linearScene.toRust())
          : rawNextRecipe,
    );
    final toneCurves = _bridge.evaluateToneCurves(sanitized);
    final trimmedName = imported.name.trim();
    final historyLabel = trimmedName.isNotEmpty
        ? '$_recipeHistoryPrefix$trimmedName'
        : _importRecipeHistoryLabel;
    var nextHistory = _recordRecipeHistory(
      previousRecipe: previousRecipe,
      nextRecipe: sanitized,
      nextStockId: nextStockId,
      nextPushPullStop: FilmPushPullStop.boxSpeed,
      explicitLabel: historyLabel,
    );
    if (identical(nextHistory, previousState.editHistory) &&
        previousLut.hasActiveLut) {
      nextHistory = _buildCustomLutHistory(
        previousLut: previousLut,
        nextLut: clearedLut,
        label: historyLabel,
      );
    } else {
      nextHistory = nextHistory.withCurrentCustomLut(clearedLut);
    }
    final nextHud = isGradingPhoto
        ? previousState.focusExposureHud
        : previousState.focusExposureHud.copyWith(
            exposureBiasEv: sanitized.exposureCompensation.clamp(
              minHudExposureBiasEv,
              maxHudExposureBiasEv,
            ),
          );
    final nextManualEvOverride = isGradingPhoto
        ? previousState.hasManualEvOverride
        : (respectManualOverrides
              ? keepEv
              : FilmicStudioController._computeHasManualEvOverride(
                  sanitized,
                  FilmPushPullStop.boxSpeed,
                ));
    final nextManualWbOverride = isGradingPhoto
        ? previousState.hasManualWbOverride
        : (respectManualOverrides
              ? keepWb
              : FilmicStudioController._computeHasManualWbOverride(
                  sanitized,
                  imported,
                ));
    _setState(
      previousState.copyWith(
        activeStockId: nextStockId,
        activePushPullStop: FilmPushPullStop.boxSpeed,
        activeRecipe: sanitized,
        clearActiveEditDocument: true,
        modifiersBypassed: false,
        monoContrastFilter: isGradingPhoto
            ? previousState.monoContrastFilter
            : FilmicStudioController._glassFilterFromRust(
                sanitized.monoContrastFilter,
              ),
        toneCurveSamples: toneCurves,
        editHistory: nextHistory,
        clearCustomLutSummary: true,
        clearActiveSavedCubeLutId: true,
        hasManualEvOverride: nextManualEvOverride,
        hasManualWbOverride: nextManualWbOverride,
        focusExposureHud: nextHud,
        lastExportedDeepLink: _bridge.encodeDeepLink(sanitized),
      ),
    );
    if (!isGradingPhoto) {
      if (!keepEv ||
          (sanitized.exposureCompensation - previousRecipe.exposureCompensation)
                  .abs() >
              LayoutConstants.fineFloatComparisonEpsilon) {
        unawaited(_dispatchExposureBiasLatestWins(nextHud.exposureBiasEv));
      }
      _userModifiedCameraLookBeforeRestore = true;
      _persistActiveCameraSession();
    }
    _refreshViewfinder();
  }

  /// Updates the user-assigned dot swatch color of an existing saved `.filmic` preset.
  void updateSavedFilmicRecipeColor(
    SavedFilmicRecipeEntry entry,
    String accentColorHex,
  ) {
    try {
      final serialized = embedPresetAccentColorInFilmicJson(
        _bridge.toJson(entry.recipe),
        accentColorHex,
      );
      _recipeIo.saveRecipeToFilmicFile(
        recipe: entry.recipe,
        serializedFilmicJson: serialized,
        customPath: entry.filePath,
      );
      final updatedList = _refreshSavedFilmicRecipesWithOptimisticUpsert(
        savedPath: entry.filePath,
        recipe: entry.recipe,
        rawFilmicContent: serialized,
      );
      _setState(_currentState.copyWith(savedFilmicRecipes: updatedList));
    } on Object catch (err) {
      _reportIoError('updateSavedFilmicRecipeColor(${entry.fileName})', err);
    }
  }

  /// Loads a saved [SavedFilmicRecipeEntry] from the `.filmic` library into the active studio.
  ///
  /// When grading a photo in the RAW Editor (`filmLabGradesSelectedPhoto == true`),
  /// applies the saved Film Sim while preserving the photo's per-shot RAW exposure,
  /// white balance, shadow/highlight recovery, and sensor calibration.
  void loadSavedFilmicRecipe(SavedFilmicRecipeEntry entry) {
    _applyImportedRecipeToEditor(entry.recipe, respectManualOverrides: true);
    _setState(
      _currentState.copyWith(
        lastSavedFilmicPath: entry.filePath,
        captureStatus: CaptureStatusSucceeded(
          summary: 'Loaded ${entry.fileName} ("${entry.recipe.name}")',
          processingTimeMs: AppConstants.nominalStateChangeProcessingTimeMs,
        ),
      ),
    );
  }

  List<SavedFilmicRecipeEntry> _refreshSavedFilmicRecipesWithOptimisticUpsert({
    required String savedPath,
    required FilmRecipe recipe,
    required String rawFilmicContent,
  }) {
    if (_captureWorker.runsSynchronouslyInTests ||
        isNativeRustOffloadSynchronous) {
      return _recipeIo.listSavedFilmicRecipes(_bridge.fromJson);
    }
    final normalized = savedPath.replaceAll(r'\', '/');
    final fileName = normalized.split('/').last;
    final entry = SavedFilmicRecipeEntry(
      filePath: savedPath,
      fileName: fileName.isEmpty ? savedPath : fileName,
      recipe: recipe,
      rawFilmicContent: rawFilmicContent,
    );
    final next = <SavedFilmicRecipeEntry>[
      for (final existing in _currentState.savedFilmicRecipes)
        if (existing.filePath != savedPath) existing,
      entry,
    ]..sort((a, b) => a.filePath.compareTo(b.filePath));
    unawaited(refreshSavedFilmicRecipesAsync());
    return next;
  }

  /// Deletes a saved `.filmic` recipe file from disk and refreshes the library list.
  bool deleteSavedFilmicRecipe(String filePath) {
    try {
      final deleted = _recipeIo.deleteSavedFilmicRecipe(filePath);
      final List<SavedFilmicRecipeEntry> updatedList;
      if (_captureWorker.runsSynchronouslyInTests ||
          isNativeRustOffloadSynchronous) {
        updatedList = _recipeIo.listSavedFilmicRecipes(_bridge.fromJson);
      } else {
        updatedList = _currentState.savedFilmicRecipes
            .where((e) => e.filePath != filePath)
            .toList(growable: false);
        unawaited(refreshSavedFilmicRecipesAsync());
      }
      _setState(
        _currentState.copyWith(
          savedFilmicRecipes: updatedList,
          captureStatus: CaptureStatusSucceeded(
            summary: deleted
                ? 'Removed $filePath from .filmic library'
                : 'Refreshed .filmic library',
            processingTimeMs: AppConstants.nominalFastActionProcessingTimeMs,
          ),
        ),
      );
      return deleted;
    } on Object catch (err) {
      _reportIoError('deleteSavedFilmicRecipe($filePath)', err);
      return false;
    }
  }

  /// Reloads the list of `.filmic` recipe files off the UI isolate on native builds.
  Future<void> refreshSavedFilmicRecipesAsync() async {
    final session = _session;
    if (session == null) {
      return;
    }
    try {
      final updatedList = await _recipeIo.listSavedFilmicRecipesAsync(
        _bridge.fromJson,
      );
      if (!identical(_session, session)) {
        return;
      }
      _setState(_currentState.copyWith(savedFilmicRecipes: updatedList));
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: refreshSavedFilmicRecipesAsync skipped: $err',
      );
    }
  }

  /// Reloads the list of `.filmic` recipe files from disk (synchronously in
  /// tests / Web, offloaded off the UI isolate on native platforms).
  void refreshSavedFilmicRecipes() {
    if (_captureWorker.runsSynchronouslyInTests ||
        isNativeRustOffloadSynchronous) {
      final updatedList = _recipeIo.listSavedFilmicRecipes(_bridge.fromJson);
      _setState(_currentState.copyWith(savedFilmicRecipes: updatedList));
      return;
    }
    unawaited(refreshSavedFilmicRecipesAsync());
  }

  Future<void> _applyImportedRecipeToSelectedRollItem({
    required FilmRecipe imported,
    required String summary,
    required double processingTimeMs,
  }) async {
    final selected = _currentState.selectedRollItem;
    if (selected == null) {
      return;
    }
    final isStill = selected is PhotoRollItem;
    final trimmedName = imported.name.trim();
    final undoName = trimmedName.isNotEmpty
        ? trimmedName
        : (imported.filmStock != null
              ? _bridge.presetForStock(imported.filmStock!).name
              : _importRecipeHistoryLabel);
    await _applySelectedRollItemQuickLook(
      undoLabel: '${StringConstants.undoLabelStockPrefix}$undoName',
      forceVideoApply: true,
      resolveTarget: (curStockId, curRecipe, curPushPull) {
        final nextStockId = imported.filmStock ?? curStockId;
        final preset = _bridge.presetForStock(nextStockId);
        final unpushed = curPushPull.removeFromRecipe(curRecipe);
        final merged = imported.applyFilmSimPreservingRawDevelop(unpushed);
        final pushed = curPushPull.applyToBaseRecipe(merged);
        final nextRecipe = _bridge.sanitize(
          isStill && pushed.typedLogMode != SensorLogMode.linearScene
              ? pushed.copyWith(logMode: SensorLogMode.linearScene.toRust())
              : pushed,
        );
        return (stock: preset, recipe: nextRecipe, pushPullStop: curPushPull);
      },
    );
    if (_session == null) {
      return;
    }
    final sanitizedImported = _bridge.sanitize(imported);
    _setState(
      _currentState.copyWith(
        lastExportedDeepLink: _bridge.encodeDeepLink(sanitizedImported),
        captureStatus: CaptureStatusSucceeded(
          summary: summary,
          processingTimeMs: processingTimeMs,
        ),
      ),
    );
  }

  void _finalizeImportedRecipe({
    required FilmRecipe recipe,
    required bool saveToLibrary,
    required String summary,
    required double processingTimeMs,
    bool applyToSelectedRollItem = false,
  }) {
    if (_shouldTargetSelectedDarkroomRollItem(
      forceSelected: applyToSelectedRollItem,
    )) {
      if (saveToLibrary) {
        saveActiveRecipeAsFilmicFile(recipeOverride: recipe);
      } else {
        refreshSavedFilmicRecipes();
      }
      unawaited(
        _applyImportedRecipeToSelectedRollItem(
          imported: recipe,
          summary: summary,
          processingTimeMs: processingTimeMs,
        ),
      );
      return;
    }
    _applyImportedRecipeToEditor(recipe);
    if (saveToLibrary) {
      saveActiveRecipeAsFilmicFile();
    } else {
      final updatedList =
          (_captureWorker.runsSynchronouslyInTests ||
              isNativeRustOffloadSynchronous)
          ? _recipeIo.listSavedFilmicRecipes(_bridge.fromJson)
          : _currentState.savedFilmicRecipes;
      _setState(
        _currentState.copyWith(
          savedFilmicRecipes: updatedList,
          captureStatus: CaptureStatusSucceeded(
            summary: summary,
            processingTimeMs: processingTimeMs,
          ),
        ),
      );
      if (!_captureWorker.runsSynchronouslyInTests &&
          !isNativeRustOffloadSynchronous) {
        unawaited(refreshSavedFilmicRecipesAsync());
      }
    }
  }

  /// Imports a `.filmic` file path on disk, `.filmic` JSON payload, `filmic://recipe?json=...`
  /// deep-link URL, `.cube` 3D LUT path, or photo file path (.jpg, .jpeg, .dng) with embedded XMP recipe.
  bool importRecipeDeepLinkOrJson(
    String input, {
    bool saveToLibrary = false,
    bool applyToSelectedRollItem = false,
  }) {
    final trimmed = input.trim();
    if (trimmed.isEmpty) {
      _setState(
        _currentState.copyWith(
          captureStatus: const CaptureStatusFailed(
            errorMessage:
                'Provide a .filmic file path, .filmic JSON, filmic:// link, or photo path',
          ),
        ),
      );
      return false;
    }
    final lower = trimmed.toLowerCase();
    if (lower.endsWith(_cubeFileExtension)) {
      return importCustomCubeLutFromFile(trimmed) != null;
    }
    if (lower.startsWith('data:image/') ||
        lower.startsWith('/9j/') ||
        lower.startsWith('suqzam') ||
        lower.startsWith('tu0akg') ||
        lower.startsWith('uklgr')) {
      try {
        final commaIdx = trimmed.indexOf(',');
        final base64Payload = commaIdx >= 0
            ? trimmed.substring(commaIdx + 1)
            : trimmed;
        final decodedBytes = base64Decode(base64Payload);
        return importRecipeFromPhotoBytes(
          decodedBytes,
          saveToLibrary: saveToLibrary,
          applyToSelectedRollItem: applyToSelectedRollItem,
        );
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: failed decoding base64 photo recipe: $err',
        );
      }
    }
    if (PhotoImportService.photoXmpRecipeExtensions.any(
          (ext) => lower.endsWith('.$ext'),
        ) ||
        lower.endsWith(_rawPhotoFileExtension)) {
      return importRecipeFromPhotoFile(
        trimmed,
        saveToLibrary: saveToLibrary,
        applyToSelectedRollItem: applyToSelectedRollItem,
      );
    }
    try {
      final FilmRecipe imported;
      final isShareLink =
          lower.contains(AppConstants.recipeDeepLinkSchemePrefix) ||
          ((lower.contains('http://') || lower.contains('https://')) &&
              (lower.contains('recipe=') || lower.contains('json=')));
      if (isShareLink) {
        imported = _bridge.decodeDeepLink(trimmed);
      } else if (lower.endsWith(AppConstants.filmicFileExtension) ||
          !trimmed.startsWith('{')) {
        final fileText = _recipeIo.readTextFile(trimmed);
        imported = _bridge.fromJson(fileText);
      } else {
        imported = _bridge.fromJson(trimmed);
      }
      _finalizeImportedRecipe(
        recipe: imported,
        saveToLibrary: saveToLibrary,
        applyToSelectedRollItem: applyToSelectedRollItem,
        summary:
            'Imported "${imported.name}" (${AppConstants.filmicFileExtension})',
        processingTimeMs: AppConstants.nominalRecipeProcessingTimeMs,
      );
      return true;
    } on Object catch (err) {
      _reportIoError('importRecipeDeepLinkOrJson', err);
      return false;
    }
  }
}
