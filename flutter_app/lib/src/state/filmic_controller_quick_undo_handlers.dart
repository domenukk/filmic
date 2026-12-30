part of 'filmic_controller.dart';

/// Action-specific undo handlers (RAW prune, trash, restore, stack,
/// and look/frame edits) for [FilmicStudioController].
extension FilmicStudioControllerQuickUndoHandlersX on FilmicStudioController {
  Future<void> _undoPruneRaw(
    _QuickUndoStackEntry entry,
    String? remainingTopLabel,
  ) async {
    final snapshots = entry.batchPrunedPhotos.isNotEmpty
        ? entry.batchPrunedPhotos
        : <CapturedFrameRecord>[
            if (entry.photoSnapshot != null) entry.photoSnapshot!,
          ];
    if (snapshots.isEmpty) {
      final current = _currentStateOrNull;
      if (current != null) {
        _commitPoppedUndoState(current, remainingTopLabel);
      }
      return;
    }

    final restoredRecords = await _rollStore.restorePrunedFrameNegatives(
      snapshots,
    );
    final restoredById = <String, CapturedFrameRecord>{
      for (final restored in restoredRecords) restored.id: restored,
    };
    for (final restored in restoredRecords) {
      final described = _rollStore.describeFramePaths(
        restored.id,
        hasNegative: true,
      );
      final existingPaths = _fileBackedCapturePaths[restored.id];
      if (existingPaths != null) {
        _fileBackedCapturePaths[restored.id] = (
          jpegPath: existingPaths.jpegPath,
          dngPath: _isNonFilesystemRollPath(described.jpegPath)
              ? null
              : described.dngPath,
          originalJpegPath: existingPaths.originalJpegPath,
        );
      }
    }

    final current = _currentStateOrNull;
    if (current == null) {
      return;
    }
    List<CapturedFrameRecord> mergeRoll(List<CapturedFrameRecord> list) =>
        <CapturedFrameRecord>[
          for (final live in list)
            restoredById.containsKey(live.id)
                ? _mergeRestoredNegativeIntoRecord(live, restoredById[live.id]!)
                : live,
        ];

    final nextCapturedRoll = mergeRoll(current.capturedRoll);
    final nextTrashedRoll = mergeRoll(current.trashedRoll);
    final selectedId = current.selectedVideoClip == null
        ? current.selectedCapture?.id
        : null;
    final selectedRestored =
        selectedId != null && restoredById.containsKey(selectedId)
        ? nextCapturedRoll.where((r) => r.id == selectedId).firstOrNull
        : null;

    _commitPoppedUndoState(
      current.copyWith(
        capturedRoll: nextCapturedRoll,
        trashedRoll: nextTrashedRoll,
        inspectedDngMetadata: selectedRestored != null
            ? selectedRestored.rawMetadata
            : current.inspectedDngMetadata,
        clearInspectedDngMetadata:
            selectedRestored != null && selectedRestored.rawMetadata == null,
      ),
      remainingTopLabel,
    );
    unawaited(refreshStorageBreakdown());
  }

  static CapturedFrameRecord _mergeRestoredNegativeIntoRecord(
    CapturedFrameRecord live,
    CapturedFrameRecord restored,
  ) {
    final d = live.developed;
    final restoredSummary = DevelopedFrameSummary(
      width: d.width,
      height: d.height,
      previewBmpBytes: d.previewBmpBytes.isNotEmpty
          ? d.previewBmpBytes
          : restored.developed.previewBmpBytes,
      ungradedBmpBytes: d.hasInMemoryUngradedPreview
          ? d.ungradedBmpBytes
          : (restored.developed.hasInMemoryUngradedPreview
                ? restored.developed.ungradedBmpBytes
                : null),
      scopes: d.scopes,
      executionBackend: d.executionBackend,
      processingTimeMs: d.processingTimeMs,
      developedSizeBytes: d.developedSizeBytes,
      negativeSizeBytes: restored.developed.negativeSizeBytes,
    );
    return live.copyWith(
      developed: restoredSummary,
      rawMetadata: restored.rawMetadata,
      cropFactor: restored.cropFactor,
      showFullNegative: restored.showFullNegative,
    );
  }

  static (List<T>, int) _insertRestoredAt<T>(
    List<T> current,
    T restored,
    int? originalIndex,
    String Function(T) idOf,
  ) {
    final targetId = idOf(restored);
    final next = List<T>.of(current)..removeWhere((e) => idOf(e) == targetId);
    final idx = (originalIndex ?? 0).clamp(0, next.length);
    next.insert(idx, restored);
    return (next, idx);
  }

  Future<void> _undoTrashPhoto(
    _QuickUndoStackEntry entry,
    String? remainingTopLabel,
  ) {
    final batch = entry.batchTrashedPhotos;
    if (batch.isNotEmpty) {
      final current = _currentState;
      final restoredList = <CapturedFrameRecord>[
        for (final p in batch) p.copyWith(clearTrashedAt: true),
      ];
      final restoredIds = <String>{for (final p in restoredList) p.id};
      for (final id in restoredIds) {
        _cancelledOrTrashedFrameIds.remove(id);
      }
      var nextCaptured = List<CapturedFrameRecord>.of(current.capturedRoll);
      for (final restored in restoredList) {
        nextCaptured = FilmicStudioControllerTrashX._insertSortedNewestFirst(
          nextCaptured,
          restored,
          (r) => r.id,
          (r) => r.capturedAt,
        );
      }
      final nextTrashed = current.trashedRoll
          .where((r) => !restoredIds.contains(r.id))
          .toList(growable: false);
      final stackId = restoredList.first.effectiveStackId;
      final preferredId = entry.previousActiveRenderId ?? restoredList.last.id;
      final nextActiveMap = Map<String, String>.unmodifiable(<String, String>{
        ...current.activeRenderIdByStackId,
        stackId: preferredId,
      });
      final activePhoto =
          restoredList.where((r) => r.id == preferredId).firstOrNull ??
          restoredList.last;
      final activeIdx = nextCaptured.indexWhere((r) => r.id == activePhoto.id);
      _commitPoppedUndoState(
        current.copyWith(
          capturedRoll: nextCaptured,
          trashedRoll: nextTrashed,
          activeRenderIdByStackId: nextActiveMap,
          selectedRollItemId: stackId,
          selectedCaptureIndex: activeIdx >= 0 ? activeIdx : 0,
          clearSelectedVideoClipId: true,
          inspectedDngMetadata: activePhoto.rawMetadata,
          clearInspectedDngMetadata: activePhoto.rawMetadata == null,
        ),
        remainingTopLabel,
      );
      _ensureSelectedPhotoPreviewLoaded(activePhoto);
      return _updatePhotosMetadataSequentially(restoredList);
    }

    final snapshot = entry.photoSnapshot;
    if (snapshot == null) {
      return SynchronousFuture<void>(null);
    }
    final current = _currentState;
    final restored = snapshot.copyWith(clearTrashedAt: true);
    _cancelledOrTrashedFrameIds.remove(restored.id);
    final stackId = restored.effectiveStackId;
    final nextTrashed = current.trashedRoll
        .where((r) => r.id != restored.id)
        .toList();
    final (nextCaptured, insertAt) = _insertRestoredAt(
      current.capturedRoll,
      restored,
      entry.originalIndex,
      (r) => r.id,
    );
    final nextActiveMap = Map<String, String>.unmodifiable(<String, String>{
      ...current.activeRenderIdByStackId,
      stackId: restored.id,
    });
    _commitPoppedUndoState(
      current.copyWith(
        capturedRoll: nextCaptured,
        trashedRoll: nextTrashed,
        activeRenderIdByStackId: nextActiveMap,
        selectedRollItemId: stackId,
        selectedCaptureIndex: insertAt,
        clearSelectedVideoClipId: true,
        inspectedDngMetadata: restored.rawMetadata,
        clearInspectedDngMetadata: restored.rawMetadata == null,
      ),
      remainingTopLabel,
    );
    _ensureSelectedPhotoPreviewLoaded(restored);
    return _afterInFlightCaptureFlush(
      restored.id,
      () => _rollStore.updateFrameSaveMetadata(restored),
    );
  }

  Future<void> _undoTrashVideo(
    _QuickUndoStackEntry entry,
    String? remainingTopLabel,
  ) {
    final batch = entry.batchTrashedVideos;
    if (batch.isNotEmpty) {
      final current = _currentState;
      final restoredList = <VideoRollItem>[
        for (final c in batch)
          c.copyWith(clearTrashedAt: true, isPlayingInline: false),
      ];
      final restoredIds = <String>{for (final c in restoredList) c.id};
      for (final id in restoredIds) {
        _cancelledOrTrashedFrameIds.remove(id);
      }
      var nextCapturedVideos = List<VideoRollItem>.of(
        current.capturedVideoClips,
      );
      for (final restored in restoredList) {
        nextCapturedVideos =
            FilmicStudioControllerTrashX._insertSortedNewestFirst(
              nextCapturedVideos,
              restored,
              (c) => c.id,
              (c) => c.capturedAt,
            );
      }
      final nextTrashedVideos = current.trashedVideoClips
          .where((c) => !restoredIds.contains(c.id))
          .toList(growable: false);
      final stackId = restoredList.first.effectiveStackId;
      final preferredId = entry.previousActiveRenderId ?? restoredList.last.id;
      final activeClip =
          restoredList.where((c) => c.id == preferredId).firstOrNull ??
          restoredList.last;
      final nextActiveMap = Map<String, String>.unmodifiable(<String, String>{
        ...current.activeRenderIdByStackId,
        stackId: activeClip.id,
      });
      _commitPoppedUndoState(
        current.copyWith(
          capturedVideoClips: nextCapturedVideos,
          trashedVideoClips: nextTrashedVideos,
          activeRenderIdByStackId: nextActiveMap,
          selectedRollItemId: stackId,
          selectedVideoClipId: activeClip.id,
          clearInspectedDngMetadata: true,
        ),
        remainingTopLabel,
      );
      return _rollStore.persistVideoRoll(<VideoRollItem>[
        ...nextCapturedVideos,
        ...nextTrashedVideos,
      ]);
    }
    final snapshot = entry.videoSnapshot;
    if (snapshot == null) {
      return SynchronousFuture<void>(null);
    }
    final current = _currentState;
    final restored = snapshot.copyWith(
      clearTrashedAt: true,
      isPlayingInline: false,
    );
    _cancelledOrTrashedFrameIds.remove(restored.id);
    final stackId = restored.effectiveStackId;
    final nextTrashedVideos = current.trashedVideoClips
        .where((c) => c.id != restored.id)
        .toList();
    final (nextCapturedVideos, _) = _insertRestoredAt(
      current.capturedVideoClips,
      restored,
      entry.originalIndex,
      (c) => c.id,
    );
    final nextActiveMap = Map<String, String>.unmodifiable(<String, String>{
      ...current.activeRenderIdByStackId,
      if (restored.id != stackId ||
          nextCapturedVideos
                  .where((c) => c.effectiveStackId == stackId)
                  .length >
              1)
        stackId: restored.id,
    });
    _commitPoppedUndoState(
      current.copyWith(
        capturedVideoClips: nextCapturedVideos,
        trashedVideoClips: nextTrashedVideos,
        activeRenderIdByStackId: nextActiveMap,
        selectedRollItemId: stackId,
        selectedVideoClipId: restored.id,
        clearInspectedDngMetadata: true,
      ),
      remainingTopLabel,
    );
    return _rollStore.persistVideoRoll(<VideoRollItem>[
      ...nextCapturedVideos,
      ...nextTrashedVideos,
    ]);
  }

  Future<void> _undoRestoreAction(
    _QuickUndoStackEntry entry,
    String? remainingTopLabel,
  ) {
    final current = _currentState;
    final photosToReTrash = entry.batchRestoredPhotos.isNotEmpty
        ? entry.batchRestoredPhotos
        : <CapturedFrameRecord>[
            if (entry.photoSnapshot != null) entry.photoSnapshot!,
          ];
    final videosToReTrash = entry.batchRestoredVideos.isNotEmpty
        ? entry.batchRestoredVideos
        : <VideoRollItem>[
            if (entry.videoSnapshot != null) entry.videoSnapshot!,
          ];
    final removedIds = <String>{
      for (final p in photosToReTrash) p.id,
      for (final v in videosToReTrash) v.id,
    };
    if (removedIds.isEmpty) {
      return SynchronousFuture<void>(null);
    }

    final fallbackNow = _clockNow().toUtc();
    final reTrashedPhotos = <CapturedFrameRecord>[
      for (final p in photosToReTrash)
        p.copyWith(trashedAt: p.trashedAt ?? fallbackNow),
    ];
    final reTrashedVideos = <VideoRollItem>[
      for (final v in videosToReTrash)
        v.copyWith(
          isPlayingInline: false,
          trashedAt: v.trashedAt ?? fallbackNow,
        ),
    ];
    final nextCapturedRoll = current.capturedRoll
        .where((r) => !removedIds.contains(r.id))
        .toList(growable: false);
    final nextCapturedVideos = current.capturedVideoClips
        .where((c) => !removedIds.contains(c.id))
        .toList(growable: false);
    final nextTrashedRoll = <CapturedFrameRecord>[
      ...reTrashedPhotos,
      ...current.trashedRoll.where((r) => !removedIds.contains(r.id)),
    ];
    final nextTrashedVideos = <VideoRollItem>[
      ...reTrashedVideos,
      ...current.trashedVideoClips.where((c) => !removedIds.contains(c.id)),
    ];

    final selection = _resolveSelectionAfterRemovingIds(
      current: current,
      removedIds: removedIds,
      nextCapturedRoll: nextCapturedRoll,
      nextCapturedVideos: nextCapturedVideos,
    );
    _commitTrashOrUndoState(
      _applySelectionAndBanner(
        current.copyWith(
          capturedRoll: nextCapturedRoll,
          trashedRoll: nextTrashedRoll,
          capturedVideoClips: nextCapturedVideos,
          trashedVideoClips: nextTrashedVideos,
        ),
        selection: selection,
        clearBanner: true,
        stackLabel: remainingTopLabel,
      ),
    );
    _ensureSelectedPhotoPreviewLoaded(selection.newlySelectedPhoto);

    return _updatePhotosMetadataSequentially(reTrashedPhotos).then((_) {
      if (reTrashedVideos.isEmpty) {
        return SynchronousFuture<void>(null);
      }
      return _rollStore.persistVideoRoll(<VideoRollItem>[
        ...nextCapturedVideos,
        ...nextTrashedVideos,
      ]);
    });
  }

  Future<void> _undoCreatedStackRender(
    String createdRenderId,
    String? previousActiveRenderId,
    String? remainingTopLabel,
  ) {
    _cancelledOrTrashedFrameIds.add(createdRenderId);
    _captureQueue.cancelByFrameId(createdRenderId);
    final current = _currentState;
    final target =
        current.capturedRoll
            .where((r) => r.id == createdRenderId)
            .firstOrNull ??
        current.trashedRoll.where((r) => r.id == createdRenderId).firstOrNull;
    final stackId = target?.effectiveStackId;
    _cleanupInMemoryPhotoReferences(createdRenderId, target);
    final nextRoll = current.capturedRoll
        .where((r) => r.id != createdRenderId)
        .toList(growable: false);
    final nextTrashed = current.trashedRoll
        .where((r) => r.id != createdRenderId)
        .toList(growable: false);
    final nextActiveMap = Map<String, String>.of(
      current.activeRenderIdByStackId,
    );
    if (stackId != null) {
      if (previousActiveRenderId != null &&
          nextRoll.any((r) => r.id == previousActiveRenderId)) {
        nextActiveMap[stackId] = previousActiveRenderId;
      } else {
        nextActiveMap.remove(stackId);
      }
    }
    final fallbackPhoto = previousActiveRenderId != null
        ? nextRoll.where((r) => r.id == previousActiveRenderId).firstOrNull
        : (stackId != null
              ? nextRoll.where((r) => r.effectiveStackId == stackId).lastOrNull
              : null);
    final fallbackIdx = fallbackPhoto != null
        ? nextRoll.indexWhere((r) => r.id == fallbackPhoto.id)
        : 0;
    _clearFramedPreviewCache();
    _commitPoppedUndoState(
      current.copyWith(
        capturedRoll: nextRoll,
        trashedRoll: nextTrashed,
        activeRenderIdByStackId: Map<String, String>.unmodifiable(
          nextActiveMap,
        ),
        selectedRollItemId: stackId ?? current.selectedRollItemId,
        selectedCaptureIndex: fallbackIdx >= 0 ? fallbackIdx : 0,
        inspectedDngMetadata: fallbackPhoto?.rawMetadata,
        clearInspectedDngMetadata: fallbackPhoto?.rawMetadata == null,
      ),
      remainingTopLabel,
    );
    _ensureSelectedPhotoPreviewLoaded(fallbackPhoto);
    return _afterInFlightCaptureFlush(
      createdRenderId,
      () => _rollStore.deleteFramePermanently(createdRenderId),
    ).whenComplete(() => unawaited(refreshStorageBreakdown()));
  }

  Future<void> _undoPhotoLookOrFrameEdit(
    _QuickUndoStackEntry entry,
    String? remainingTopLabel,
  ) {
    if (entry.createdStackRenderId != null) {
      return _undoCreatedStackRender(
        entry.createdStackRenderId!,
        entry.previousActiveRenderId,
        remainingTopLabel,
      );
    }
    if (entry.createdVideoRenderId != null) {
      return _undoCreatedVideoStackRender(
        entry.createdVideoRenderId!,
        entry.previousActiveRenderId,
        remainingTopLabel,
      );
    }
    final current = _currentState;
    final prevFrameConfig = entry.previousPhotoFrameConfig;
    final prevPrintBorders = entry.previousPrintWithBorders;
    final snapshot = entry.photoSnapshot;
    final videoSnapshot = entry.videoSnapshot;

    CapturedFrameRecord? livePhotoBeforeUndo;
    var nextRoll = current.capturedRoll;
    if (snapshot != null) {
      final idx = nextRoll.indexWhere((r) => r.id == snapshot.id);
      if (idx >= 0) {
        livePhotoBeforeUndo = nextRoll[idx];
        nextRoll = List<CapturedFrameRecord>.of(nextRoll)..[idx] = snapshot;
      }
    }
    var nextVideos = current.capturedVideoClips;
    String? supersededDevelopedVideoPath;
    var cancelActiveVideoId = '';
    if (videoSnapshot != null) {
      final vIdx = nextVideos.indexWhere((c) => c.id == videoSnapshot.id);
      if (vIdx >= 0) {
        final liveVideo = nextVideos[vIdx];
        if (liveVideo.isDeveloping) {
          cancelActiveVideoId = liveVideo.id;
        }
        final liveDev = liveVideo.developedVideoPath;
        if (liveDev != null &&
            liveDev.isNotEmpty &&
            liveDev != liveVideo.videoFilePath &&
            liveDev != videoSnapshot.developedVideoPath) {
          supersededDevelopedVideoPath = liveDev;
        }
        nextVideos = List<VideoRollItem>.of(nextVideos)
          ..[vIdx] = videoSnapshot.copyWith(
            isPlayingInline: false,
            clearPendingDevelopJobId: true,
            clearDevelopProgress: true,
            clearDevelopError: true,
          );
      }
    }
    final nextSession = prevPrintBorders != null
        ? current.filmRollSession.copyWith(printWithBorders: prevPrintBorders)
        : current.filmRollSession;

    _clearFramedPreviewCache();
    _commitPoppedUndoState(
      current.copyWith(
        capturedRoll: nextRoll,
        capturedVideoClips: nextVideos,
        photoFrameConfig: prevFrameConfig,
        filmRollSession: nextSession,
      ),
      remainingTopLabel,
    );
    _ensureSelectedPhotoPreviewLoaded(snapshot);

    if (prevFrameConfig != null || prevPrintBorders != null) {
      _persistActiveCameraSession();
      unawaited(_rollStore.persistRollSession(nextSession));
    }
    final Future<void> videoPersist = videoSnapshot != null
        ? () async {
            if (cancelActiveVideoId.isNotEmpty) {
              await cancelVideoDevelop(cancelActiveVideoId);
            }
            if (supersededDevelopedVideoPath != null &&
                !_isVideoDevelopedPathReferenced(
                  supersededDevelopedVideoPath,
                )) {
              unawaited(_deleteFileQuietly(supersededDevelopedVideoPath));
            }
            await _rollStore.persistVideoRoll(<VideoRollItem>[
              ...nextVideos,
              ...current.trashedVideoClips,
            ]);
            if (entry.needsArchiveRedevelop &&
                snapshot == null &&
                videoSnapshot.fileStatus == VideoClipFileStatus.recorded &&
                videoSnapshot.developedVideoPath == null &&
                _cameraService.supportsVideoDevelop) {
              unawaited(developVideoClip(videoSnapshot.id));
            }
          }()
        : SynchronousFuture<void>(null);
    if (snapshot == null) {
      return videoPersist;
    }
    final editableMetadataChanged =
        livePhotoBeforeUndo == null ||
        livePhotoBeforeUndo.userCaption != snapshot.userCaption ||
        livePhotoBeforeUndo.capturedAt != snapshot.capturedAt ||
        livePhotoBeforeUndo.utcOffsetMinutes != snapshot.utcOffsetMinutes ||
        livePhotoBeforeUndo.gps != snapshot.gps;
    if (!entry.needsArchiveRedevelop) {
      if (!editableMetadataChanged) {
        return videoPersist.then(
          (_) => _afterInFlightCaptureFlush(
            snapshot.id,
            () => _rollStore.updateFrameSaveMetadata(snapshot),
          ),
        );
      }
      return videoPersist.then((_) => _persistEditedPhotoMetadata(snapshot));
    }
    return videoPersist
        .then((_) => _redevelopAndPersistSnapshotForUndo(snapshot))
        .then((_) {
          if (snapshot.userCaption != null ||
              snapshot.gps != null ||
              snapshot.capturedAt != null ||
              editableMetadataChanged) {
            return _syncRestampedPhotoMetadataOnDisk(snapshot.id);
          }
          return SynchronousFuture<void>(null);
        });
  }
}
