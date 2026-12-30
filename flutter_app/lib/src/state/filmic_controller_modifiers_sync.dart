part of 'filmic_controller.dart';

final Expando<bool> _syncingPrintFrameByController = Expando<bool>(
  'syncingPrintFrame',
);
final Expando<bool> _syncingCustomLutModByController = Expando<bool>(
  'syncingCustomLutMod',
);
final Expando<CustomLutSessionSnapshot> _stashedBypassedLutByController =
    Expando<CustomLutSessionSnapshot>('stashedBypassedLut');

PhotoFramePreset _photoFramePresetFromRustStyle(PhotoFrameStyle style) =>
    switch (style) {
      PhotoFrameStyle.none => PhotoFramePreset.off,
      PhotoFrameStyle.galleryWhite => PhotoFramePreset.galleryWhite,
      PhotoFrameStyle.obsidianMatte => PhotoFramePreset.obsidianMatte,
      PhotoFrameStyle.instantCaption => PhotoFramePreset.instantCaption,
      PhotoFrameStyle.filmRebate35Mm => PhotoFramePreset.filmRebate35mm,
    };

FrameScopes Function() _buildComputeBmpScopesTask(
  Uint8List bmpBytes,
  AwbAlgorithm algorithm,
) =>
    () => const FilmicBridgeService().computeBmpScopes(
      bmpBytes: bmpBytes,
      algorithm: algorithm,
    );

FrameScopes Function() _buildComputeRgbScopesTask(
  Uint8List rgbBytes,
  int width,
  int height,
  AwbAlgorithm algorithm,
) =>
    () => const FilmicBridgeService().computeScopes(
      rgbBytes: rgbBytes,
      width: width,
      height: height,
      awbAlgorithm: algorithm,
    );

/// Bidirectional Layer-3 `PrintFrame` & `CustomCubeLut` state synchronization
/// and interactive off-thread AWB scope helpers for [FilmicStudioController].
extension FilmicStudioControllerModifiersSyncX on FilmicStudioController {
  /// Synchronizes `state.photoFrameConfig` (and scoped `selectedCapture.frameConfigOverride`)
  /// from [nextDoc]'s Layer-3 `PrintFrame` modifier state.
  void _syncPhotoFrameFromEditDocument({
    required FrbPhotoEditDocument? previousDoc,
    required FrbPhotoEditDocument nextDoc,
    required bool bypass,
  }) {
    if (_syncingPrintFrameByController[this] == true) {
      return;
    }
    final hadFrameMod =
        previousDoc?.modifiers.any((m) => m.kind == ModifierKind.printFrame) ??
        false;
    final frameMod = nextDoc.modifiers
        .where((m) => m.kind == ModifierKind.printFrame)
        .firstOrNull;
    if (!hadFrameMod && frameMod == null) {
      return;
    }
    final isActiveFrame =
        !bypass &&
        frameMod != null &&
        frameMod.enabled &&
        frameMod.blendMode != ModifierBlendMode.stripToZero &&
        frameMod.printFrameStyle != PhotoFrameStyle.none;
    final targetPreset = isActiveFrame
        ? _photoFramePresetFromRustStyle(frameMod.printFrameStyle)
        : PhotoFramePreset.off;

    _syncingPrintFrameByController[this] = true;
    try {
      final scopedCapture = _activeScopedFrameCapture;
      final baseConfig = scopedCapture != null
          ? frameConfigForCapture(scopedCapture)
          : _currentState.photoFrameConfig;
      final nextConfig = baseConfig.copyWith(
        preset: targetPreset,
        lastActivePreset: targetPreset == PhotoFramePreset.off
            ? (frameMod != null &&
                      frameMod.printFrameStyle != PhotoFrameStyle.none
                  ? _photoFramePresetFromRustStyle(frameMod.printFrameStyle)
                  : baseConfig.lastActivePreset)
            : targetPreset,
        showFilmSimulation: isActiveFrame
            ? frameMod.printFrameVisibility.showFilmSimulation
            : baseConfig.showFilmSimulation,
        showExposureMetadata: isActiveFrame
            ? frameMod.printFrameVisibility.showExposureMetadata
            : baseConfig.showExposureMetadata,
        showCaptionLabel: isActiveFrame
            ? frameMod.printFrameVisibility.showCaptionLabel
            : baseConfig.showCaptionLabel,
      );
      if (scopedCapture != null) {
        setSelectedPhotoFrameConfig(
          nextConfig,
          recordQuickUndo:
              _currentState.activeWorkspace == WorkspaceTab.darkroom &&
              !_currentState.filmLabGradesSelectedPhoto,
        );
        if (_currentState.filmLabGradesSelectedPhoto) {
          _scheduleInteractivePhotoPreviewGrade();
        }
      } else {
        final nextRollSession = _currentState.filmRollSession.copyWith(
          printWithBorders: nextConfig.isEnabled,
        );
        if (nextConfig != _currentState.photoFrameConfig ||
            nextRollSession.printWithBorders !=
                _currentState.filmRollSession.printWithBorders) {
          _clearFramedPreviewCache();
          _setState(
            _currentState.copyWith(
              photoFrameConfig: nextConfig,
              filmRollSession: nextRollSession,
            ),
          );
          _persistActiveCameraSession();
          unawaited(_rollStore.persistRollSession(nextRollSession));
        }
      }
    } finally {
      _syncingPrintFrameByController[this] = false;
    }
  }

  /// Synchronizes the Layer-3 `PrintFrame` modifier whenever `PhotoFrameConfig`
  /// is mutated from Optics, Darkroom frame controls, or Camera Settings.
  void _syncPrintFrameModifierFromConfig(PhotoFrameConfig nextConfig) {
    if (_syncingPrintFrameByController[this] == true ||
        !FilmicBridgeService.isInitialized) {
      return;
    }
    final existingDoc = _flushedActiveEditDocument();
    final existingMod = existingDoc?.modifiers
        .where((m) => m.kind == ModifierKind.printFrame)
        .firstOrNull;
    if (!nextConfig.isEnabled && existingMod == null) {
      return;
    }
    _syncingPrintFrameByController[this] = true;
    try {
      final baseDoc = existingDoc ?? currentEditDocument();
      final FrbPhotoEditDocument updatedDoc;
      if (!nextConfig.isEnabled) {
        updatedDoc = removeDocumentModifier(
          doc: baseDoc,
          id: existingMod!.id,
          isStockLocked: false,
        );
      } else {
        final seed =
            existingMod ??
            createDefaultModifierForKind(kind: ModifierKind.printFrame);
        final updatedMod = FilmicStudioControllerModifiersX._copyModifierFields(
          seed,
          enabled: true,
          strength: 1.0,
          blendMode: ModifierBlendMode.override,
          printFrameStyle: nextConfig.preset.rustStyle,
          printFrameVisibility: FrbPrintFrameVisibility(
            showFilmSimulation: nextConfig.showFilmSimulation,
            showExposureMetadata: nextConfig.showExposureMetadata,
            showCaptionLabel: nextConfig.showCaptionLabel,
          ),
        );
        updatedDoc = upsertDocumentModifier(
          doc: baseDoc,
          modifier: updatedMod,
          isStockLocked: false,
        );
      }
      _clearDeferredEditDocResyncTracking();
      final selectedCap = _currentState.selectedCapture;
      final nextRoll =
          (_currentState.filmLabGradesSelectedPhoto && selectedCap != null)
          ? _currentState.capturedRoll
                .map(
                  (r) => r.id == selectedCap.id
                      ? r.copyWith(editDocument: updatedDoc)
                      : r,
                )
                .toList(growable: false)
          : null;
      _setState(
        _currentState.copyWith(
          activeEditDocument: updatedDoc,
          capturedRoll: nextRoll,
        ),
      );
    } on Object catch (err) {
      debugPrint(
        '[FilmicStudioController] syncPrintFrameModifierFromConfig skipped: $err',
      );
    } finally {
      _syncingPrintFrameByController[this] = false;
    }
  }

  /// Synchronizes the active Rust 3D `.cube` LUT engine & mix strength from
  /// [nextDoc]'s Layer-3 `CustomCubeLut` modifier state.
  void _syncCustomLutFromEditDocument({
    required FrbPhotoEditDocument? previousDoc,
    required FrbPhotoEditDocument nextDoc,
    required bool bypass,
  }) {
    if (_syncingCustomLutModByController[this] == true) {
      return;
    }
    final prevLutMods =
        previousDoc?.modifiers
            .where((m) => m.kind == ModifierKind.customCubeLut)
            .toList(growable: false) ??
        const <FrbRecipeModifier>[];
    final nextLutMods = nextDoc.modifiers
        .where((m) => m.kind == ModifierKind.customCubeLut)
        .toList(growable: false);
    if (prevLutMods.isEmpty && nextLutMods.isEmpty) {
      return;
    }
    final activeMod = bypass
        ? null
        : nextLutMods
              .where(
                (m) =>
                    m.enabled && m.blendMode != ModifierBlendMode.stripToZero,
              )
              .lastOrNull;

    _syncingCustomLutModByController[this] = true;
    try {
      if (activeMod == null) {
        final curSnapshot = _snapshotActiveCustomLut();
        if (nextLutMods.isNotEmpty) {
          if (curSnapshot.hasActiveLut) {
            _stashedBypassedLutByController[this] = curSnapshot;
          }
        } else {
          _stashedBypassedLutByController[this] = null;
        }
        if (curSnapshot.hasActiveLut ||
            _currentState.customLutSummary != null) {
          _clearEngineCustomLut(context: 'customLutModifierDisabled');
          _setState(
            _currentState.copyWith(
              clearCustomLutSummary: true,
              clearActiveSavedCubeLutId: true,
            ),
          );
          if (!_currentState.filmLabGradesSelectedPhoto) {
            _persistActiveCameraSession();
          }
          _refreshViewfinder();
        }
        return;
      }

      final targetMix = activeMod.strength.clamp(
        ProStudioPreferences.minCustomLutMixStrength,
        ProStudioPreferences.maxCustomLutMixStrength,
      );
      final targetPath = activeMod.customLutPath?.trim();
      final curSavedId = _currentState.activeSavedCubeLutId?.trim();
      final stashed = _stashedBypassedLutByController[this];
      final hasEngineLut =
          _activeCustomCubeLutRawText != null &&
          _activeCustomCubeLutRawText!.trim().isNotEmpty &&
          _currentState.customLutSummary != null;

      if (targetPath != null && targetPath.isNotEmpty) {
        final sameLoaded = hasEngineLut && curSavedId == targetPath;
        if (!sameLoaded) {
          var resolved = _resolveSavedCubeLutSnapshot(
            savedCubeLutId: targetPath,
            customLutMixStrength: targetMix,
          );
          if (!resolved.hasActiveLut &&
              stashed != null &&
              stashed.hasActiveLut &&
              stashed.activeSavedCubeLutId == targetPath) {
            resolved = stashed.copyWith(mixStrength: targetMix);
          }
          final summary = _applyEngineCustomLutSnapshot(
            resolved,
            context: 'customLutModifierActivate',
          );
          if (summary != null) {
            _stashedBypassedLutByController[this] = null;
            final matchedSaved = _currentState.savedCubeLuts
                .where((e) => e.id == targetPath || e.filePath == targetPath)
                .firstOrNull;
            final nextSavedId =
                matchedSaved?.id ?? resolved.activeSavedCubeLutId;
            _setState(
              _currentState.copyWith(
                customLutSummary: summary,
                activeSavedCubeLutId: nextSavedId,
                clearActiveSavedCubeLutId: nextSavedId == null,
                proStudioPrefs: _currentState.proStudioPrefs.copyWith(
                  customLutMixStrength: targetMix,
                ),
              ),
            );
            if (!_currentState.filmLabGradesSelectedPhoto) {
              _persistActiveCameraSession();
            }
            _refreshViewfinder();
          }
          return;
        }
      } else if (!hasEngineLut && stashed != null && stashed.hasActiveLut) {
        final restoredSnap = stashed.copyWith(mixStrength: targetMix);
        final summary = _applyEngineCustomLutSnapshot(
          restoredSnap,
          context: 'customLutModifierRestoreStashed',
        );
        if (summary != null) {
          _stashedBypassedLutByController[this] = null;
          _setState(
            _currentState.copyWith(
              customLutSummary: summary,
              activeSavedCubeLutId: restoredSnap.activeSavedCubeLutId,
              clearActiveSavedCubeLutId:
                  restoredSnap.activeSavedCubeLutId == null,
              proStudioPrefs: _currentState.proStudioPrefs.copyWith(
                customLutMixStrength: targetMix,
              ),
            ),
          );
          if (!_currentState.filmLabGradesSelectedPhoto) {
            _persistActiveCameraSession();
          }
          _refreshViewfinder();
        }
        return;
      }

      if ((_currentState.proStudioPrefs.customLutMixStrength - targetMix)
              .abs() >
          LayoutConstants.fineFloatComparisonEpsilon) {
        unawaited(setCustomLutMixStrength(targetMix));
      }
    } finally {
      _syncingCustomLutModByController[this] = false;
    }
  }

  /// Synchronizes the Layer-3 `CustomCubeLut` modifier when the controller's
  /// active `.cube` LUT or mix strength changes.
  void _syncCustomCubeLutModifierFromSession({
    required CustomLutSummary? summary,
    required String? savedLutIdOrPath,
    required double mixStrength,
    bool upsertWhenMissing = false,
  }) {
    if (_syncingCustomLutModByController[this] == true ||
        !FilmicBridgeService.isInitialized) {
      return;
    }
    final existingDoc = _flushedActiveEditDocument();
    final existingMod = existingDoc?.modifiers
        .where((m) => m.kind == ModifierKind.customCubeLut)
        .lastOrNull;
    final hasActive = summary != null && summary.latticePoints > 0;
    if (!hasActive) {
      if (existingMod == null || existingDoc == null) {
        return;
      }
      _stashedBypassedLutByController[this] = null;
      _syncingCustomLutModByController[this] = true;
      try {
        final nextDoc = removeDocumentModifier(
          doc: existingDoc,
          id: existingMod.id,
          isStockLocked: false,
        );
        _setState(_currentState.copyWith(activeEditDocument: nextDoc));
      } on Object catch (err) {
        debugPrint(
          '[FilmicStudioController] clear CustomCubeLut modifier skipped: $err',
        );
      } finally {
        _syncingCustomLutModByController[this] = false;
      }
      return;
    }
    if (existingMod == null && !upsertWhenMissing) {
      return;
    }
    _syncingCustomLutModByController[this] = true;
    try {
      final baseDoc = existingDoc ?? currentEditDocument();
      final seed =
          existingMod ??
          createDefaultModifierForKind(kind: ModifierKind.customCubeLut);
      final cleanTitle = summary.title.trim().isEmpty
          ? FilterStackStrings.defaultCustomLutTitle
          : summary.title.trim();
      final cleanPath = savedLutIdOrPath?.trim();
      final updatedMod = FilmicStudioControllerModifiersX._copyModifierFields(
        seed,
        enabled: true,
        strength: mixStrength.clamp(
          ProStudioPreferences.minCustomLutMixStrength,
          ProStudioPreferences.maxCustomLutMixStrength,
        ),
        customLutTitle: cleanTitle,
        customLutPath: (cleanPath != null && cleanPath.isNotEmpty)
            ? cleanPath
            : null,
        replaceCustomLutPath: true,
      );
      final FrbPhotoEditDocument nextDoc;
      if (existingMod != null) {
        nextDoc = FrbPhotoEditDocument(
          format: baseDoc.format,
          fileExtension: baseDoc.fileExtension,
          nextModifierId: baseDoc.nextModifierId,
          negative: baseDoc.negative,
          stock: baseDoc.stock,
          modifiers: <FrbRecipeModifier>[
            for (final mod in baseDoc.modifiers)
              if (mod.id == existingMod.id) updatedMod else mod,
          ],
          colorCurves: baseDoc.colorCurves,
          gamutWarningSpace: baseDoc.gamutWarningSpace,
          channelIsolationMode: baseDoc.channelIsolationMode,
          dehazeMode: baseDoc.dehazeMode,
          graduatedNd: baseDoc.graduatedNd,
          localContrastMode: baseDoc.localContrastMode,
          localLaplacianConfig: baseDoc.localLaplacianConfig,
        );
      } else {
        nextDoc = upsertDocumentModifier(
          doc: baseDoc,
          modifier: updatedMod,
          isStockLocked: false,
        );
      }
      _setState(_currentState.copyWith(activeEditDocument: nextDoc));
    } on Object catch (err) {
      debugPrint(
        '[FilmicStudioController] sync CustomCubeLut modifier skipped: $err',
      );
    } finally {
      _syncingCustomLutModByController[this] = false;
    }
  }

  /// Picks a `.cube` file, imports it, and binds it to the active `CustomCubeLut` modifier.
  Future<CustomLutSummary?> pickAndBindCubeLutModifier() async {
    final summary = await pickAndImportCubeLutFile();
    if (summary != null && summary.latticePoints > 0 && _session != null) {
      _syncCustomCubeLutModifierFromSession(
        summary: summary,
        savedLutIdOrPath: _currentState.activeSavedCubeLutId,
        mixStrength: _currentState.proStudioPrefs.customLutMixStrength,
        upsertWhenMissing: true,
      );
    }
    return summary;
  }

  /// Activates a saved `.cube` LUT library entry and binds it to `CustomCubeLut`.
  Future<CustomLutSummary?> applySavedCubeLutToModifier(
    SavedCubeLutEntry entry,
  ) async {
    final doc = _flushedActiveEditDocument();
    final mod = doc?.modifiers
        .where((m) => m.kind == ModifierKind.customCubeLut)
        .lastOrNull;
    if (mod != null &&
        (mod.strength - _currentState.proStudioPrefs.customLutMixStrength)
                .abs() >
            LayoutConstants.fineFloatComparisonEpsilon) {
      _setState(
        _currentState.copyWith(
          proStudioPrefs: _currentState.proStudioPrefs.copyWith(
            customLutMixStrength: mod.strength.clamp(
              ProStudioPreferences.minCustomLutMixStrength,
              ProStudioPreferences.maxCustomLutMixStrength,
            ),
          ),
        ),
      );
    }
    final summary = await applySavedCubeLut(entry);
    if (summary != null && summary.latticePoints > 0 && _session != null) {
      _syncCustomCubeLutModifierFromSession(
        summary: summary,
        savedLutIdOrPath: entry.id,
        mixStrength: _currentState.proStudioPrefs.customLutMixStrength,
        upsertWhenMissing: true,
      );
    }
    return summary;
  }

  FrameScopes? _computeAwbScopesSync(
    LiveViewfinderFrame frame,
    AwbAlgorithm algorithm,
  ) {
    if (FilmicBridgeSsotX.isBmpBuffer(frame.ungradedBmpBytes)) {
      try {
        return _bridge.computeBmpScopes(
          bmpBytes: frame.ungradedBmpBytes,
          algorithm: algorithm,
        );
      } on Object catch (err) {
        debugPrint(
          '[FilmicStudioController] computeBmpScopes(ungraded) failed: $err',
        );
      }
    }
    if (_currentState.feedSourceMode ==
        CameraFeedSourceMode.webOrDeviceCamera) {
      final liveCam = _lastLiveCameraFrame;
      if (liveCam != null &&
          liveCam.width > 0 &&
          liveCam.height > 0 &&
          !FilmicBridgeSsotX.isBmpBuffer(liveCam.rgbBytes)) {
        return _bridge.computeScopes(
          rgbBytes: liveCam.rgbBytes,
          width: liveCam.width,
          height: liveCam.height,
          awbAlgorithm: algorithm,
        );
      }
    }
    if (FilmicBridgeSsotX.isBmpBuffer(frame.gradedBmpBytes)) {
      try {
        return _bridge.computeBmpScopes(
          bmpBytes: frame.gradedBmpBytes,
          algorithm: algorithm,
        );
      } on Object catch (err) {
        debugPrint(
          '[FilmicStudioController] computeBmpScopes(graded) failed: $err',
        );
      }
    }
    final decoded = _extractLiveRgbFrame();
    return decoded == null
        ? null
        : _bridge.computeScopes(
            rgbBytes: decoded.rgbBytes,
            width: decoded.width,
            height: decoded.height,
            awbAlgorithm: algorithm,
          );
  }

  Future<void> _recomputeAwbScopesOffThread(
    LiveViewfinderFrame frame,
    AwbAlgorithm algorithm,
  ) async {
    FrameScopes? updatedScopes;
    try {
      if (FilmicBridgeSsotX.isBmpBuffer(frame.ungradedBmpBytes)) {
        updatedScopes = await runNativeRustOffload(
          _buildComputeBmpScopesTask(frame.ungradedBmpBytes, algorithm),
        );
      } else {
        final liveCam =
            _currentState.feedSourceMode ==
                CameraFeedSourceMode.webOrDeviceCamera
            ? _lastLiveCameraFrame
            : null;
        if (liveCam != null &&
            liveCam.width > 0 &&
            liveCam.height > 0 &&
            !FilmicBridgeSsotX.isBmpBuffer(liveCam.rgbBytes)) {
          updatedScopes = await runNativeRustOffload(
            _buildComputeRgbScopesTask(
              liveCam.rgbBytes,
              liveCam.width,
              liveCam.height,
              algorithm,
            ),
          );
        } else if (FilmicBridgeSsotX.isBmpBuffer(frame.gradedBmpBytes)) {
          updatedScopes = await runNativeRustOffload(
            _buildComputeBmpScopesTask(frame.gradedBmpBytes, algorithm),
          );
        }
      }
    } on Object catch (err) {
      debugPrint('[FilmicStudioController] async AWB scopes failed: $err');
    }
    if (_session == null || _currentState.awbAlgorithm != algorithm) {
      return;
    }
    _applyRecomputedAwbScopes(_currentState.liveFrame ?? frame, updatedScopes);
  }

  void _applyRecomputedAwbScopes(
    LiveViewfinderFrame frame,
    FrameScopes? updatedScopes,
  ) {
    if (updatedScopes != null) {
      _setState(
        _currentState.copyWith(
          liveFrame: LiveViewfinderFrame(
            width: frame.width,
            height: frame.height,
            gradedBmpBytes: frame.gradedBmpBytes,
            ungradedBmpBytes: frame.ungradedBmpBytes,
            scopes: updatedScopes,
            executionBackend: frame.executionBackend,
            processingTimeMs: frame.processingTimeMs,
          ),
        ),
      );
      if (_currentState.activeRecipe.smartAwb) {
        updateRecipe(
          _currentState.activeRecipe.copyWith(
            temperature: updatedScopes.estimatedTemperatureK,
            tint: updatedScopes.estimatedTint,
            smartAwb: true,
          ),
        );
        return;
      }
    }
    _refreshViewfinder();
  }
}
