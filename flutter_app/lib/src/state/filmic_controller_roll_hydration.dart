part of 'filmic_controller.dart';

final class _PendingPreviewHydrationBatch {
  final Map<String, Uint8List> entries = <String, Uint8List>{};
  final List<Completer<void>> waiters = <Completer<void>>[];
  bool scheduled = false;
}

/// Bounded preview LRU management, on-demand preview/scopes/blob hydration,
/// and capture flush synchronization for [FilmicStudioController].
extension FilmicStudioControllerRollHydrationX on FilmicStudioController {
  Future<T> _afterInFlightCaptureFlush<T>(
    String frameId,
    Future<T> Function() read,
  ) {
    final inFlight = _inFlightCaptureFlushes[frameId];
    if (inFlight != null) {
      return inFlight.then(
        (_) => read(),
        onError: (Object err, StackTrace _) {
          debugPrint(
            'FilmicStudioController: in-flight flush failed before reading $frameId: $err',
          );
          return read();
        },
      );
    }
    return read();
  }

  static CapturedFrameRecord _withUpdatedRestampedSizes(
    CapturedFrameRecord record, {
    int? developedSizeBytes,
    int? negativeSizeBytes,
  }) => record.copyWith(
    developed: DevelopedFrameSummary(
      width: record.developed.width,
      height: record.developed.height,
      previewBmpBytes: record.developed.previewBmpBytes,
      ungradedBmpBytes: record.developed.hasInMemoryUngradedPreview
          ? record.developed.ungradedBmpBytes
          : null,
      scopes: record.developed.scopes,
      executionBackend: record.developed.executionBackend,
      processingTimeMs: record.developed.processingTimeMs,
      developedSizeBytes:
          developedSizeBytes ?? record.developed.developedSizeBytes,
      negativeSizeBytes:
          record.developed.hasNegative && negativeSizeBytes != null
          ? negativeSizeBytes
          : record.developed.negativeSizeBytes,
    ),
  );

  void _applyRestampedSizesToRollRecord(
    String frameId,
    ({int? developedSizeBytes, int? negativeSizeBytes}) sizes,
  ) {
    final current = _currentStateOrNull;
    if (current == null) {
      return;
    }
    final targetIdx = current.capturedRoll.indexWhere((r) => r.id == frameId);
    final rawOwnerId = targetIdx >= 0
        ? current.capturedRoll[targetIdx].effectiveRawOwnerId
        : stripRollRenderVariantSuffix(frameId);
    var changedRoll = false;
    final nextRoll = <CapturedFrameRecord>[
      for (final r in current.capturedRoll)
        () {
          final nextDev = r.id == frameId ? sizes.developedSizeBytes : null;
          final nextNeg =
              r.effectiveRawOwnerId == rawOwnerId && r.developed.hasNegative
              ? sizes.negativeSizeBytes
              : null;
          final devChanged =
              nextDev != null && r.developed.developedSizeBytes != nextDev;
          final negChanged =
              nextNeg != null && r.developed.negativeSizeBytes != nextNeg;
          if (!devChanged && !negChanged) {
            return r;
          }
          changedRoll = true;
          return _withUpdatedRestampedSizes(
            r,
            developedSizeBytes: nextDev,
            negativeSizeBytes: nextNeg,
          );
        }(),
    ];
    var changedTrash = false;
    final nextTrash = <CapturedFrameRecord>[
      for (final r in current.trashedRoll)
        () {
          final nextNeg =
              r.effectiveRawOwnerId == rawOwnerId && r.developed.hasNegative
              ? sizes.negativeSizeBytes
              : null;
          if (nextNeg == null || r.developed.negativeSizeBytes == nextNeg) {
            return r;
          }
          changedTrash = true;
          return _withUpdatedRestampedSizes(r, negativeSizeBytes: nextNeg);
        }(),
    ];
    if (!changedRoll && !changedTrash) {
      return;
    }
    _runWithImplicitRedevelopSuppressed(() {
      _setState(
        current.copyWith(
          capturedRoll: changedRoll ? nextRoll : current.capturedRoll,
          trashedRoll: changedTrash ? nextTrash : current.trashedRoll,
        ),
      );
    });
  }

  Future<void> _persistEditedPhotoMetadata(CapturedFrameRecord record) {
    if (_cachedRawNegativeId == record.id) {
      _cachedRawNegativeId = null;
      _cachedRawNegativeBytes = null;
    }
    final frameId = record.id;
    final session = _session;
    final restoreGate = _rollRestoreGate;
    final priorMetadataWrite = _metadataWriteChainByFrameId[frameId];
    final priorCaptureFlush = priorMetadataWrite == null
        ? _inFlightCaptureFlushes[frameId]
        : null;

    Future<void> runSerializedWrite() async {
      if (restoreGate != null) {
        try {
          await restoreGate;
        } on Object catch (err) {
          debugPrint(
            'FilmicStudioController: restore gate failed before metadata write for $frameId: $err',
          );
        }
      }
      if (priorMetadataWrite != null) {
        try {
          await priorMetadataWrite;
        } on Object catch (err) {
          debugPrint(
            'FilmicStudioController: prior metadata write failed for $frameId: $err',
          );
        }
      } else if (priorCaptureFlush != null) {
        try {
          await priorCaptureFlush;
        } on Object catch (err) {
          debugPrint(
            'FilmicStudioController: prior capture flush failed before metadata write for $frameId: $err',
          );
        }
      }
      final updatedSizes = await _rollStore.updateFrameEditableMetadata(record);
      if (session != null &&
          identical(_session, session) &&
          updatedSizes != null) {
        _applyRestampedSizesToRollRecord(frameId, updatedSizes);
      }
    }

    final writeFuture = runSerializedWrite();
    _metadataWriteChainByFrameId[frameId] = writeFuture;
    writeFuture.whenComplete(() {
      if (identical(_metadataWriteChainByFrameId[frameId], writeFuture)) {
        _metadataWriteChainByFrameId.remove(frameId);
      }
    });
    _trackInFlightCaptureFlush(frameId, writeFuture);
    return writeFuture;
  }

  Future<void> _syncRestampedPhotoMetadataOnDisk(String frameId) {
    final latest = _currentStateOrNull?.capturedRoll
        .where((r) => r.id == frameId)
        .firstOrNull;
    return latest != null
        ? _persistEditedPhotoMetadata(latest)
        : SynchronousFuture<void>(null);
  }

  Future<void> _persistEditedVideoClips(List<VideoRollItem> activeClips) =>
      _rollStore.persistVideoRoll(<VideoRollItem>[
        ...activeClips,
        ...(_currentStateOrNull?.trashedVideoClips ?? const <VideoRollItem>[]),
      ]);

  void _touchPreviewLru(String frameId) {
    _loadedPreviewLruIds
      ..remove(frameId)
      ..add(frameId);
  }

  static CapturedFrameRecord _clearRecordPreviewBytes(
    CapturedFrameRecord target,
  ) {
    GaplessBmpImage.evict(target.developed.previewBmpBytes);
    if (target.developed.hasInMemoryUngradedPreview) {
      GaplessBmpImage.evict(target.developed.ungradedBmpBytes);
    }
    return target.copyWith(
      developed: DevelopedFrameSummary(
        width: target.developed.width,
        height: target.developed.height,
        previewBmpBytes: Uint8List(0),
        ungradedBmpBytes: null,
        scopes: target.developed.scopes,
        executionBackend: target.developed.executionBackend,
        processingTimeMs: target.developed.processingTimeMs,
        developedSizeBytes: target.developed.developedSizeBytes,
        negativeSizeBytes: target.developed.negativeSizeBytes,
      ),
    );
  }

  static CapturedFrameRecord _withHydratedPreviewBytes(
    CapturedFrameRecord record,
    Uint8List previewBytes,
  ) => record.copyWith(
    developed: DevelopedFrameSummary(
      width: record.developed.width,
      height: record.developed.height,
      previewBmpBytes: previewBytes,
      ungradedBmpBytes: record.developed.hasInMemoryUngradedPreview
          ? record.developed.ungradedBmpBytes
          : null,
      scopes: record.developed.scopes,
      executionBackend: record.developed.executionBackend,
      processingTimeMs: record.developed.processingTimeMs,
      developedSizeBytes: record.developed.developedSizeBytes,
      negativeSizeBytes: record.developed.negativeSizeBytes,
    ),
  );

  static CapturedFrameRecord _withHydratedScopes(
    CapturedFrameRecord record,
    FrameScopes scopes,
  ) => record.copyWith(
    developed: DevelopedFrameSummary(
      width: record.developed.width,
      height: record.developed.height,
      previewBmpBytes: record.developed.previewBmpBytes,
      ungradedBmpBytes: record.developed.hasInMemoryUngradedPreview
          ? record.developed.ungradedBmpBytes
          : null,
      scopes: scopes,
      executionBackend: record.developed.executionBackend,
      processingTimeMs: record.developed.processingTimeMs,
      developedSizeBytes: record.developed.developedSizeBytes,
      negativeSizeBytes: record.developed.negativeSizeBytes,
    ),
  );

  bool _needsManifestScopesHydration(CapturedFrameRecord record) =>
      !record.isDeveloping &&
      !FilmicStudioController.hasHydratedScopes(record.summary.scopes) &&
      !_scopesHydratedFrameIds.contains(record.id);

  static Future<void>? _deliverPostFrameIfPersistentCallbacks(
    VoidCallback apply,
  ) {
    if (SchedulerBinding.instance.schedulerPhase ==
        SchedulerPhase.persistentCallbacks) {
      final deferred = Completer<void>();
      SchedulerBinding.instance.addPostFrameCallback((_) {
        try {
          apply();
          deferred.complete();
        } on Object catch (err, st) {
          deferred.completeError(err, st);
        }
      });
      return deferred.future;
    }
    apply();
    return null;
  }

  void _evictOverflowPreviewsIfNeeded() {
    if (_loadedPreviewLruIds.length <= CaptureRollStore.maxResidentPreviews) {
      return;
    }
    final current = _currentStateOrNull;
    if (current == null) {
      return;
    }
    final selectedId = current.selectedCapture?.id;
    final latestId = current.capturedRoll.firstOrNull?.id;
    List<CapturedFrameRecord>? mutatedRoll;
    List<CapturedFrameRecord>? mutatedTrashed;
    var i = 0;
    while (_loadedPreviewLruIds.length > CaptureRollStore.maxResidentPreviews &&
        i < _loadedPreviewLruIds.length) {
      final candidateId = _loadedPreviewLruIds[i];
      if (candidateId == selectedId || candidateId == latestId) {
        i += 1;
        continue;
      }
      _loadedPreviewLruIds.removeAt(i);
      final sourceRoll = mutatedRoll ?? current.capturedRoll;
      final idx = sourceRoll.indexWhere((r) => r.id == candidateId);
      if (idx >= 0 && sourceRoll[idx].hasLoadedPreview) {
        mutatedRoll ??= List<CapturedFrameRecord>.of(current.capturedRoll);
        mutatedRoll[idx] = _clearRecordPreviewBytes(mutatedRoll[idx]);
        continue;
      }
      final sourceTrashed = mutatedTrashed ?? current.trashedRoll;
      final trashedIdx = sourceTrashed.indexWhere((r) => r.id == candidateId);
      if (trashedIdx >= 0 && sourceTrashed[trashedIdx].hasLoadedPreview) {
        mutatedTrashed ??= List<CapturedFrameRecord>.of(current.trashedRoll);
        mutatedTrashed[trashedIdx] = _clearRecordPreviewBytes(
          mutatedTrashed[trashedIdx],
        );
      }
    }
    if (mutatedRoll != null || mutatedTrashed != null) {
      _setState(
        _currentState.copyWith(
          capturedRoll: mutatedRoll,
          trashedRoll: mutatedTrashed,
        ),
      );
    }
  }

  static final Expando<_PendingPreviewHydrationBatch> _pendingPreviewBatches =
      Expando<_PendingPreviewHydrationBatch>('pendingPreviewHydrationBatch');

  Future<void> _enqueueHydratedPreviewBytes(
    String frameId,
    Uint8List previewBytes,
  ) {
    if (_session == null || previewBytes.isEmpty) {
      return SynchronousFuture<void>(null);
    }
    final batch = _pendingPreviewBatches[this] ??=
        _PendingPreviewHydrationBatch();
    batch.entries[frameId] = previewBytes;
    final completer = Completer<void>();
    batch.waiters.add(completer);
    if (!batch.scheduled) {
      batch.scheduled = true;
      void flushNow() {
        final pending = Map<String, Uint8List>.of(batch.entries);
        final waiters = List<Completer<void>>.of(batch.waiters);
        batch.entries.clear();
        batch.waiters.clear();
        batch.scheduled = false;
        try {
          _applyHydratedPreviewBatch(pending);
          for (final w in waiters) {
            if (!w.isCompleted) {
              w.complete();
            }
          }
        } on Object catch (err, st) {
          for (final w in waiters) {
            if (!w.isCompleted) {
              w.completeError(err, st);
            }
          }
        }
      }

      if (SchedulerBinding.instance.schedulerPhase ==
          SchedulerPhase.persistentCallbacks) {
        SchedulerBinding.instance.addPostFrameCallback((_) => flushNow());
      } else {
        scheduleMicrotask(flushNow);
      }
    }
    return completer.future;
  }

  void _applyHydratedPreviewBatch(Map<String, Uint8List> batch) {
    if (_session == null || batch.isEmpty) {
      return;
    }
    List<CapturedFrameRecord>? updatedRoll;
    List<CapturedFrameRecord>? updatedTrashed;
    final roll = _currentState.capturedRoll;
    final trashed = _currentState.trashedRoll;
    for (final entry in batch.entries) {
      final frameId = entry.key;
      final previewBytes = entry.value;
      if (previewBytes.isEmpty) {
        continue;
      }
      final beforeEdit = _photoRecordBeforeEdit;
      if (beforeEdit != null &&
          beforeEdit.id == frameId &&
          !beforeEdit.hasLoadedPreview) {
        _photoRecordBeforeEdit = _withHydratedPreviewBytes(
          beforeEdit,
          previewBytes,
        );
      }
      final pendingPreEdit =
          _quickUndoHistoryByController[this]?.pendingPreEditSnapshots[frameId];
      if (pendingPreEdit != null && !pendingPreEdit.hasLoadedPreview) {
        _quickUndoHistory.pendingPreEditSnapshots[frameId] =
            _withHydratedPreviewBytes(pendingPreEdit, previewBytes);
      }
      final sourceRoll = updatedRoll ?? roll;
      final activeIdx = sourceRoll.indexWhere((r) => r.id == frameId);
      if (activeIdx >= 0) {
        _touchPreviewLru(frameId);
        final record = sourceRoll[activeIdx];
        if (!record.hasLoadedPreview) {
          updatedRoll ??= List<CapturedFrameRecord>.of(roll);
          updatedRoll[activeIdx] = _withHydratedPreviewBytes(
            record,
            previewBytes,
          );
        }
        continue;
      }
      final sourceTrashed = updatedTrashed ?? trashed;
      final trashedIdx = sourceTrashed.indexWhere((r) => r.id == frameId);
      if (trashedIdx >= 0) {
        _touchPreviewLru(frameId);
        final record = sourceTrashed[trashedIdx];
        if (!record.hasLoadedPreview) {
          updatedTrashed ??= List<CapturedFrameRecord>.of(trashed);
          updatedTrashed[trashedIdx] = _withHydratedPreviewBytes(
            record,
            previewBytes,
          );
        }
      }
    }
    if (updatedRoll != null || updatedTrashed != null) {
      _runWithImplicitRedevelopSuppressed(() {
        _setState(
          _currentState.copyWith(
            capturedRoll: updatedRoll,
            trashedRoll: updatedTrashed,
          ),
        );
      });
    }
    _evictOverflowPreviewsIfNeeded();
  }

  void _applyHydratedScopes(String frameId, FrameScopes scopes) {
    if (_session == null) {
      return;
    }
    final beforeEdit = _photoRecordBeforeEdit;
    if (beforeEdit != null &&
        beforeEdit.id == frameId &&
        !FilmicStudioController.hasHydratedScopes(beforeEdit.summary.scopes)) {
      _photoRecordBeforeEdit = _withHydratedScopes(beforeEdit, scopes);
    }
    final pendingPreEdit =
        _quickUndoHistoryByController[this]?.pendingPreEditSnapshots[frameId];
    if (pendingPreEdit != null &&
        !FilmicStudioController.hasHydratedScopes(
          pendingPreEdit.summary.scopes,
        )) {
      _quickUndoHistory.pendingPreEditSnapshots[frameId] = _withHydratedScopes(
        pendingPreEdit,
        scopes,
      );
    }
    final roll = _currentState.capturedRoll;
    final currentIdx = roll.indexWhere((r) => r.id == frameId);
    if (currentIdx >= 0) {
      final record = roll[currentIdx];
      if (!FilmicStudioController.hasHydratedScopes(record.summary.scopes)) {
        final updatedRoll = List<CapturedFrameRecord>.of(roll)
          ..[currentIdx] = _withHydratedScopes(record, scopes);
        _runWithImplicitRedevelopSuppressed(() {
          _setState(_currentState.copyWith(capturedRoll: updatedRoll));
        });
      }
      return;
    }
    final trashed = _currentState.trashedRoll;
    final currentTrashedIdx = trashed.indexWhere((r) => r.id == frameId);
    if (currentTrashedIdx >= 0) {
      final record = trashed[currentTrashedIdx];
      if (!FilmicStudioController.hasHydratedScopes(record.summary.scopes)) {
        final updatedTrashed = List<CapturedFrameRecord>.of(trashed)
          ..[currentTrashedIdx] = _withHydratedScopes(record, scopes);
        _runWithImplicitRedevelopSuppressed(() {
          _setState(_currentState.copyWith(trashedRoll: updatedTrashed));
        });
      }
    }
  }

  /// Lazily hydrates persisted [FrameScopes] from `<frameId>/manifest.json`
  /// once on demand when [frameId] was restored from the compact v2 roll index,
  /// guarding against repeated disk reads when a manifest is missing/corrupt.
  Future<void> ensureCaptureScopesHydrated(String frameId) {
    final current = _currentStateOrNull;
    if (current == null) {
      return SynchronousFuture<void>(null);
    }
    final activeIdx = current.capturedRoll.indexWhere((r) => r.id == frameId);
    final trashedIdx = activeIdx < 0
        ? current.trashedRoll.indexWhere((r) => r.id == frameId)
        : -1;
    if (activeIdx < 0 && trashedIdx < 0) {
      return SynchronousFuture<void>(null);
    }
    final existingRecord = activeIdx >= 0
        ? current.capturedRoll[activeIdx]
        : current.trashedRoll[trashedIdx];
    if (existingRecord.isDeveloping) {
      return SynchronousFuture<void>(null);
    }
    if (FilmicStudioController.hasHydratedScopes(
      existingRecord.summary.scopes,
    )) {
      _scopesHydratedFrameIds.add(frameId);
      return SynchronousFuture<void>(null);
    }
    final existingHydration = _inFlightScopesHydrations[frameId];
    if (existingHydration != null) {
      return existingHydration;
    }
    if (_scopesHydratedFrameIds.contains(frameId)) {
      return SynchronousFuture<void>(null);
    }
    final hydrationFuture =
        _afterInFlightCaptureFlush(
              frameId,
              () => _rollStore.loadFrameScopesFromManifest(frameId),
            )
            .then<void>((scopes) {
              if (_session == null) {
                return null;
              }
              _scopesHydratedFrameIds.add(frameId);
              if (scopes == null) {
                return null;
              }
              return _deliverPostFrameIfPersistentCallbacks(
                () => _applyHydratedScopes(frameId, scopes),
              );
            })
            .whenComplete(() {
              _inFlightScopesHydrations.remove(frameId);
            });
    _inFlightScopesHydrations[frameId] = hydrationFuture;
    return hydrationFuture;
  }

  /// Lazily loads `<frameId>/preview.jpg` (or legacy `preview.bmp`) and,
  /// when [hydrateScopes] is `true`, persisted `<frameId>/manifest.json`
  /// [FrameScopes] on demand for Darkroom, Trash Bin, or contact-sheet frames,
  /// maintaining a bounded [CaptureRollStore.maxResidentPreviews] LRU in memory.
  Future<void> ensureCapturePreviewLoaded(
    String frameId, {
    bool hydrateScopes = true,
  }) {
    final current = _currentStateOrNull;
    if (current == null) {
      return SynchronousFuture<void>(null);
    }
    final activeIdx = current.capturedRoll.indexWhere((r) => r.id == frameId);
    final trashedIdx = activeIdx < 0
        ? current.trashedRoll.indexWhere((r) => r.id == frameId)
        : -1;
    if (activeIdx < 0 && trashedIdx < 0) {
      return SynchronousFuture<void>(null);
    }
    final existingRecord = activeIdx >= 0
        ? current.capturedRoll[activeIdx]
        : current.trashedRoll[trashedIdx];
    final shouldHydrateScopes =
        hydrateScopes &&
        (_needsManifestScopesHydration(existingRecord) ||
            _inFlightScopesHydrations.containsKey(frameId));
    if (existingRecord.hasLoadedPreview) {
      _touchPreviewLru(frameId);
      return shouldHydrateScopes
          ? ensureCaptureScopesHydrated(frameId)
          : SynchronousFuture<void>(null);
    }
    final scopesFuture = shouldHydrateScopes
        ? ensureCaptureScopesHydrated(frameId)
        : SynchronousFuture<void>(null);
    final existingLoad = _inFlightPreviewLoads[frameId];
    if (existingLoad != null) {
      return existingLoad.then<void>((_) => scopesFuture);
    }
    final loadFuture =
        _afterInFlightCaptureFlush(
              frameId,
              () => _rollStore.readPreview(frameId),
            )
            .then<void>((previewBytes) {
              if (_session == null ||
                  previewBytes == null ||
                  previewBytes.isEmpty) {
                return null;
              }
              return _enqueueHydratedPreviewBytes(frameId, previewBytes);
            })
            .whenComplete(() {
              _inFlightPreviewLoads.remove(frameId);
            });
    _inFlightPreviewLoads[frameId] = loadFuture;
    return loadFuture.then<void>((_) => scopesFuture);
  }

  /// Loads the ungraded preview BMP for [frameId] on demand from the roll store.
  Future<Uint8List> loadUngradedPreview(String frameId) =>
      _afterInFlightCaptureFlush(
        frameId,
        () => _rollStore.readUngradedPreview(frameId),
      );

  /// Loads the full-resolution developed JPEG for [frameId] on demand.
  Future<Uint8List> loadDevelopedJpeg(String frameId) =>
      _afterInFlightCaptureFlush(
        frameId,
        () => _rollStore.readDevelopedJpeg(frameId),
      );

  /// Loads the 16-bit DNG negative for [frameId] on demand, or `null` if none.
  Future<Uint8List?> loadNegative(String frameId) => _afterInFlightCaptureFlush(
    frameId,
    () => _rollStore.readNegative(frameId),
  );

  FutureOr<(Uint8List, Uint8List?)> _loadExportBytes(
    CapturedFrameRecord record,
  ) {
    Uint8List? syncJpeg;
    Uint8List? syncDng;
    var jpegDone = false;
    var dngDone = false;
    final jpegFuture = _rollStore.readDevelopedJpeg(record.id).then((bytes) {
      syncJpeg = bytes;
      jpegDone = true;
      return bytes;
    });
    final Future<Uint8List?> dngFuture = record.summary.hasNegative
        ? _rollStore.readNegative(record.id).then((bytes) {
            syncDng = bytes;
            dngDone = true;
            return bytes;
          })
        : SynchronousFuture<Uint8List?>(null).then((bytes) {
            dngDone = true;
            return bytes;
          });
    if (jpegDone && dngDone && syncJpeg != null) {
      return (syncJpeg!, syncDng);
    }
    return jpegFuture.then((jpeg) => dngFuture.then((dng) => (jpeg, dng)));
  }
}
