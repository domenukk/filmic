part of 'filmic_controller.dart';

const String _movSuffix = '.mov';
const String _quicktimeMime = 'video/quicktime';
const String _mp4Mime = 'video/mp4';
const String _contentUriSchemePrefix = 'content://';
const String _fileUriSchemePrefix = 'file://';
const String _libraryExportRemovalCancelledMessage =
    'Library export removal was cancelled';

/// RAW `.dng` negative pruning (zero-RAM soft-prune with 1-tap Quick Undo),
/// photo & video single-export removal (including Android `MediaStore` and
/// Apple `PHPhotoLibrary` URI deletion), OS media library RAW saving preferences,
/// and Darkroom RAW/video export & share actions for [FilmicStudioController].
extension FilmicStudioControllerExportsAndPruneX on FilmicStudioController {
  /// Configures whether 16-bit RAW `.dng` negatives are automatically saved
  /// alongside JPEGs to the OS media library (`DCIM/Filmic` / Photos / `Pictures/Filmic`).
  void setSaveRawDngToLibrary(bool enabled) {
    if (_currentState.saveRawDngToLibrary == enabled) {
      return;
    }
    _setState(_currentState.copyWith(saveRawDngToLibrary: enabled));
  }

  /// Losslessly recompresses the selected Darkroom photo's `.dng` negative in
  /// place via Rust `compressDngArchivalLossless` (DNG 1.4 Deflate + horizontal
  /// predictor), updating resident size telemetry and surfacing byte savings.
  Future<ArchivalDngReport?> archiveSelectedCaptureDngLossless() {
    if (_currentState.selectedVideoClip != null) {
      return SynchronousFuture<ArchivalDngReport?>(null);
    }
    final selected = _currentState.selectedCapture;
    if (selected == null ||
        selected.isDeveloping ||
        !selected.developed.hasNegative) {
      return SynchronousFuture<ArchivalDngReport?>(null);
    }
    return archiveCaptureDngLosslessById(selected.id);
  }

  /// Losslessly archives `<rawOwnerId>/negative.dng` for [frameId] in place via
  /// Rust `compressDngArchivalLossless` and updates all stack siblings sharing
  /// that RAW negative.
  Future<ArchivalDngReport?> archiveCaptureDngLosslessById(
    String frameId,
  ) async {
    final trimmed = frameId.trim();
    if (trimmed.isEmpty || kIsWeb) {
      return null;
    }
    await _awaitInFlightCaptureFlush(trimmed);
    final current = _currentStateOrNull;
    if (current == null) {
      return null;
    }
    final record = current.capturedRoll
        .where((f) => f.id == trimmed)
        .firstOrNull;
    if (record == null ||
        record.isDeveloping ||
        !record.developed.hasNegative) {
      return null;
    }
    final ownerId = record.effectiveRawOwnerId;
    final savePaths = await _rollStore.loadSavePaths(
      ownerId,
      hasNegative: true,
      photoFormat: record.photoFormat,
    );
    final dngPath =
        savePaths?.dngPath ??
        _fileBackedCapturePaths[ownerId]?.dngPath ??
        _fileBackedCapturePaths[record.id]?.dngPath;
    if (dngPath == null || dngPath.trim().isEmpty) {
      _setState(
        _currentState.copyWith(
          captureStatus: const CaptureStatusFailed(
            errorMessage: S79GradingStrings.archiveLosslessUnavailableSummary,
          ),
        ),
      );
      return null;
    }
    try {
      final report = await _bridge.compressDngArchivalLossless(path: dngPath);
      final latest = _currentStateOrNull;
      if (latest == null) {
        return report;
      }
      final archivedBytes = report.archivedBytes.toInt();
      final originalBytes = report.originalBytes.toInt();
      final savedBytes = originalBytes > archivedBytes
          ? originalBytes - archivedBytes
          : 0;
      if (report.outcome == ArchivalDngOutcome.compressed) {
        final siblingIds = <String>{
          ownerId,
          record.id,
          for (final r in latest.capturedRoll)
            if (r.effectiveRawOwnerId == ownerId) r.id,
          for (final r in latest.trashedRoll)
            if (r.effectiveRawOwnerId == ownerId) r.id,
        };
        final activeSessionId = _activeDngPreviewSessionCaptureId;
        if (activeSessionId != null && siblingIds.contains(activeSessionId)) {
          _closeActiveDngPreviewSession();
        }
        final cachedNegId = _cachedRawNegativeId;
        if (cachedNegId != null && siblingIds.contains(cachedNegId)) {
          _cachedRawNegativeId = null;
          _cachedRawNegativeBytes = null;
        }
        await _rollStore.updateSharedNegativeSizeBytes(
          rawOwnerId: ownerId,
          negativeSizeBytes: archivedBytes,
        );
      }
      CapturedFrameRecord withArchivedSize(CapturedFrameRecord r) =>
          r.effectiveRawOwnerId == ownerId
          ? r.copyWith(
              developed: DevelopedFrameSummary(
                width: r.developed.width,
                height: r.developed.height,
                previewBmpBytes: r.developed.previewBmpBytes,
                ungradedBmpBytes: r.developed.hasInMemoryUngradedPreview
                    ? r.developed.ungradedBmpBytes
                    : null,
                scopes: r.developed.scopes,
                executionBackend: r.developed.executionBackend,
                processingTimeMs: r.developed.processingTimeMs,
                developedSizeBytes: r.developed.developedSizeBytes,
                negativeSizeBytes: archivedBytes,
              ),
            )
          : r;
      final latestAfterPersist = _currentStateOrNull;
      if (latestAfterPersist == null) {
        return report;
      }
      final updatedRoll = report.outcome == ArchivalDngOutcome.compressed
          ? latestAfterPersist.capturedRoll
                .map(withArchivedSize)
                .toList(growable: false)
          : latestAfterPersist.capturedRoll;
      final updatedTrash = report.outcome == ArchivalDngOutcome.compressed
          ? latestAfterPersist.trashedRoll
                .map(withArchivedSize)
                .toList(growable: false)
          : latestAfterPersist.trashedRoll;
      final summary = switch (report.outcome) {
        ArchivalDngOutcome.compressed =>
          savedBytes > 0
              ? '${S79GradingStrings.archiveLosslessSavedPrefix}'
                    '${FmcByteFormat.formatBytes(savedBytes)}'
              : S79GradingStrings.archiveLosslessCompressedPrefix,
        ArchivalDngOutcome.alreadyCompressed =>
          S79GradingStrings.archiveLosslessAlreadyCompressedSummary,
        ArchivalDngOutcome.notApplicable =>
          S79GradingStrings.archiveLosslessNotApplicableSummary,
      };
      _setState(
        latestAfterPersist.copyWith(
          capturedRoll: updatedRoll,
          trashedRoll: updatedTrash,
          captureStatus: CaptureStatusSucceeded(
            summary: summary,
            processingTimeMs: AppConstants.nominalFastActionProcessingTimeMs,
          ),
        ),
      );
      if (report.outcome == ArchivalDngOutcome.compressed) {
        unawaited(refreshStorageBreakdown());
      }
      return report;
    } on Object catch (err) {
      _reportIoError('archiveCaptureDngLosslessById($trimmed)', err);
      return null;
    }
  }

  /// Prunes the internal `negative.dng` of the currently selected Darkroom photo
  /// while keeping its developed JPEG, previews, and recipe intact.
  ///
  /// Snapshots the selected `frameId` immediately at call entry (`D-5`).
  Future<bool> pruneSelectedCaptureRawNegative() {
    if (_currentState.selectedVideoClip != null) {
      return SynchronousFuture<bool>(false);
    }
    final selected = _currentState.selectedCapture;
    if (selected == null ||
        selected.isDeveloping ||
        selected.isRawOnly ||
        !selected.developed.hasNegative) {
      return SynchronousFuture<bool>(false);
    }
    return pruneCaptureRawNegativeById(selected.id);
  }

  /// Stack-aware zero-RAM soft-prune of `<rawOwnerId>/negative.dng` ->
  /// `<rawOwnerId>/negative.pruned.dng` for [frameId], clearing `hasNegative`
  /// across **every** sibling render sharing `effectiveRawOwnerId` in
  /// `capturedRoll` and `trashedRoll` while refusing to prune `isRawOnly` or
  /// unrendered stacks (`S61.2`).
  Future<bool> pruneCaptureRawNegativeById(String frameId) async {
    final trimmed = frameId.trim();
    if (trimmed.isEmpty) {
      return false;
    }
    await _awaitInFlightCaptureFlush(trimmed);
    final current = _currentStateOrNull;
    if (current == null) {
      return false;
    }
    final idx = current.capturedRoll.indexWhere((f) => f.id == trimmed);
    if (idx < 0) {
      return false;
    }
    final frame = current.capturedRoll[idx];
    if (frame.isDeveloping || frame.isRawOnly || !frame.developed.hasNegative) {
      return false;
    }
    final ownerId = frame.effectiveRawOwnerId;
    final siblingIdsToFlush = <String>{
      for (final r in current.capturedRoll)
        if (r.effectiveRawOwnerId == ownerId) r.id,
    };
    for (final siblingId in siblingIdsToFlush) {
      if (siblingId != trimmed) {
        await _awaitInFlightCaptureFlush(siblingId);
      }
    }

    final postFlush = _currentStateOrNull;
    if (postFlush == null) {
      return false;
    }
    final prunableStats = computeDeduplicatedPrunableRawStats(
      postFlush.capturedRoll,
    );
    if (!prunableStats.prunableRawOwnerIds.contains(ownerId)) {
      return false;
    }
    final prePruneSnapshots = <CapturedFrameRecord>[
      for (final r in <CapturedFrameRecord>[
        ...postFlush.capturedRoll,
        ...postFlush.trashedRoll,
      ])
        if (r.effectiveRawOwnerId == ownerId && r.developed.hasNegative) r,
    ];
    if (prePruneSnapshots.isEmpty) {
      return false;
    }

    final outcome = await _rollStore.softPruneFrameNegatives(
      <CapturedFrameRecord>[frame],
    );
    if (outcome.prunedRecords.isEmpty) {
      return false;
    }
    final reclaimedBytes = outcome.reclaimedBytes;
    final affectedIds = <String>{
      ownerId,
      for (final r in prePruneSnapshots) r.id,
      for (final r in outcome.prunedRecords) r.id,
    };
    _evictCachedNegativePathsForIds(affectedIds);

    final latest = _currentStateOrNull;
    if (latest == null) {
      return false;
    }
    final updatedRoll = <CapturedFrameRecord>[
      for (final r in latest.capturedRoll)
        (r.effectiveRawOwnerId == ownerId || affectedIds.contains(r.id))
            ? _toPrunedRecordState(r)
            : r,
    ];
    final updatedTrashed = <CapturedFrameRecord>[
      for (final r in latest.trashedRoll)
        (r.effectiveRawOwnerId == ownerId || affectedIds.contains(r.id))
            ? _toPrunedRecordState(r)
            : r,
    ];
    if (identical(updatedRoll, latest.capturedRoll) &&
        identical(updatedTrashed, latest.trashedRoll)) {
      return false;
    }

    final bannerLabel = reclaimedBytes > 0
        ? '${FilmicDarkroomStrings.undoLabelPrunedRawPrefix}${frame.effectiveStackId} '
              '(${FmcByteFormat.formatBytes(reclaimedBytes)})'
        : '${FilmicDarkroomStrings.undoLabelPrunedRawPrefix}${frame.effectiveStackId}';
    final banner = _pushPruneRawQuickUndo(
      label: bannerLabel,
      actionKind: QuickUndoActionKind.pruneRaw,
      prePruneSnapshots: prePruneSnapshots,
    );
    final isSelected =
        latest.selectedVideoClip == null &&
        latest.selectedCapture?.effectiveRawOwnerId == ownerId;

    _commitTrashOrUndoState(
      latest.copyWith(
        capturedRoll: updatedRoll,
        trashedRoll: updatedTrashed,
        clearInspectedDngMetadata: isSelected,
        quickUndoBanner: banner,
        quickUndoStackLabel: banner.label,
        captureStatus: CaptureStatusSucceeded(
          summary:
              'Pruned RAW negative for ${frame.effectiveStackId} (kept developed renders)',
          processingTimeMs: 0.0,
        ),
      ),
    );
    unawaited(refreshStorageBreakdown());
    return true;
  }

  /// Soft-prunes shared `negative.dng` files across all eligible Darkroom stacks
  /// (`computeDeduplicatedPrunableRawStats` — skipping `isRawOnly` and
  /// `isDeveloping` entries) in a single `roll_index.json` commit, returning
  /// the deduplicated count of pruned RAW negatives (`S61.2`).
  Future<int> pruneAllRollRawNegatives() async {
    final initialStats = computeDeduplicatedPrunableRawStats(
      _currentState.capturedRoll,
    );
    if (initialStats.prunableRawOwnerIds.isEmpty) {
      return 0;
    }
    final initialIds = _currentState.capturedRoll
        .where(
          (f) =>
              initialStats.prunableRawOwnerIds.contains(f.effectiveRawOwnerId),
        )
        .map((f) => f.id)
        .toList(growable: false);
    for (final id in initialIds) {
      await _awaitInFlightCaptureFlush(id);
    }

    final current = _currentStateOrNull;
    if (current == null) {
      return 0;
    }
    final liveStats = computeDeduplicatedPrunableRawStats(current.capturedRoll);
    if (liveStats.prunableRawOwnerIds.isEmpty) {
      return 0;
    }
    final targetFrames = current.capturedRoll
        .where(
          (f) =>
              liveStats.prunableRawOwnerIds.contains(f.effectiveRawOwnerId) &&
              f.developed.hasNegative &&
              !f.isDeveloping &&
              !f.isRawOnly,
        )
        .toList(growable: false);
    if (targetFrames.isEmpty) {
      return 0;
    }

    final prePruneCandidates = <CapturedFrameRecord>[
      ...current.capturedRoll,
      ...current.trashedRoll,
    ];
    final outcome = await _rollStore.softPruneFrameNegatives(targetFrames);
    if (outcome.prunedRecords.isEmpty) {
      return 0;
    }
    final prunedOwnerIds = <String>{
      for (final r in outcome.prunedRecords) r.effectiveRawOwnerId,
    };
    final prunedCount = prunedOwnerIds.length;
    final prunedIds = <String>{
      ...prunedOwnerIds,
      for (final r in outcome.prunedRecords) r.id,
    };
    final prePruneSnapshots = <CapturedFrameRecord>[
      for (final f in prePruneCandidates)
        if ((prunedOwnerIds.contains(f.effectiveRawOwnerId) ||
                prunedIds.contains(f.id)) &&
            f.developed.hasNegative)
          f,
    ];
    _evictCachedNegativePathsForIds(prunedIds);

    final latest = _currentStateOrNull;
    if (latest != null) {
      final updatedRoll = <CapturedFrameRecord>[
        for (final f in latest.capturedRoll)
          (prunedOwnerIds.contains(f.effectiveRawOwnerId) ||
                  prunedIds.contains(f.id))
              ? _toPrunedRecordState(f)
              : f,
      ];
      final updatedTrashed = <CapturedFrameRecord>[
        for (final f in latest.trashedRoll)
          (prunedOwnerIds.contains(f.effectiveRawOwnerId) ||
                  prunedIds.contains(f.id))
              ? _toPrunedRecordState(f)
              : f,
      ];
      final clearInspected =
          latest.selectedVideoClip == null &&
          latest.selectedCapture != null &&
          (prunedOwnerIds.contains(
                latest.selectedCapture!.effectiveRawOwnerId,
              ) ||
              prunedIds.contains(latest.selectedCapture!.id));
      final bannerLabel =
          'Deleted $prunedCount RAW${prunedCount == 1 ? '' : 's'} '
          '(${FmcByteFormat.formatBytes(outcome.reclaimedBytes)})';
      final banner = _pushPruneRawQuickUndo(
        label: bannerLabel,
        actionKind: QuickUndoActionKind.pruneAllRaws,
        prePruneSnapshots: prePruneSnapshots,
      );
      _commitTrashOrUndoState(
        latest.copyWith(
          capturedRoll: updatedRoll,
          trashedRoll: updatedTrashed,
          clearInspectedDngMetadata: clearInspected,
          quickUndoBanner: banner,
          quickUndoStackLabel: banner.label,
          captureStatus: CaptureStatusSucceeded(
            summary:
                'Pruned $prunedCount RAW negative${prunedCount == 1 ? '' : 's'} (kept developed renders)',
            processingTimeMs: 0.0,
          ),
        ),
      );
    }
    unawaited(refreshStorageBreakdown());
    return prunedCount;
  }

  /// Permanently deletes all soft-pruned `*.pruned.dng` staging files on disk
  /// via `_rollStore.reclaimPrunedNegatives()`, evicts stale pruned-RAW
  /// `QuickUndo` entries, refreshes `storageBreakdown`, and returns exact
  /// reclaimed bytes (`S61.2`).
  Future<int> reclaimPrunedRawSpaceNow() async {
    final session = _session;
    if (session == null) {
      return 0;
    }
    final reclaimedBytes = await _rollStore.reclaimPrunedNegatives();
    if (!identical(_session, session)) {
      return reclaimedBytes;
    }
    final removedBanner = _evictAllRawPruneQuickUndoEntries();
    final topLabel = _quickUndoHistory.topLabel;
    await refreshStorageBreakdown();
    if (!identical(_session, session)) {
      return reclaimedBytes;
    }
    final latest = _currentStateOrNull;
    if (latest != null) {
      final summary = reclaimedBytes > 0
          ? 'Reclaimed ${FmcByteFormat.formatBytes(reclaimedBytes)} of pruned RAW space'
          : 'No pruned RAW files waiting to be reclaimed';
      _runWithImplicitRedevelopSuppressed(() {
        _setState(
          latest.copyWith(
            clearQuickUndoBanner: removedBanner,
            quickUndoStackLabel: topLabel,
            clearQuickUndoStackLabel: topLabel == null,
            captureStatus: CaptureStatusSucceeded(
              summary: summary,
              processingTimeMs: AppConstants.nominalFastActionProcessingTimeMs,
            ),
          ),
        );
      });
    }
    return reclaimedBytes;
  }

  QuickUndoBannerState _pushPruneRawQuickUndo({
    required String label,
    required QuickUndoActionKind actionKind,
    required List<CapturedFrameRecord> prePruneSnapshots,
  }) {
    final history = _quickUndoHistory;
    final newIds = <String>{for (final p in prePruneSnapshots) p.id};
    final supersededIds = <String>{};
    history.entries.removeWhere((entry) {
      if (!entry.isRawPruneAction) {
        return false;
      }
      supersededIds.addAll(
        entry.prunedPhotoIds.where((id) => !newIds.contains(id)),
      );
      return true;
    });
    _purgeSupersededPrunedNegatives(supersededIds);
    return _pushQuickUndoEntry(
      label: label,
      actionKind: actionKind,
      photoSnapshot: prePruneSnapshots.length == 1
          ? prePruneSnapshots.first
          : null,
      batchPrunedPhotos: prePruneSnapshots,
    );
  }

  void _evictCachedNegativePathsForIds(Set<String> frameIds) {
    if (_activeDngPreviewSessionCaptureId != null &&
        frameIds.contains(_activeDngPreviewSessionCaptureId)) {
      _closeActiveDngPreviewSession();
    }
    if (_cachedRawNegativeId != null &&
        frameIds.contains(_cachedRawNegativeId)) {
      _cachedRawNegativeId = null;
      _cachedRawNegativeBytes = null;
    }
    for (final id in frameIds) {
      final existingPaths = _fileBackedCapturePaths[id];
      if (existingPaths != null) {
        _fileBackedCapturePaths[id] = (
          jpegPath: existingPaths.jpegPath,
          dngPath: null,
          originalJpegPath: existingPaths.originalJpegPath,
        );
      }
    }
  }

  static CapturedFrameRecord _toPrunedRecordState(CapturedFrameRecord record) {
    final hadCombinedPhotoKitAsset =
        record.savedDngLibraryUri != null &&
        record.savedDngLibraryUri == record.savedJpegLibraryUri &&
        isPhotoKitUriOrIdentifier(record.savedDngLibraryUri!);
    return record.copyWith(
      developed: record.developed.withoutNegative(),
      clearRawMetadata: true,
      cropFactor: LayoutConstants.unscaledCropFactor,
      showFullNegative: false,
      hasUnsavedEdits: hadCombinedPhotoKitAsset ? true : record.hasUnsavedEdits,
    );
  }
}
