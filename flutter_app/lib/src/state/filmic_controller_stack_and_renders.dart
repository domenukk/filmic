part of 'filmic_controller.dart';

const int _maxEagerSiblingPrewarm = 3;
final RegExp _trailingRenderVariantSuffixPattern = RegExp(r'_r\d+$');

/// Multi-render RAW stack selection, `Save as New Render` from Film Lab,
/// Darkroom render duplication, independent `Remove Render — Keep RAW`
/// (`isRawOnly` transition), and stack-aware trash routing for
/// [FilmicStudioController] (`S61.2`).
extension FilmicStudioControllerStackAndRendersX on FilmicStudioController {
  /// Selects any unified Darkroom stack, specific render variant, or video clip
  /// directly by [itemId] (`S61.2`).
  void selectRollItemById(String itemId) {
    final trimmed = itemId.trim();
    if (trimmed.isEmpty) {
      return;
    }
    final cur = _currentState;
    if (cur.capturedVideoClips.any((c) => c.id == trimmed)) {
      final clip = cur.capturedVideoClips.firstWhere((c) => c.id == trimmed);
      selectVideoStackRender(clip.effectiveStackId, clip.id);
      return;
    }
    final videoStackItems = groupVideoClipsIntoStackItems(
      cur.capturedVideoClips,
      activeRenderIdByStackId: cur.activeRenderIdByStackId,
    );
    for (final vStack in videoStackItems) {
      if (vStack.effectiveStackId == trimmed) {
        selectVideoStackRender(vStack.effectiveStackId, vStack.id);
        return;
      }
    }
    final stackItems = groupCapturesIntoStackItems(
      cur.capturedRoll,
      activeRenderIdByStackId: cur.activeRenderIdByStackId,
    );
    for (final stackItem in stackItems) {
      if (stackItem.stackId == trimmed) {
        selectStackRender(stackItem.stackId, stackItem.photo.id);
        return;
      }
    }
    final exactRender =
        cur.capturedRoll.where((r) => r.id == trimmed).firstOrNull;
    if (exactRender != null) {
      selectStackRender(exactRender.effectiveStackId, exactRender.id);
      return;
    }
    if (cur.inFlightCaptureFrameId == trimmed) {
      _setState(
        cur.copyWith(
          selectedRollItemId: trimmed,
          clearSelectedVideoClipId: true,
        ),
      );
    }
  }

  /// Switches the active render of [stackId] to [renderId] in-place (`< 1 ms`)
  /// without jumping gallery scroll position, and triggers lazy preview/scope
  /// hydration if needed (`S61.2`).
  void selectStackRender(String stackId, String renderId) {
    final cur = _currentState;
    var renderIdx = cur.capturedRoll.indexWhere(
      (r) => r.id == renderId && r.effectiveStackId == stackId,
    );
    if (renderIdx < 0) {
      renderIdx = cur.capturedRoll.indexWhere((r) => r.id == renderId);
    }
    if (renderIdx < 0) {
      return;
    }
    final record = cur.capturedRoll[renderIdx];
    if (_activeDngPreviewSessionCaptureId != null &&
        _activeDngPreviewSessionCaptureId != record.id) {
      _closeActiveDngPreviewSession();
    }
    final resolvedStackId = record.effectiveStackId;
    final nextActiveMap = Map<String, String>.unmodifiable(<String, String>{
      ...cur.activeRenderIdByStackId,
      resolvedStackId: record.id,
    });
    _clearFramedPreviewCache();
    _setState(
      cur.copyWith(
        activeRenderIdByStackId: nextActiveMap,
        selectedRollItemId: resolvedStackId,
        selectedCaptureIndex: renderIdx,
        clearSelectedVideoClipId: true,
        inspectedDngMetadata: record.rawMetadata,
        clearInspectedDngMetadata: record.rawMetadata == null,
      ),
    );
    if (!record.hasLoadedPreview || _needsManifestScopesHydration(record)) {
      unawaited(ensureCapturePreviewLoaded(record.id));
    } else {
      _touchPreviewLru(record.id);
    }
    var prewarmed = 0;
    for (final sibling in cur.capturedRoll) {
      if (prewarmed >= _maxEagerSiblingPrewarm) {
        break;
      }
      if (sibling.id != record.id &&
          sibling.effectiveStackId == resolvedStackId &&
          !sibling.isDeveloping &&
          !sibling.hasLoadedPreview) {
        prewarmed += 1;
        unawaited(ensureCapturePreviewLoaded(sibling.id));
      }
    }
  }

  /// Commits the current Film Lab photo edit as a **new stacked render**
  /// (`FRM-xxxx_r2`, `_r3`, ...) sharing `<effectiveRawOwnerId>/negative.dng`
  /// while restoring the original render (`_photoRecordBeforeEdit!`) 100%
  /// untouched (`S61.2`).
  Future<CapturedFrameRecord?> savePhotoEditAsNewRender() {
    if (!_currentState.filmLabGradesSelectedPhoto ||
        _currentState.selectedVideoClip != null ||
        _photoRecordBeforeEdit == null) {
      return SynchronousFuture<CapturedFrameRecord?>(null);
    }
    final baseRecord = _photoRecordBeforeEdit!;
    final liveMutated = _currentState.capturedRoll
            .where((r) => r.id == baseRecord.id)
            .firstOrNull ??
        baseRecord;
    final newRecipe = _currentState.activeRecipe;
    final newStockPreset = _currentState.activeStockPreset;
    final newPushPullStop = _currentState.activePushPullStop;
    final newEditDocument = _flushedActiveEditDocument();
    final newCropFactor = liveMutated.cropFactor;
    final newLensFocalMm = liveMutated.lensFocalMm;
    final newShowFullNegative = liveMutated.showFullNegative;
    final initialPreviewBytes = liveMutated.developed.previewBmpBytes.isNotEmpty
        ? Uint8List.fromList(liveMutated.developed.previewBmpBytes)
        : Uint8List.fromList(baseRecord.developed.previewBmpBytes);
    final initialScopes = liveMutated.developed.scopes;
    final previousActiveRenderId =
        _currentState.activeRenderIdByStackId[baseRecord.effectiveStackId] ??
            baseRecord.id;

    // Critical: revert interactive Film Lab preview mutations on Render 1 FIRST
    // and restore the camera's stashed look before creating the new render!
    finishPhotoEdit(keepChanges: false, returnTo: WorkspaceTab.darkroom);

    return _createAndDevelopStackedRender(
      baseRecord: baseRecord,
      targetStockPreset: newStockPreset,
      targetRecipe: newRecipe,
      targetPushPullStop: newPushPullStop,
      targetCropFactor: newCropFactor,
      targetLensFocalMm: newLensFocalMm,
      targetShowFullNegative: newShowFullNegative,
      initialPreviewBytes: initialPreviewBytes,
      initialScopes: initialScopes,
      previousActiveRenderId: previousActiveRenderId,
      targetEditDocument: newEditDocument,
      clearEditDocument: newEditDocument == null,
    );
  }

  /// Duplicates [sourceRenderId] (or the currently selected Darkroom photo)
  /// as a new stacked render sharing `<effectiveRawOwnerId>/negative.dng`,
  /// optionally applying [stockOverride] while preserving per-shot RAW settings (`S61.2`).
  Future<CapturedFrameRecord?> duplicateCaptureAsNewRender({
    String? sourceRenderId,
    FilmStockId? stockOverride,
  }) {
    final cur = _currentState;
    final CapturedFrameRecord? baseRecord;
    if (sourceRenderId != null && sourceRenderId.trim().isNotEmpty) {
      final targetId = sourceRenderId.trim();
      baseRecord =
          cur.capturedRoll.where((r) => r.id == targetId).firstOrNull ??
              cur.capturedRoll
                  .where((r) => r.effectiveStackId == targetId)
                  .lastOrNull;
    } else {
      baseRecord = cur.selectedVideoClip == null ? cur.selectedCapture : null;
    }
    if (baseRecord == null || baseRecord.isDeveloping) {
      return SynchronousFuture<CapturedFrameRecord?>(null);
    }
    final FilmStockPreset targetStock;
    final FilmRecipe targetRecipe;
    final FilmPushPullStop targetPushPull = baseRecord.pushPullStop;
    if (stockOverride != null) {
      targetStock = _bridge.presetForStock(stockOverride);
      final unpushed =
          targetPushPull.removeFromRecipe(baseRecord.recipeSnapshot);
      final merged =
          targetStock.recipe.applyFilmSimPreservingRawDevelop(unpushed);
      targetRecipe = _bridge.sanitize(targetPushPull.applyToBaseRecipe(merged));
    } else {
      targetStock = baseRecord.stockPreset;
      targetRecipe = baseRecord.recipeSnapshot;
    }
    final previousActiveRenderId =
        cur.activeRenderIdByStackId[baseRecord.effectiveStackId] ??
            baseRecord.id;
    return _createAndDevelopStackedRender(
      baseRecord: baseRecord,
      targetStockPreset: targetStock,
      targetRecipe: targetRecipe,
      targetPushPullStop: targetPushPull,
      targetCropFactor: baseRecord.cropFactor,
      targetLensFocalMm: baseRecord.lensFocalMm,
      targetShowFullNegative: baseRecord.showFullNegative,
      initialPreviewBytes: baseRecord.developed.previewBmpBytes,
      initialScopes: baseRecord.developed.scopes,
      previousActiveRenderId: previousActiveRenderId,
      clearEditDocument: stockOverride != null,
    );
  }

  String _allocateVariantExportBasename(
    CapturedFrameRecord baseRecord,
    int newOrdinal,
  ) {
    final rawBase = baseRecord.effectiveExportBasename.replaceFirst(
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
    while (existing
        .contains('$rawBase${AppConstants.renderVariantIdInfix}$suffix')) {
      suffix += 1;
    }
    return '$rawBase${AppConstants.renderVariantIdInfix}$suffix';
  }

  Future<CapturedFrameRecord?> _createAndDevelopStackedRender({
    required CapturedFrameRecord baseRecord,
    required FilmStockPreset targetStockPreset,
    required FilmRecipe targetRecipe,
    required FilmPushPullStop targetPushPullStop,
    required double targetCropFactor,
    required double targetLensFocalMm,
    required bool targetShowFullNegative,
    required Uint8List initialPreviewBytes,
    required FrameScopes initialScopes,
    required String previousActiveRenderId,
    FrbPhotoEditDocument? targetEditDocument,
    bool clearEditDocument = false,
  }) =>
      Zone.root.run<Future<CapturedFrameRecord?>>(() async {
        final cur = _currentState;
        final stackId = baseRecord.effectiveStackId;
        final rawOwnerId = baseRecord.effectiveRawOwnerId;
        final allRecords = <CapturedFrameRecord>[
          ...cur.capturedRoll,
          ...cur.trashedRoll,
        ];
        final newOrdinal = nextRenderVariantOrdinal(stackId, allRecords);
        final newRenderId = nextRenderVariantId(stackId, allRecords);
        final variantBasename =
            _allocateVariantExportBasename(baseRecord, newOrdinal);

        final provisional = baseRecord.copyWith(
          id: newRenderId,
          stackId: stackId,
          rawOwnerId: rawOwnerId,
          renderOrdinal: newOrdinal,
          stockPreset: targetStockPreset,
          recipeSnapshot: targetRecipe,
          baseRecipeSnapshot: targetStockPreset.recipe,
          pushPullStop: targetPushPullStop,
          cropFactor: targetCropFactor,
          lensFocalMm: targetLensFocalMm,
          showFullNegative: targetShowFullNegative,
          exportBasename: variantBasename,
          clearSavedJpegLibraryUri: true,
          clearSavedDngLibraryUri: true,
          clearSavedPhotosLibraryUri: true,
          hasUnsavedEdits: true,
          isDeveloping: true,
          isRawOnly: false,
          clearTrashedAt: true,
          editDocument: clearEditDocument ? null : targetEditDocument,
          clearEditDocument: clearEditDocument,
          developed: DevelopedFrameSummary(
            width: baseRecord.developed.width,
            height: baseRecord.developed.height,
            previewBmpBytes: initialPreviewBytes,
            ungradedBmpBytes: baseRecord.developed.hasInMemoryUngradedPreview
                ? baseRecord.developed.ungradedBmpBytes
                : null,
            scopes: initialScopes,
            executionBackend: baseRecord.developed.executionBackend,
            processingTimeMs: 0.0,
            developedSizeBytes: initialPreviewBytes.length,
            negativeSizeBytes: baseRecord.developed.negativeSizeBytes,
          ),
        );

        final anchorIdx = cur.capturedRoll
            .lastIndexWhere((r) => r.effectiveStackId == stackId);
        final insertAt = anchorIdx >= 0 ? anchorIdx + 1 : 0;
        final rollWithProvisional =
            List<CapturedFrameRecord>.of(cur.capturedRoll)
              ..insert(insertAt, provisional);
        final nextActiveMap = Map<String, String>.unmodifiable(<String, String>{
          ...cur.activeRenderIdByStackId,
          stackId: newRenderId,
        });
        _clearFramedPreviewCache();
        _runWithImplicitRedevelopSuppressed(() {
          _setState(
            cur.copyWith(
              capturedRoll: rollWithProvisional,
              activeRenderIdByStackId: nextActiveMap,
              selectedRollItemId: stackId,
              selectedCaptureIndex: insertAt,
              clearSelectedVideoClipId: true,
              activeWorkspace: WorkspaceTab.darkroom,
              captureStatus: CaptureStatusInProgress(
                stageDescription: 'Developing render $newRenderId…',
              ),
            ),
          );
        });

        final flushCompleter = Completer<void>();
        _trackInFlightCaptureFlush(newRenderId, flushCompleter.future);
        try {
          await _awaitInFlightCaptureFlush(rawOwnerId);
          if (baseRecord.id != rawOwnerId) {
            await _awaitInFlightCaptureFlush(baseRecord.id);
          }
          final developed = await _captureQueue
              .enqueueCustomTask<(DevelopedPhotoResult, Uint8List?)>(
            frameId: newRenderId,
            task: () => _developStackedVariantPayload(
              sourceOwnerId: rawOwnerId,
              fallbackSourceId: baseRecord.id,
              variantTemplate: provisional,
              targetRecipe: targetRecipe,
              stockId: targetStockPreset.id,
            ),
          );
          if (_session == null ||
              developed == null ||
              _isFrameCancelledOrTrashed(newRenderId)) {
            _removeProvisionalCaptureOnErrorOrCancel(newRenderId);
            return null;
          }
          final (rawDeveloped, sourceExifBytes) = developed;
          final restampedJpeg = _restampEncodedPhotoForRecord(
            record: provisional,
            targetRecipe: targetRecipe,
            encodedBytes: rawDeveloped.jpegBytes,
            existingEncodedBytes: sourceExifBytes,
          );
          final restampedResult = DevelopedPhotoResult(
            width: rawDeveloped.width,
            height: rawDeveloped.height,
            jpegBytes: restampedJpeg,
            previewBmpBytes: rawDeveloped.previewBmpBytes,
            ungradedBmpBytes: rawDeveloped.ungradedBmpBytes,
            scopes: rawDeveloped.scopes,
            executionBackend: rawDeveloped.executionBackend,
            processingTimeMs: rawDeveloped.processingTimeMs,
            dngBytes: null,
          );
          final finalRecord = provisional.copyWith(
            isDeveloping: false,
            isRawOnly: false,
            editDocument: clearEditDocument ? null : targetEditDocument,
            clearEditDocument: clearEditDocument,
            developed: DevelopedFrameSummary(
              width: restampedResult.width,
              height: restampedResult.height,
              previewBmpBytes: restampedResult.previewBmpBytes,
              ungradedBmpBytes: restampedResult.ungradedBmpBytes,
              scopes: restampedResult.scopes,
              executionBackend: restampedResult.executionBackend,
              processingTimeMs: restampedResult.processingTimeMs,
              developedSizeBytes: restampedJpeg.length,
              negativeSizeBytes: baseRecord.developed.negativeSizeBytes,
            ),
          );
          await _rollStore.persistStackedRender(finalRecord, restampedResult);
          if (_session == null || _isFrameCancelledOrTrashed(newRenderId)) {
            await _rollStore.deleteFramePermanently(newRenderId);
            _removeProvisionalCaptureOnErrorOrCancel(newRenderId);
            return null;
          }
          final latest = _currentState;
          final existingIdx =
              latest.capturedRoll.indexWhere((r) => r.id == newRenderId);
          final updatedRoll = existingIdx >= 0
              ? (List<CapturedFrameRecord>.of(latest.capturedRoll)
                ..[existingIdx] = finalRecord)
              : <CapturedFrameRecord>[finalRecord, ...latest.capturedRoll];
          if (finalRecord.hasLoadedPreview) {
            _touchPreviewLru(finalRecord.id);
          }
          final banner = _pushQuickUndoEntry(
            label: 'New render · $newRenderId (${targetStockPreset.name})',
            actionKind: QuickUndoActionKind.photoLookOrFrameEdit,
            createdStackRenderId: newRenderId,
            previousActiveRenderId: previousActiveRenderId,
          );
          _clearFramedPreviewCache();
          _commitTrashOrUndoState(
            latest.copyWith(
              capturedRoll: updatedRoll,
              quickUndoBanner: banner,
              quickUndoStackLabel: banner.label,
              captureStatus: CaptureStatusSucceeded(
                summary:
                    'Saved new render $newRenderId (${targetStockPreset.name})',
                processingTimeMs: restampedResult.processingTimeMs,
              ),
            ),
          );
          _evictOverflowPreviewsIfNeeded();
          unawaited(refreshStorageBreakdown());
          return finalRecord;
        } on Object catch (err) {
          _removeProvisionalCaptureOnErrorOrCancel(newRenderId);
          _reportIoError('savePhotoEditAsNewRender($newRenderId)', err);
          return null;
        } finally {
          if (!flushCompleter.isCompleted) {
            flushCompleter.complete();
          }
        }
      });

  Future<(DevelopedPhotoResult, Uint8List?)> _developStackedVariantPayload({
    required String sourceOwnerId,
    required String fallbackSourceId,
    required CapturedFrameRecord variantTemplate,
    required FilmRecipe targetRecipe,
    required FilmStockId stockId,
  }) async {
    final effectiveRecipe = variantTemplate.showFullNegative
        ? targetRecipe.copyWith(
            framingMask: FramingAspectRatio.openGate.toRust())
        : targetRecipe;
    final effectiveCrop = variantTemplate.showFullNegative
        ? LayoutConstants.unscaledCropFactor
        : variantTemplate.cropFactor;
    final format = variantTemplate.photoFormat.toRust;
    final quality = _currentState.photoCompressionQuality;

    if (variantTemplate.summary.hasNegative) {
      final dngBytes = await _rollStore.readNegative(sourceOwnerId) ??
          (fallbackSourceId != sourceOwnerId
              ? await _rollStore.readNegative(fallbackSourceId)
              : null) ??
          await _loadRawNegativeForEdit(sourceOwnerId);
      if (dngBytes != null && dngBytes.isNotEmpty) {
        final developed = await _captureWorker.developDngFileBytesCropped(
          dngBytes: dngBytes,
          recipe: effectiveRecipe,
          stockId: stockId,
          cropFactor: effectiveCrop,
          jpegQuality: quality,
          format: format,
        );
        return (developed, dngBytes);
      }
    }

    final originalJpeg = await _rollStore.readOriginalJpeg(sourceOwnerId) ??
        (fallbackSourceId != sourceOwnerId
            ? await _rollStore.readOriginalJpeg(fallbackSourceId)
            : null);
    if (originalJpeg != null && originalJpeg.isNotEmpty) {
      final developed = await _captureWorker.developEncodedPhotoCropped(
        encodedBytes: originalJpeg,
        recipe: effectiveRecipe,
        stockId: stockId,
        cropFactor: effectiveCrop,
        jpegQuality: quality,
        format: format,
      );
      return (developed, originalJpeg);
    }

    final ungraded = await _rollStore.readUngradedPreview(sourceOwnerId);
    final developed = await _captureWorker.developEncodedPhotoCropped(
      encodedBytes: ungraded,
      recipe: effectiveRecipe,
      stockId: stockId,
      cropFactor: LayoutConstants.unscaledCropFactor,
      jpegQuality: quality,
      format: format,
    );
    return (developed, null);
  }

  /// "Remove Render — Keep RAW" (`S61.2`):
  /// - Multi-render stack (`stackRenders.length > 1`): soft-trashes only [renderId]
  ///   and switches to the adjacent sibling render in-place (`0` gallery jump),
  ///   leaving `<effectiveRawOwnerId>/negative.dng` untouched.
  /// - Single-render RAW photo (`stackRenders.length == 1 && summary.hasNegative`):
  ///   converts [renderId] via `_rollStore.convertCaptureToRawOnly` to
  ///   `isRawOnly: true` (`developedSizeBytes == 0`, `hasRenderedOutput == false`,
  ///   `canPruneRawNegative == false`) with a 1-tap `QuickUndo` that re-develops
  ///   from the preserved DNG negative.
  Future<bool> removeCaptureRenderById(String renderId) async {
    final trimmed = renderId.trim();
    if (trimmed.isEmpty) {
      return false;
    }
    await _awaitInFlightCaptureFlush(trimmed);
    final current = _currentStateOrNull;
    if (current == null) {
      return false;
    }
    final idx = current.capturedRoll.indexWhere((r) => r.id == trimmed);
    if (idx < 0) {
      return false;
    }
    final record = current.capturedRoll[idx];
    if (record.isDeveloping || record.isRawOnly) {
      return false;
    }
    final stackId = record.effectiveStackId;
    final stackRenders = current.capturedRoll
        .where((r) => r.effectiveStackId == stackId)
        .toList(growable: false);
    if (stackRenders.length > 1) {
      await trashPhotoById(trimmed);
      return true;
    }
    if (!record.summary.hasNegative) {
      return false;
    }

    Uint8List ungradedPreview = record.summary.ungradedBmpBytes;
    if (ungradedPreview.isEmpty) {
      try {
        ungradedPreview = await _rollStore.readUngradedPreview(trimmed);
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: readUngradedPreview fallback for $trimmed: $err',
        );
      }
    }

    final rawOnlyRecord = await _rollStore.convertCaptureToRawOnly(
      trimmed,
      ungradedPreviewBmpOrJpeg:
          ungradedPreview.isNotEmpty ? ungradedPreview : null,
      currentRecord: record,
    );
    if (rawOnlyRecord == null || _session == null) {
      return false;
    }

    final existingPaths = _fileBackedCapturePaths[trimmed];
    if (existingPaths != null) {
      _fileBackedCapturePaths.remove(trimmed);
    }

    final latest = _currentStateOrNull;
    if (latest == null) {
      return false;
    }
    final latestIdx = latest.capturedRoll.indexWhere((r) => r.id == trimmed);
    if (latestIdx < 0) {
      return false;
    }
    final updatedRoll = List<CapturedFrameRecord>.of(latest.capturedRoll)
      ..[latestIdx] = rawOnlyRecord;
    if (rawOnlyRecord.hasLoadedPreview) {
      _touchPreviewLru(rawOnlyRecord.id);
    }
    final banner = _pushPhotoLookOrFrameQuickUndo(
      label: 'Removed render · ${record.id} (kept RAW)',
      previousPhoto: record,
      needsArchiveRedevelop: true,
    );
    _clearFramedPreviewCache();
    _commitTrashOrUndoState(
      latest.copyWith(
        capturedRoll: updatedRoll,
        quickUndoBanner: banner,
        quickUndoStackLabel: banner.label,
        captureStatus: CaptureStatusSucceeded(
          summary:
              'Removed rendered photo for ${record.id} (kept RAW negative)',
          processingTimeMs: 0.0,
        ),
      ),
    );
    unawaited(refreshStorageBreakdown());
    return true;
  }

  /// Target-ID-bound Darkroom trash/cancel action (`D-5`, `S61.2`).
  ///
  /// - Video clips route to [trashVideoClipById].
  /// - When [entireStack] is `true`, routes to [trashEntireStackById].
  /// - Otherwise trashes/cancels the specified [renderId] (or the active render
  ///   of [itemId]), switching in-place to the next sibling render on multi-render
  ///   stacks or advancing to the immediate next item in `unifiedRollItems`.
  Future<void> trashRollItemById(
    String itemId, {
    String? renderId,
    bool entireStack = false,
  }) {
    final trimmedItem = itemId.trim();
    if (trimmedItem.isEmpty) {
      return SynchronousFuture<void>(null);
    }
    final cur = _currentState;
    final matchingVideo = cur.capturedVideoClips
        .where((c) => c.id == trimmedItem || c.effectiveStackId == trimmedItem)
        .firstOrNull;
    if (matchingVideo != null) {
      if (entireStack) {
        return trashEntireVideoStackById(matchingVideo.effectiveStackId);
      }
      final targetClipId = (renderId != null && renderId.trim().isNotEmpty)
          ? renderId.trim()
          : (cur.capturedVideoClips.any((c) => c.id == trimmedItem)
              ? trimmedItem
              : (cur.activeRenderIdByStackId[matchingVideo.effectiveStackId] ??
                  matchingVideo.id));
      return trashVideoClipById(targetClipId);
    }
    if (entireStack) {
      final stackMatch = cur.capturedRoll
          .where(
              (r) => r.effectiveStackId == trimmedItem || r.id == trimmedItem)
          .firstOrNull;
      return trashEntireStackById(stackMatch?.effectiveStackId ?? trimmedItem);
    }
    if (renderId != null && renderId.trim().isNotEmpty) {
      return trashPhotoById(renderId.trim());
    }
    final stackItems = groupCapturesIntoStackItems(
      cur.capturedRoll,
      activeRenderIdByStackId: cur.activeRenderIdByStackId,
    );
    for (final stackItem in stackItems) {
      if (stackItem.stackId == trimmedItem) {
        return trashPhotoById(stackItem.photo.id);
      }
    }
    return trashPhotoById(trimmedItem);
  }

  /// Moves every sibling render in [stackId] to `trashedRoll` (cancelling any
  /// developing variants) and advances selection to the next item in
  /// `unifiedRollItems` (`S61.2`).
  Future<void> trashEntireStackById(String stackId) {
    final trimmed = stackId.trim();
    if (trimmed.isEmpty) {
      return SynchronousFuture<void>(null);
    }
    final current = _currentState;
    final members = current.capturedRoll
        .where((r) => r.effectiveStackId == trimmed)
        .toList(growable: false);
    if (members.isEmpty) {
      if (current.inFlightCaptureFrameId == trimmed) {
        return trashPhotoById(trimmed);
      }
      return SynchronousFuture<void>(null);
    }
    if (members.length == 1) {
      return trashPhotoById(members.single.id);
    }
    if (current.filmLabGradesSelectedPhoto &&
        current.selectedCapture?.effectiveStackId == trimmed) {
      finishPhotoEdit(keepChanges: false, returnTo: current.activeWorkspace);
    }
    final postEdit = _currentState;
    final liveMembers = postEdit.capturedRoll
        .where((r) => r.effectiveStackId == trimmed)
        .toList(growable: false);
    if (liveMembers.isEmpty) {
      return SynchronousFuture<void>(null);
    }
    final removedIds = <String>{for (final m in liveMembers) m.id};
    if (_activeDngPreviewSessionCaptureId != null &&
        removedIds.contains(_activeDngPreviewSessionCaptureId)) {
      _closeActiveDngPreviewSession();
    }
    final nowUtc = _clockNow().toUtc();
    final trashedMembers = <CapturedFrameRecord>[];
    final cleanSnapshots = <CapturedFrameRecord>[];
    final discardFutures = <Future<void>>[];
    for (final member in liveMembers) {
      if (member.isDeveloping) {
        _cancelledOrTrashedFrameIds.add(member.id);
        _captureQueue.cancelByFrameId(member.id);
        discardFutures.add(_discardPendingCaptureForFrame(member.id));
        _rollbackReservedExposureForFrame(parseRollFrameNumber(member.id));
        _cleanupInMemoryPhotoReferences(member.id, member);
      } else {
        cleanSnapshots.add(member.copyWith(clearTrashedAt: true));
        final trashed = member.copyWith(trashedAt: nowUtc);
        trashedMembers.add(trashed);
        if (trashed.hasLoadedPreview) {
          _touchPreviewLru(member.id);
        } else {
          _loadedPreviewLruIds.remove(member.id);
        }
      }
    }
    final nextCapturedRoll = postEdit.capturedRoll
        .where((r) => !removedIds.contains(r.id))
        .toList(growable: false);
    final nextTrashedRoll = <CapturedFrameRecord>[
      ...trashedMembers,
      for (final existing in postEdit.trashedRoll)
        if (!removedIds.contains(existing.id)) existing,
    ];
    final previousActiveId = postEdit.activeRenderIdByStackId[trimmed];
    final selection = _resolveSelectionAfterRemovingIds(
      current: postEdit,
      removedIds: removedIds,
      nextCapturedRoll: nextCapturedRoll,
    );
    QuickUndoBannerState? banner;
    if (cleanSnapshots.isNotEmpty) {
      banner = _pushQuickUndoEntry(
        label:
            'Moved stack $trimmed (${cleanSnapshots.length} renders) to Trash',
        actionKind: QuickUndoActionKind.trashPhoto,
        photoSnapshot: cleanSnapshots.first,
        batchTrashedPhotos: cleanSnapshots,
        previousActiveRenderId: previousActiveId,
      );
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    _commitTrashOrUndoState(
      _applySelectionAndBanner(
        postEdit.copyWith(
          capturedRoll: nextCapturedRoll,
          trashedRoll: nextTrashedRoll,
        ),
        selection: selection,
        banner: banner,
      ),
    );
    _ensureSelectedPhotoPreviewLoaded(selection.newlySelectedPhoto);
    final updateFuture = _updatePhotosMetadataSequentially(trashedMembers);
    return discardFutures.isEmpty
        ? updateFuture
        : Future.wait<void>(<Future<void>>[updateFuture, ...discardFutures])
            .then<void>((_) {});
  }

  /// Selects a captured frame in the Darkroom contact sheet roll; the photo
  /// becomes the selected roll item, so any selected video clip is cleared.
  void selectCapturedFrame(int index) {
    final cur = _currentState;
    if (index < 0 || index >= cur.capturedRoll.length) {
      return;
    }
    final record = cur.capturedRoll[index];
    selectStackRender(record.effectiveStackId, record.id);
  }

  /// Selects the given [RollItem] in the Darkroom.
  void selectRollItem(RollItem item) {
    switch (item) {
      case PhotoRollItem(:final photo, :final stackId):
        if (_currentState.capturedRoll.any((p) => p.id == photo.id)) {
          selectStackRender(stackId, photo.id);
        } else {
          selectRollItemById(photo.id);
        }
      case VideoRollItem(:final id, :final effectiveStackId):
        selectVideoStackRender(effectiveStackId, id);
    }
  }

  /// Selects the previous roll item in the unified roll sequence.
  void selectPreviousRollItem() => _stepRollItemSelection(-1);

  /// Selects the next roll item in the unified roll sequence.
  void selectNextRollItem() => _stepRollItemSelection(1);

  void _stepRollItemSelection(int delta) {
    final items = _currentState.unifiedRollItems;
    if (items.isEmpty) {
      return;
    }
    final current = _currentState.selectedRollItem;
    final currentIndex = current == null
        ? 0
        : items.indexWhere(
            (item) => switch ((item, current)) {
              (
                PhotoRollItem(stackId: final a),
                PhotoRollItem(stackId: final b),
              ) =>
                a == b,
              (
                VideoRollItem(effectiveStackId: final a),
                VideoRollItem(effectiveStackId: final b),
              ) =>
                a == b,
              (PhotoRollItem(), VideoRollItem()) ||
              (VideoRollItem(), PhotoRollItem()) =>
                item.id == current.id,
            },
          );
    final nextIndex = currentIndex + delta;
    if (currentIndex >= 0 && nextIndex >= 0 && nextIndex < items.length) {
      selectRollItem(items[nextIndex]);
    }
  }
}
