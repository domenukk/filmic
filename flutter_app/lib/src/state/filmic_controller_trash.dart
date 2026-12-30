part of 'filmic_controller.dart';

typedef _ResolvedRollSelection = ({
  int selectedCaptureIndex,
  String? selectedVideoClipId,
  String? selectedRollItemId,
  Map<String, String> activeRenderIdByStackId,
  RawMetadataInfo? inspectedDngMetadata,
  CapturedFrameRecord? newlySelectedPhoto,
});

/// Darkroom photo/video soft-delete Trash Bin, queued/developing cancellation,
/// restore, permanent purge, and exact queue-neighbor selection resolution for
/// [FilmicStudioController] (`S36.1` / `S61.2`).
extension FilmicStudioControllerTrashX on FilmicStudioController {
  /// Moves the currently selected Darkroom photo/render or video clip to the
  /// Trash Bin (or immediately cancels & removes it if `isDeveloping == true`).
  ///
  /// Snapshots the active target ID immediately at call entry (`D-5`).
  Future<void> trashSelectedRollItem() =>
      switch (_currentState.selectedRollItem) {
        null => SynchronousFuture<void>(null),
        PhotoRollItem(:final stackId, :final photo) => trashRollItemById(
          stackId,
          renderId: photo.id,
        ),
        VideoRollItem(:final id) => trashRollItemById(id),
      };

  Future<void> _cancelAndRemoveDevelopingPhoto(
    FilmicStudioState current,
    String frameId,
    CapturedFrameRecord? developingRecord,
  ) {
    _cancelledOrTrashedFrameIds.add(frameId);
    _captureQueue.cancelByFrameId(frameId);
    final discardPendingFuture = _discardPendingCaptureForFrame(frameId);
    _rollbackReservedExposureForFrame(parseRollFrameNumber(frameId));
    final knownPaths = _fileBackedCapturePaths.remove(frameId);
    if (knownPaths != null) {
      _deleteTempCaptureFiles(<String?>[
        knownPaths.jpegPath,
        knownPaths.dngPath,
        knownPaths.originalJpegPath,
      ]);
    }
    _cleanupInMemoryPhotoReferences(frameId, developingRecord);
    final nextCapturedRoll = current.capturedRoll
        .where((r) => r.id != frameId)
        .toList(growable: false);
    final clearInFlight = current.inFlightCaptureFrameId == frameId;
    final selection = _resolveSelectionAfterRemovingIds(
      current: current,
      removedIds: <String>{frameId},
      nextCapturedRoll: nextCapturedRoll,
    );
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    final hasOtherDeveloping = nextCapturedRoll.any((r) => r.isDeveloping);
    _commitTrashOrUndoState(
      _applySelectionAndBanner(
        current.copyWith(
          capturedRoll: nextCapturedRoll,
          clearInFlightCaptureFrameId: clearInFlight,
          captureStatus: (!hasOtherDeveloping && clearInFlight)
              ? const CaptureStatusIdle()
              : current.captureStatus,
        ),
        selection: selection,
      ),
    );
    _ensureSelectedPhotoPreviewLoaded(selection.newlySelectedPhoto);
    return discardPendingFuture;
  }

  /// Soft-deletes [frameId] from `capturedRoll` into `trashedRoll` (or cancels
  /// and removes [frameId] immediately when `isDeveloping == true`) (`D-4`).
  Future<void> trashPhotoById(String frameId) {
    final current = _currentState;
    final initialIdx = current.capturedRoll.indexWhere(
      (record) => record.id == frameId,
    );
    if (initialIdx < 0) {
      if (current.inFlightCaptureFrameId == frameId) {
        return _cancelAndRemoveDevelopingPhoto(current, frameId, null);
      }
      return SynchronousFuture<void>(null);
    }
    if (current.capturedRoll[initialIdx].isDeveloping &&
        !_redevelopingPersistedFrameIds.contains(frameId)) {
      return _cancelAndRemoveDevelopingPhoto(
        current,
        frameId,
        current.capturedRoll[initialIdx],
      );
    }
    if (current.filmLabGradesSelectedPhoto &&
        current.selectedCapture?.id == frameId) {
      finishPhotoEdit(keepChanges: false, returnTo: current.activeWorkspace);
    }

    final postEditState = _currentState;
    final idx = postEditState.capturedRoll.indexWhere(
      (record) => record.id == frameId,
    );
    if (idx < 0) {
      return SynchronousFuture<void>(null);
    }
    final rawPhoto = postEditState.capturedRoll[idx];
    if (rawPhoto.isDeveloping &&
        !_redevelopingPersistedFrameIds.contains(frameId)) {
      return _cancelAndRemoveDevelopingPhoto(postEditState, frameId, rawPhoto);
    }
    if (_redevelopingPersistedFrameIds.remove(frameId)) {
      _cancelledOrTrashedFrameIds.add(frameId);
    }
    final photo = rawPhoto.isDeveloping
        ? rawPhoto.copyWith(isDeveloping: false)
        : rawPhoto;
    if (_activeDngPreviewSessionCaptureId == frameId) {
      _closeActiveDngPreviewSession();
    }
    final stackId = photo.effectiveStackId;
    final previousActiveRenderId =
        postEditState.activeRenderIdByStackId[stackId];
    final trashedPhoto = photo.copyWith(trashedAt: _clockNow().toUtc());
    final nextCapturedRoll = List<CapturedFrameRecord>.of(
      postEditState.capturedRoll,
    )..removeAt(idx);
    final nextTrashedRoll = <CapturedFrameRecord>[
      trashedPhoto,
      for (final existing in postEditState.trashedRoll)
        if (existing.id != frameId) existing,
    ];
    if (trashedPhoto.hasLoadedPreview) {
      _touchPreviewLru(frameId);
    } else {
      _loadedPreviewLruIds.remove(frameId);
    }

    final selection = _resolveSelectionAfterRemovingIds(
      current: postEditState,
      removedIds: <String>{frameId},
      nextCapturedRoll: nextCapturedRoll,
    );
    final banner = _pushQuickUndoEntry(
      label: 'Moved ${photo.id} to Trash',
      actionKind: QuickUndoActionKind.trashPhoto,
      photoSnapshot: photo.copyWith(clearTrashedAt: true),
      originalIndex: idx,
      previousActiveRenderId: previousActiveRenderId,
    );
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));

    _commitTrashOrUndoState(
      _applySelectionAndBanner(
        postEditState.copyWith(
          capturedRoll: nextCapturedRoll,
          trashedRoll: nextTrashedRoll,
        ),
        selection: selection,
        banner: banner,
      ),
    );
    _ensureSelectedPhotoPreviewLoaded(selection.newlySelectedPhoto);
    return _afterInFlightCaptureFlush(
      frameId,
      () => _rollStore.updateFrameSaveMetadata(trashedPhoto),
    );
  }

  /// Soft-deletes [clipId] from `capturedVideoClips` into `trashedVideoClips`
  /// (or cancels & removes it immediately if it is an in-flight developing clip).
  Future<void> trashVideoClipById(String clipId) {
    final current = _currentState;
    final initialClip = current.capturedVideoClips
        .where((clip) => clip.id == clipId)
        .firstOrNull;
    if (initialClip == null) {
      return SynchronousFuture<void>(null);
    }
    if (initialClip.isDeveloping &&
        initialClip.fileStatus == VideoClipFileStatus.placeholder) {
      _cancelledOrTrashedFrameIds.add(clipId);
      final nextVideos = current.capturedVideoClips
          .where((c) => c.id != clipId)
          .toList(growable: false);
      final selection = _resolveSelectionAfterRemovingIds(
        current: current,
        removedIds: <String>{clipId},
        nextCapturedRoll: current.capturedRoll,
        nextCapturedVideos: nextVideos,
      );
      _commitTrashOrUndoState(
        _applySelectionAndBanner(
          current.copyWith(capturedVideoClips: nextVideos),
          selection: selection,
        ),
      );
      _ensureSelectedPhotoPreviewLoaded(selection.newlySelectedPhoto);
      return SynchronousFuture<void>(null);
    }
    if (current.filmLabGradesSelectedPhoto &&
        current.selectedVideoClipId == clipId) {
      finishPhotoEdit(keepChanges: false, returnTo: current.activeWorkspace);
    }

    final postEditState = _currentState;
    final idx = postEditState.capturedVideoClips.indexWhere(
      (clip) => clip.id == clipId,
    );
    if (idx < 0) {
      return SynchronousFuture<void>(null);
    }
    final clip = postEditState.capturedVideoClips[idx];
    final cleanSnapshot = clip.copyWith(
      isPlayingInline: false,
      clearTrashedAt: true,
    );
    final trashedClip = cleanSnapshot.copyWith(
      trashedAt: _clockNow().toUtc(),
      pendingLibraryAutoSave: false,
    );
    final nextCapturedVideos = List<VideoRollItem>.of(
      postEditState.capturedVideoClips,
    )..removeAt(idx);
    final nextTrashedVideos = <VideoRollItem>[
      trashedClip,
      for (final existing in postEditState.trashedVideoClips)
        if (existing.id != clipId) existing,
    ];

    final selection = _resolveSelectionAfterRemovingIds(
      current: postEditState,
      removedIds: <String>{clipId},
      nextCapturedRoll: postEditState.capturedRoll,
      nextCapturedVideos: nextCapturedVideos,
    );
    final banner = _pushQuickUndoEntry(
      label: 'Moved ${clip.id} to Trash',
      actionKind: QuickUndoActionKind.trashVideo,
      videoSnapshot: cleanSnapshot,
      originalIndex: idx,
    );
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));

    _commitTrashOrUndoState(
      _applySelectionAndBanner(
        postEditState.copyWith(
          capturedVideoClips: nextCapturedVideos,
          trashedVideoClips: nextTrashedVideos,
        ),
        selection: selection,
        banner: banner,
      ),
    );
    _ensureSelectedPhotoPreviewLoaded(selection.newlySelectedPhoto);
    return _rollStore.persistVideoRoll(<VideoRollItem>[
      ...nextCapturedVideos,
      ...nextTrashedVideos,
    ]);
  }

  /// Restores a single trashed photo/render or video clip identified by [id]
  /// back to the active Darkroom roll (and back into its parent stack).
  Future<void> restoreTrashedItem(String id) {
    final current = _currentState;
    final photoIdx = current.trashedRoll.indexWhere((r) => r.id == id);
    if (photoIdx >= 0) {
      _cancelledOrTrashedFrameIds.remove(id);
      final trashedPhoto = current.trashedRoll[photoIdx];
      final restoredPhoto = trashedPhoto.copyWith(clearTrashedAt: true);
      final stackId = restoredPhoto.effectiveStackId;
      final nextTrashedRoll = List<CapturedFrameRecord>.of(current.trashedRoll)
        ..removeAt(photoIdx);
      final nextCapturedRoll = _insertSortedNewestFirst<CapturedFrameRecord>(
        current.capturedRoll,
        restoredPhoto,
        (r) => r.id,
        (r) => r.capturedAt,
      );
      final selectedIdx = nextCapturedRoll.indexWhere((r) => r.id == id);
      final nextActiveMap = Map<String, String>.unmodifiable(<String, String>{
        ...current.activeRenderIdByStackId,
        stackId: restoredPhoto.id,
      });
      _pruneSupersedingTrashUndoEntries(id);
      final banner = _pushQuickUndoEntry(
        label: 'Restored ${restoredPhoto.id}',
        actionKind: QuickUndoActionKind.restorePhoto,
        photoSnapshot: trashedPhoto,
        originalIndex: photoIdx,
      );
      unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
      _commitTrashOrUndoState(
        current.copyWith(
          capturedRoll: nextCapturedRoll,
          trashedRoll: nextTrashedRoll,
          activeRenderIdByStackId: nextActiveMap,
          selectedRollItemId: stackId,
          selectedCaptureIndex: selectedIdx >= 0 ? selectedIdx : 0,
          clearSelectedVideoClipId: true,
          inspectedDngMetadata: restoredPhoto.rawMetadata,
          clearInspectedDngMetadata: restoredPhoto.rawMetadata == null,
          quickUndoBanner: banner,
          quickUndoStackLabel: banner.label,
        ),
      );
      _ensureSelectedPhotoPreviewLoaded(restoredPhoto);
      return _afterInFlightCaptureFlush(
        id,
        () => _rollStore.updateFrameSaveMetadata(restoredPhoto),
      );
    }

    final clipIdx = current.trashedVideoClips.indexWhere((c) => c.id == id);
    if (clipIdx >= 0) {
      _cancelledOrTrashedFrameIds.remove(id);
      final trashedClip = current.trashedVideoClips[clipIdx];
      final restoredClip = trashedClip.copyWith(
        clearTrashedAt: true,
        isPlayingInline: false,
      );
      final nextTrashedVideos = List<VideoRollItem>.of(
        current.trashedVideoClips,
      )..removeAt(clipIdx);
      final nextCapturedVideos = _insertSortedNewestFirst<VideoRollItem>(
        current.capturedVideoClips,
        restoredClip,
        (c) => c.id,
        (c) => c.capturedAt,
      );
      _pruneSupersedingTrashUndoEntries(id);
      final banner = _pushQuickUndoEntry(
        label: 'Restored ${restoredClip.id}',
        actionKind: QuickUndoActionKind.restoreVideo,
        videoSnapshot: trashedClip,
        originalIndex: clipIdx,
      );
      unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
      _commitTrashOrUndoState(
        current.copyWith(
          capturedVideoClips: nextCapturedVideos,
          trashedVideoClips: nextTrashedVideos,
          selectedRollItemId: restoredClip.id,
          selectedVideoClipId: restoredClip.id,
          clearInspectedDngMetadata: true,
          quickUndoBanner: banner,
          quickUndoStackLabel: banner.label,
        ),
      );
      return _rollStore.persistVideoRoll(<VideoRollItem>[
        ...nextCapturedVideos,
        ...nextTrashedVideos,
      ]);
    }
    return SynchronousFuture<void>(null);
  }

  /// Restores every photo and video clip currently in the Trash Bin back to the
  /// active Darkroom roll.
  Future<void> restoreAllTrashedItems() {
    final current = _currentState;
    if (!current.hasTrashedItems) {
      return SynchronousFuture<void>(null);
    }
    final prevTrashedPhotos = List<CapturedFrameRecord>.of(current.trashedRoll);
    final prevTrashedVideos = List<VideoRollItem>.of(current.trashedVideoClips);

    var nextCapturedRoll = List<CapturedFrameRecord>.of(current.capturedRoll);
    for (final trashed in prevTrashedPhotos) {
      _cancelledOrTrashedFrameIds.remove(trashed.id);
      _pruneSupersedingTrashUndoEntries(trashed.id);
      nextCapturedRoll = _insertSortedNewestFirst<CapturedFrameRecord>(
        nextCapturedRoll,
        trashed.copyWith(clearTrashedAt: true),
        (r) => r.id,
        (r) => r.capturedAt,
      );
    }

    var nextCapturedVideos = List<VideoRollItem>.of(current.capturedVideoClips);
    for (final trashed in prevTrashedVideos) {
      _cancelledOrTrashedFrameIds.remove(trashed.id);
      _pruneSupersedingTrashUndoEntries(trashed.id);
      nextCapturedVideos = _insertSortedNewestFirst<VideoRollItem>(
        nextCapturedVideos,
        trashed.copyWith(clearTrashedAt: true, isPlayingInline: false),
        (c) => c.id,
        (c) => c.capturedAt,
      );
    }

    final totalCount = prevTrashedPhotos.length + prevTrashedVideos.length;
    final banner = _pushQuickUndoEntry(
      label: 'Restored $totalCount item${totalCount == 1 ? "" : "s"}',
      actionKind: prevTrashedPhotos.isNotEmpty
          ? QuickUndoActionKind.restorePhoto
          : QuickUndoActionKind.restoreVideo,
      batchRestoredPhotos: prevTrashedPhotos,
      batchRestoredVideos: prevTrashedVideos,
    );
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));

    final priorSelectedId = current.selectedRollItemId;
    final nextStatePreview = current.copyWith(
      capturedRoll: nextCapturedRoll,
      trashedRoll: const <CapturedFrameRecord>[],
      capturedVideoClips: nextCapturedVideos,
      trashedVideoClips: const <VideoRollItem>[],
    );
    final resolvedTargetId =
        priorSelectedId ?? nextStatePreview.unifiedRollItems.firstOrNull?.id;
    final nextSelectedPhoto = nextStatePreview
        .copyWith(selectedRollItemId: resolvedTargetId)
        .selectedCapture;

    _commitTrashOrUndoState(
      nextStatePreview.copyWith(
        selectedRollItemId: resolvedTargetId,
        inspectedDngMetadata: nextSelectedPhoto?.rawMetadata,
        clearInspectedDngMetadata: nextSelectedPhoto?.rawMetadata == null,
        quickUndoBanner: banner,
        quickUndoStackLabel: banner.label,
      ),
    );
    _ensureSelectedPhotoPreviewLoaded(nextSelectedPhoto);

    final restoredPhotos = <CapturedFrameRecord>[
      for (final p in prevTrashedPhotos) p.copyWith(clearTrashedAt: true),
    ];
    return _updatePhotosMetadataSequentially(restoredPhotos).then((_) {
      if (prevTrashedVideos.isEmpty) {
        return SynchronousFuture<void>(null);
      }
      return _rollStore.persistVideoRoll(nextCapturedVideos);
    });
  }

  /// Permanently purges a trashed photo or video clip identified by [id] from
  /// `roll_index.json` / `video_roll_index.json` and deletes its underlying blobs
  /// (reference-counting shared `<rawOwnerId>/negative.dng` across surviving stack siblings).
  Future<void> permanentlyDeleteTrashedItem(String id) {
    final current = _currentState;
    final photoIdx = current.trashedRoll.indexWhere((r) => r.id == id);
    if (photoIdx >= 0) {
      final photo = current.trashedRoll[photoIdx];
      final nextTrashedRoll = List<CapturedFrameRecord>.of(current.trashedRoll)
        ..removeAt(photoIdx);
      _cleanupInMemoryPhotoReferences(id, photo);
      final clearBanner = _pruneQuickUndoEntriesForIds(<String>{id});
      final topLabel = _quickUndoHistory.topLabel;
      _commitTrashOrUndoState(
        current.copyWith(
          trashedRoll: nextTrashedRoll,
          clearQuickUndoBanner: clearBanner,
          quickUndoStackLabel: topLabel,
          clearQuickUndoStackLabel: topLabel == null,
        ),
      );
      return _afterInFlightCaptureFlush(
        id,
        () => _rollStore.deleteFramePermanently(id),
      ).whenComplete(() => unawaited(refreshStorageBreakdown()));
    }

    final clipIdx = current.trashedVideoClips.indexWhere((c) => c.id == id);
    if (clipIdx >= 0) {
      final clip = current.trashedVideoClips[clipIdx];
      final nextTrashedVideos = List<VideoRollItem>.of(
        current.trashedVideoClips,
      )..removeAt(clipIdx);
      _sessionPhotosLibraryUris.remove(id);
      final clearBanner = _pruneQuickUndoEntriesForIds(<String>{id});
      final topLabel = _quickUndoHistory.topLabel;
      _commitTrashOrUndoState(
        current.copyWith(
          trashedVideoClips: nextTrashedVideos,
          clearQuickUndoBanner: clearBanner,
          quickUndoStackLabel: topLabel,
          clearQuickUndoStackLabel: topLabel == null,
        ),
      );
      return _purgeVideoClipStorage(clip, <VideoRollItem>[
        ..._currentState.capturedVideoClips,
        ...nextTrashedVideos,
      ]).whenComplete(() => unawaited(refreshStorageBreakdown()));
    }
    return SynchronousFuture<void>(null);
  }

  /// Permanently purges all items currently in the Darkroom Trash Bin.
  Future<void> emptyTrash() {
    final current = _currentState;
    if (!current.hasTrashedItems) {
      return SynchronousFuture<void>(null);
    }
    final photosToPurge = List<CapturedFrameRecord>.of(current.trashedRoll);
    final videosToPurge = List<VideoRollItem>.of(current.trashedVideoClips);
    final purgedIds = <String>{
      for (final p in photosToPurge) p.id,
      for (final v in videosToPurge) v.id,
    };
    for (final p in photosToPurge) {
      _cleanupInMemoryPhotoReferences(p.id, p);
    }
    for (final v in videosToPurge) {
      _sessionPhotosLibraryUris.remove(v.id);
    }
    final clearBanner = _pruneQuickUndoEntriesForIds(purgedIds);
    final topLabel = _quickUndoHistory.topLabel;
    _commitTrashOrUndoState(
      current.copyWith(
        trashedRoll: const <CapturedFrameRecord>[],
        trashedVideoClips: const <VideoRollItem>[],
        clearQuickUndoBanner: clearBanner,
        quickUndoStackLabel: topLabel,
        clearQuickUndoStackLabel: topLabel == null,
      ),
    );

    return _runSequentially<CapturedFrameRecord>(
          photosToPurge,
          (photo) => _afterInFlightCaptureFlush(
            photo.id,
            () => SynchronousFuture<void>(null),
          ),
        )
        .then(
          (_) => _rollStore.deleteFramesPermanently(
            photosToPurge.map((photo) => photo.id),
          ),
        )
        .then(
          (_) => _runSequentially<VideoRollItem>(
            videosToPurge,
            (clip) =>
                _purgeVideoClipStorage(clip, _currentState.capturedVideoClips),
          ),
        )
        .whenComplete(() => unawaited(refreshStorageBreakdown()));
  }

  static List<T> _insertSortedNewestFirst<T>(
    List<T> existing,
    T restored,
    String Function(T) idOf,
    DateTime? Function(T) timeOf,
  ) {
    final restoredId = idOf(restored);
    final merged =
        <T>[
          for (final item in existing)
            if (idOf(item) != restoredId) item,
          restored,
        ]..sort((a, b) {
          final aTime = timeOf(a);
          final bTime = timeOf(b);
          if (aTime != null && bTime != null) {
            final cmp = bTime.compareTo(aTime);
            if (cmp != 0) {
              return cmp;
            }
          }
          final aNum = parseRollFrameNumber(idOf(a)) ?? 0;
          final bNum = parseRollFrameNumber(idOf(b)) ?? 0;
          if (aNum != bNum) {
            return bNum.compareTo(aNum);
          }
          return idOf(b).compareTo(idOf(a));
        });
    return merged;
  }
}
