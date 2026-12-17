part of 'filmic_controller.dart';

Future<void> _runSequentially<T>(
  List<T> items,
  Future<void> Function(T item) action,
) {
  Future<void> step(int index) {
    if (index >= items.length) {
      return SynchronousFuture<void>(null);
    }
    return action(items[index]).then((_) => step(index + 1));
  }

  return step(0);
}

/// Selection reconciliation, storage purge, and Quick Undo pruning
/// helpers for [FilmicStudioControllerTrashX].
extension FilmicStudioControllerTrashHelpersX on FilmicStudioController {
  FilmicStudioState _applySelectionAndBanner(
    FilmicStudioState base, {
    required _ResolvedRollSelection selection,
    QuickUndoBannerState? banner,
    bool clearBanner = false,
    String? stackLabel,
  }) {
    final effectiveLabel = banner?.label ?? stackLabel;
    return base.copyWith(
      selectedCaptureIndex: selection.selectedCaptureIndex,
      selectedVideoClipId: selection.selectedVideoClipId,
      clearSelectedVideoClipId: selection.selectedVideoClipId == null,
      selectedRollItemId: selection.selectedRollItemId,
      clearSelectedRollItemId: selection.selectedRollItemId == null,
      activeRenderIdByStackId: selection.activeRenderIdByStackId,
      inspectedDngMetadata: selection.inspectedDngMetadata,
      clearInspectedDngMetadata: selection.inspectedDngMetadata == null,
      quickUndoBanner: banner,
      clearQuickUndoBanner: clearBanner,
      quickUndoStackLabel: effectiveLabel,
      clearQuickUndoStackLabel: clearBanner && effectiveLabel == null,
    );
  }

  Future<void> _updatePhotosMetadataSequentially(
    List<CapturedFrameRecord> photos,
  ) =>
      _runSequentially<CapturedFrameRecord>(
        photos,
        (target) => _afterInFlightCaptureFlush(
          target.id,
          () => _rollStore.updateFrameSaveMetadata(target),
        ),
      );

  Future<void> _purgeVideoClipStorage(
    VideoRollItem clip,
    List<VideoRollItem> remainingAllClips,
  ) async {
    if (clip.pendingDevelopJobId != null ||
        _activeVideoDevelopClipIds.contains(clip.id)) {
      await cancelVideoDevelop(clip.id);
    }
    final sharesSourceVideo = clip.videoFilePath.isNotEmpty &&
        remainingAllClips.any(
          (other) =>
              other.id != clip.id &&
              (other.videoFilePath == clip.videoFilePath ||
                  other.developedVideoPath == clip.videoFilePath),
        );
    final sharesSidecar = clip.xmpSidecarPath != null &&
        clip.xmpSidecarPath!.isNotEmpty &&
        remainingAllClips.any(
          (other) =>
              other.id != clip.id &&
              other.xmpSidecarPath == clip.xmpSidecarPath,
        );
    final devPath = clip.developedVideoPath;
    final canDeleteDevPath = devPath != null &&
        devPath.isNotEmpty &&
        (!sharesSourceVideo || devPath != clip.videoFilePath) &&
        !remainingAllClips.any(
          (other) =>
              other.id != clip.id &&
              (other.developedVideoPath == devPath ||
                  other.videoFilePath == devPath),
        );
    if (clip.fileStatus == VideoClipFileStatus.recorded) {
      final pathsToDelete = <String>{
        if (!sharesSourceVideo && clip.videoFilePath.isNotEmpty)
          clip.videoFilePath,
        if (canDeleteDevPath) devPath,
        if (!sharesSidecar &&
            clip.xmpSidecarPath != null &&
            clip.xmpSidecarPath!.isNotEmpty)
          clip.xmpSidecarPath!,
      };
      for (final path in pathsToDelete) {
        await _deleteFileQuietly(path);
      }
    }
    if (kIsWeb && !sharesSourceVideo) {
      await _recipeIo.deleteWebVideoClip(clip.id);
    }
    if (kIsWeb && canDeleteDevPath) {
      await _recipeIo.deleteWebVideoClip(webDevelopedVideoStorageKey(clip.id));
    }
    await _rollStore.deleteVideoClipPermanently(clip, remainingAllClips);
  }

  void _cleanupInMemoryPhotoReferences(
    String frameId, [
    CapturedFrameRecord? record,
  ]) {
    if (record != null) {
      GaplessBmpImage.evict(record.developed.previewBmpBytes);
      if (record.developed.hasInMemoryUngradedPreview) {
        GaplessBmpImage.evict(record.developed.ungradedBmpBytes);
      }
    }
    _loadedPreviewLruIds.remove(frameId);
    _fileBackedCapturePaths.remove(frameId);
    _inFlightPreviewLoads.remove(frameId);
    _scopesHydratedFrameIds.remove(frameId);
    _inFlightScopesHydrations.remove(frameId);
    _sessionPhotosLibraryUris.remove(frameId);
    if (_activeDngPreviewSessionCaptureId == frameId) {
      _closeActiveDngPreviewSession();
    }
    if (_cachedRawNegativeId == frameId) {
      _cachedRawNegativeId = null;
      _cachedRawNegativeBytes = null;
    }
    if (_cachedUngradedPreviewId == frameId) {
      final cachedUngraded = _cachedUngradedPreviewBytes;
      _cachedUngradedPreviewId = null;
      _cachedUngradedPreviewBytes = null;
      if (cachedUngraded != null) {
        GaplessBmpImage.evict(cachedUngraded);
      }
    }
    _clearFramedPreviewCache();
  }

  void _pruneSupersedingTrashUndoEntries(String itemId) {
    _quickUndoHistory.entries.removeWhere(
      (entry) =>
          (entry.actionKind == QuickUndoActionKind.trashPhoto ||
              entry.actionKind == QuickUndoActionKind.trashVideo) &&
          entry.referencesItemId(itemId),
    );
  }

  bool _pruneQuickUndoEntriesForIds(Set<String> ids) {
    final history = _quickUndoHistory;
    final activeBannerId = _currentState.quickUndoBanner?.id;
    var removedActiveBanner = false;
    final evictedPrunedIds = <String>{};
    final survivingEntries = <_QuickUndoStackEntry>[];
    for (final entry in history.entries) {
      if (!ids.any(entry.referencesItemId)) {
        survivingEntries.add(entry);
        continue;
      }
      evictedPrunedIds.addAll(ids.intersection(entry.prunedPhotoIds.toSet()));
      final narrowed = entry.withoutItemIds(ids);
      if (narrowed != null) {
        survivingEntries.add(narrowed);
      } else if (entry.id == activeBannerId) {
        removedActiveBanner = true;
      }
    }
    history.entries
      ..clear()
      ..addAll(survivingEntries);
    _purgeSupersededPrunedNegatives(evictedPrunedIds);
    if (removedActiveBanner || history.entries.isEmpty) {
      history.cancelTimer();
    }
    return removedActiveBanner || history.entries.isEmpty;
  }

  void _ensureSelectedPhotoPreviewLoaded(CapturedFrameRecord? selectedPhoto) {
    if (selectedPhoto == null) {
      return;
    }
    if (!selectedPhoto.hasLoadedPreview ||
        _needsManifestScopesHydration(selectedPhoto)) {
      unawaited(ensureCapturePreviewLoaded(selectedPhoto.id));
    } else {
      _touchPreviewLru(selectedPhoto.id);
    }
  }

  _ResolvedRollSelection _selectionForPhotoId(
    List<CapturedFrameRecord> nextCapturedRoll,
    String photoId, {
    required Map<String, String> activeRenderMap,
    CapturedFrameRecord? fallbackPhotoIfInFlight,
  }) {
    final idx = nextCapturedRoll.indexWhere((r) => r.id == photoId);
    if (idx >= 0) {
      final resolvedPhoto = nextCapturedRoll[idx];
      final stackId = resolvedPhoto.effectiveStackId;
      final updatedMap = Map<String, String>.unmodifiable(<String, String>{
        ...activeRenderMap,
        if (nextCapturedRoll
                    .where((r) => r.effectiveStackId == stackId)
                    .length >
                1 ||
            activeRenderMap.containsKey(stackId))
          stackId: resolvedPhoto.id,
      });
      return (
        selectedCaptureIndex: idx,
        selectedVideoClipId: null,
        selectedRollItemId: stackId,
        activeRenderIdByStackId: updatedMap,
        inspectedDngMetadata: resolvedPhoto.rawMetadata,
        newlySelectedPhoto: resolvedPhoto,
      );
    }
    return (
      selectedCaptureIndex: 0,
      selectedVideoClipId: null,
      selectedRollItemId: fallbackPhotoIfInFlight?.effectiveStackId,
      activeRenderIdByStackId:
          Map<String, String>.unmodifiable(activeRenderMap),
      inspectedDngMetadata: fallbackPhotoIfInFlight?.rawMetadata,
      newlySelectedPhoto: fallbackPhotoIfInFlight,
    );
  }

  _ResolvedRollSelection _selectionForVideoId(
    FilmicStudioState current,
    List<CapturedFrameRecord> nextCapturedRoll,
    String videoId, {
    required Map<String, String> activeRenderMap,
  }) =>
      (
        selectedCaptureIndex: nextCapturedRoll.isEmpty
            ? 0
            : current.selectedCaptureIndex
                .clamp(0, nextCapturedRoll.length - 1),
        selectedVideoClipId: videoId,
        selectedRollItemId: videoId,
        activeRenderIdByStackId:
            Map<String, String>.unmodifiable(activeRenderMap),
        inspectedDngMetadata: null,
        newlySelectedPhoto: null,
      );

  Map<String, String> _resolveNextActiveRenderMap({
    required FilmicStudioState current,
    required Set<String> removedIds,
    required List<CapturedFrameRecord> nextCapturedRoll,
  }) {
    final priorStacks = groupCapturesIntoStackItems(
      current.capturedRoll,
      activeRenderIdByStackId: current.activeRenderIdByStackId,
    );
    final rawNextStacks = groupCapturesIntoStackItems(nextCapturedRoll);
    final nextStacksById = <String, PhotoRollItem>{
      for (final s in rawNextStacks) s.stackId: s,
    };
    final updated = Map<String, String>.of(current.activeRenderIdByStackId);

    for (final priorStack in priorStacks) {
      final stackId = priorStack.stackId;
      final surviving = nextStacksById[stackId];
      if (surviving == null) {
        updated.remove(stackId);
        continue;
      }
      final preferredId = updated[stackId] ?? priorStack.photo.id;
      if (surviving.stackRenders.any((r) => r.id == preferredId)) {
        continue;
      }
      final removedPos = priorStack.stackRenders.indexWhere(
        (r) => r.id == preferredId || removedIds.contains(r.id),
      );
      final clampedPos = (removedPos < 0 ? 0 : removedPos)
          .clamp(0, surviving.stackRenders.length - 1);
      updated[stackId] = surviving.stackRenders[clampedPos].id;
    }
    return updated;
  }

  _ResolvedRollSelection _resolveSelectionAfterRemovingIds({
    required FilmicStudioState current,
    required Set<String> removedIds,
    required List<CapturedFrameRecord> nextCapturedRoll,
    List<VideoRollItem>? nextCapturedVideos,
  }) {
    final effectiveVideos = nextCapturedVideos ?? current.capturedVideoClips;
    final nextActiveMap = _resolveNextActiveRenderMap(
      current: current,
      removedIds: removedIds,
      nextCapturedRoll: nextCapturedRoll,
    );
    final survivingStacks = groupCapturesIntoStackItems(
      nextCapturedRoll,
      activeRenderIdByStackId: nextActiveMap,
    );
    final survivingStacksById = <String, PhotoRollItem>{
      for (final item in survivingStacks) item.stackId: item,
    };
    final survivingVideosById = <String, VideoRollItem>{
      for (final clip in effectiveVideos)
        if (!removedIds.contains(clip.id)) clip.id: clip,
    };

    final currentSelected = current.selectedRollItem;
    if (currentSelected != null) {
      switch (currentSelected) {
        case PhotoRollItem(:final stackId):
          final survivingStack = survivingStacksById[stackId];
          if (survivingStack != null) {
            return _selectionForPhotoId(
              nextCapturedRoll,
              survivingStack.photo.id,
              activeRenderMap: nextActiveMap,
            );
          }
        case VideoRollItem(:final id):
          if (survivingVideosById.containsKey(id)) {
            return _selectionForVideoId(
              current,
              nextCapturedRoll,
              id,
              activeRenderMap: nextActiveMap,
            );
          }
      }
    }

    final priorUnified = current.unifiedRollItems;
    final priorUnifiedIdx = currentSelected == null
        ? 0
        : priorUnified.indexWhere(
            (item) => switch ((item, currentSelected)) {
              (
                PhotoRollItem(stackId: final a),
                PhotoRollItem(stackId: final b),
              ) =>
                a == b,
              (PhotoRollItem(), VideoRollItem()) ||
              (VideoRollItem(), PhotoRollItem()) ||
              (VideoRollItem(), VideoRollItem()) =>
                item.id == currentSelected.id,
            },
          );

    // CRITICAL (D-3): Keep ALL surviving items — NEVER strip `isDeveloping`!
    final remainingUnified = <RollItem?>[
      for (final item in priorUnified)
        switch (item) {
          PhotoRollItem(:final photo, :final stackId) =>
            survivingStacksById.containsKey(stackId)
                ? survivingStacksById[stackId]
                : ((current.inFlightCaptureFrameId == photo.id &&
                        !removedIds.contains(photo.id))
                    ? item
                    : null),
          VideoRollItem(:final id) => survivingVideosById[id],
        },
    ].nonNulls.toList(growable: false);

    if (remainingUnified.isEmpty) {
      return (
        selectedCaptureIndex: 0,
        selectedVideoClipId: null,
        selectedRollItemId: null,
        activeRenderIdByStackId:
            Map<String, String>.unmodifiable(nextActiveMap),
        inspectedDngMetadata: null,
        newlySelectedPhoto: null,
      );
    }

    final nextUnifiedIdx = (priorUnifiedIdx < 0 ? 0 : priorUnifiedIdx)
        .clamp(0, remainingUnified.length - 1);
    return switch (remainingUnified[nextUnifiedIdx]) {
      PhotoRollItem(:final photo) => _selectionForPhotoId(
          nextCapturedRoll,
          photo.id,
          activeRenderMap: nextActiveMap,
          fallbackPhotoIfInFlight: photo,
        ),
      VideoRollItem(:final id) => _selectionForVideoId(
          current,
          nextCapturedRoll,
          id,
          activeRenderMap: nextActiveMap,
        ),
    };
  }
}
