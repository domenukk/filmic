part of 'filmic_controller.dart';

/// Roll store initialization, progressive/full restoration, look/settings
/// merging, and post-restore hardware/video synchronization for
/// [FilmicStudioController].
extension FilmicStudioControllerRollRestoreX on FilmicStudioController {
  void _initRollStore(
    Object session,
    FilmicStudioState initialState,
    void Function(FilmicStudioState state) onInitialStateUpdated,
  ) {
    void applyInitialOrLive(FilmicStudioState updated) {
      if (_currentStateOrNull != null) {
        _setState(updated);
      } else {
        onInitialStateUpdated(updated);
      }
    }

    final restoreCompleter = Completer<void>();
    _rollRestoreGate = restoreCompleter.future;
    void completeRestoreGate() {
      if (identical(_rollRestoreGate, restoreCompleter.future)) {
        _rollRestoreGate = null;
      }
      if (!restoreCompleter.isCompleted) {
        restoreCompleter.complete();
      }
    }

    unawaited(
      _rollStore
          .load(
            onSettingsRestored:
                (studioSettings, cameraSession, filmRollSession) {
                  if (!identical(_session, session) ||
                      _currentStateOrNull == null) {
                    return;
                  }
                  final current = _currentState;
                  if (current.capturedRoll.isNotEmpty ||
                      current.inFlightCaptureFrameId != null) {
                    return;
                  }
                  final normalizedSession = _normalizeNonBlockingRollSession(
                    filmRollSession,
                  );
                  final shouldRestoreLook =
                      cameraSession != null &&
                      !normalizedSession.isStockLocked &&
                      !_userModifiedCameraLookBeforeRestore &&
                      !current.filmLabGradesSelectedPhoto;
                  final earlyRestored = RestoredRoll(
                    frames: const <CapturedFrameRecord>[],
                    damaged: const <DamagedRollEntry>[],
                    nextFrameNumber: 1,
                    filmRollSession: normalizedSession,
                    studioSettings: studioSettings,
                    cameraSession: cameraSession,
                  );
                  final mergedEarly = _mergeRestoredLookAndSettings(
                    current: current,
                    restoredRoll: earlyRestored,
                    restoredSession: normalizedSession,
                    shouldRestoreCameraSessionLook: shouldRestoreLook,
                  ).copyWith(filmRollSession: normalizedSession);
                  _isApplyingRestoredSettings = true;
                  try {
                    _setState(mergedEarly);
                  } finally {
                    _isApplyingRestoredSettings = false;
                  }
                },
            onInitialFrameRestored: (firstFrame) {
              if (!identical(_session, session) ||
                  _currentStateOrNull == null) {
                return;
              }
              final current = _currentState;
              if (current.capturedRoll.isNotEmpty ||
                  current.trashedRoll.isNotEmpty ||
                  current.inFlightCaptureFrameId != null) {
                return;
              }
              _progressiveInitialRestoredFrame = firstFrame;
              if (firstFrame.hasLoadedPreview) {
                _touchPreviewLru(firstFrame.id);
              }
              if (firstFrame.isTrashed) {
                _setState(
                  current.copyWith(
                    trashedRoll: <CapturedFrameRecord>[firstFrame],
                  ),
                );
                return;
              }
              _setState(
                current.copyWith(
                  capturedRoll: <CapturedFrameRecord>[firstFrame],
                  inspectedDngMetadata: firstFrame.rawMetadata,
                  clearInspectedDngMetadata: firstFrame.rawMetadata == null,
                ),
              );
            },
          )
          .then(
            (restoredRoll) {
              if (!identical(_session, session)) {
                completeRestoreGate();
                return;
              }
              _applyRestoredRollSnapshot(
                session: session,
                initialState: initialState,
                restoredRoll: restoredRoll,
                applyInitialOrLive: applyInitialOrLive,
                completeRestoreGate: completeRestoreGate,
              );
            },
            onError: (Object err, StackTrace stack) {
              if (!identical(_session, session)) {
                completeRestoreGate();
                return;
              }
              debugPrint(
                'FilmicStudioController: roll restore failed: $err\n$stack',
              );
              _progressiveInitialRestoredFrame = null;
              final current = _currentStateOrNull ?? initialState;
              applyInitialOrLive(
                current.copyWith(
                  rollRestore: RollRestoreFailed(reason: err.toString()),
                ),
              );
              completeRestoreGate();
            },
          ),
    );
  }

  FilmRollSession _normalizeNonBlockingRollSession(FilmRollSession session) =>
      session;

  void _applyRestoredRollSnapshot({
    required Object session,
    required FilmicStudioState initialState,
    required RestoredRoll restoredRoll,
    required void Function(FilmicStudioState updated) applyInitialOrLive,
    required VoidCallback completeRestoreGate,
  }) {
    final hadDirtyBeforeRestore = _hasDirtyStudioSettings;
    final restoredSession = _normalizeNonBlockingRollSession(
      restoredRoll.filmRollSession,
    );
    final current = _currentStateOrNull ?? initialState;
    final shouldRestoreCameraSessionLook =
        restoredRoll.cameraSession != null &&
        !restoredSession.isStockLocked &&
        !_userModifiedCameraLookBeforeRestore &&
        !current.filmLabGradesSelectedPhoto;

    final lookAndSettingsMerged = _mergeRestoredLookAndSettings(
      current: current,
      restoredRoll: restoredRoll,
      restoredSession: restoredSession,
      shouldRestoreCameraSessionLook: shouldRestoreCameraSessionLook,
    );

    final hadUserStartupCaptures =
        lookAndSettingsMerged.capturedRoll.any(
          (f) => !identical(f, _progressiveInitialRestoredFrame),
        ) ||
        lookAndSettingsMerged.trashedRoll.any(
          (f) => !identical(f, _progressiveInitialRestoredFrame),
        );

    final (
      mergedRollFrames,
      mergedTrashedFrames,
      updatedInFlightId,
      shiftedSelectedRollItemId,
    ) = _mergeRestoredRollFrames(
      current: lookAndSettingsMerged,
      restoredRoll: restoredRoll,
    );
    _loadedPreviewLruIds.clear();
    _scopesHydratedFrameIds.clear();
    for (final frame in mergedTrashedFrames.reversed) {
      if (frame.hasLoadedPreview) {
        _touchPreviewLru(frame.id);
      }
    }
    for (final frame in mergedRollFrames.reversed) {
      if (frame.hasLoadedPreview) {
        _touchPreviewLru(frame.id);
      }
    }
    final mergedSession = !hadUserStartupCaptures
        ? restoredSession
        : lookAndSettingsMerged.filmRollSession;
    final existingActiveClipIds = lookAndSettingsMerged.capturedVideoClips
        .map((c) => c.id)
        .toSet();
    final existingTrashedClipIds = lookAndSettingsMerged.trashedVideoClips
        .map((c) => c.id)
        .toSet();
    final mergedVideoClips = <VideoRollItem>[
      ...lookAndSettingsMerged.capturedVideoClips,
      for (final clip in restoredRoll.videoClips)
        if (!clip.isTrashed &&
            !existingActiveClipIds.contains(clip.id) &&
            !existingTrashedClipIds.contains(clip.id))
          clip,
    ];
    final mergedTrashedVideoClips = <VideoRollItem>[
      ...lookAndSettingsMerged.trashedVideoClips,
      for (final clip in restoredRoll.videoClips)
        if (clip.isTrashed &&
            !existingTrashedClipIds.contains(clip.id) &&
            !existingActiveClipIds.contains(clip.id))
          clip,
    ];
    final resolvedVideoId =
        lookAndSettingsMerged.selectedVideoClipId ??
        (shiftedSelectedRollItemId == null &&
                mergedVideoClips.isNotEmpty &&
                (mergedRollFrames.isEmpty ||
                    (mergedRollFrames.first.capturedAt != null &&
                        mergedVideoClips.first.capturedAt.isAfter(
                          mergedRollFrames.first.capturedAt!,
                        )))
            ? mergedVideoClips.first.id
            : null);
    final resolvedRollItemId =
        shiftedSelectedRollItemId ??
        resolvedVideoId ??
        (mergedRollFrames.isNotEmpty
            ? mergedRollFrames.first.effectiveStackId
            : updatedInFlightId);
    final restoredState = lookAndSettingsMerged.copyWith(
      capturedRoll: mergedRollFrames,
      trashedRoll: mergedTrashedFrames,
      inFlightCaptureFrameId: updatedInFlightId,
      capturedVideoClips: mergedVideoClips,
      trashedVideoClips: mergedTrashedVideoClips,
      selectedRollItemId: resolvedRollItemId,
      selectedVideoClipId: resolvedVideoId,
      damagedRollEntries: restoredRoll.damaged,
      rollRestore: const RollRestored(),
      filmRollSession: mergedSession,
      inspectedDngMetadata:
          resolvedVideoId == null && mergedRollFrames.isNotEmpty
          ? mergedRollFrames.first.rawMetadata
          : null,
      clearInspectedDngMetadata:
          resolvedVideoId != null ||
          mergedRollFrames.isEmpty ||
          mergedRollFrames.first.rawMetadata == null,
    );
    _clearFramedPreviewCache();
    _isApplyingRestoredSettings = true;
    try {
      applyInitialOrLive(restoredState);
    } finally {
      _isApplyingRestoredSettings = false;
    }
    if (mergedRollFrames.isNotEmpty &&
        (!mergedRollFrames.first.hasLoadedPreview ||
            (restoredState.activeWorkspace == WorkspaceTab.darkroom &&
                _needsManifestScopesHydration(mergedRollFrames.first)))) {
      final firstActiveId = mergedRollFrames.first.id;
      if (_currentStateOrNull != null) {
        unawaited(ensureCapturePreviewLoaded(firstActiveId));
      } else {
        Future<void>.microtask(() {
          if (identical(_session, session)) {
            unawaited(ensureCapturePreviewLoaded(firstActiveId));
          }
        });
      }
    }
    if (hadDirtyBeforeRestore) {
      flushPersistedStudioSettings();
    }
    if (restoredState.gpsTaggingMode == GpsTaggingMode.on) {
      if (_currentStateOrNull != null) {
        _syncGpsTrackingState();
      } else {
        Future<void>.microtask(() {
          if (identical(_session, session)) {
            _syncGpsTrackingState();
          }
        });
      }
    }
    if (_currentStateOrNull != null) {
      unawaited(refreshStorageBreakdown());
    } else {
      Future<void>.microtask(() {
        if (identical(_session, session)) {
          unawaited(refreshStorageBreakdown());
        }
      });
    }
    _syncPostRestoreHardwareAndVideos(
      session: session,
      restoredRoll: restoredRoll,
      restoredState: restoredState,
      shouldRestoreCameraSessionLook: shouldRestoreCameraSessionLook,
      hasMergedVideos: mergedVideoClips.isNotEmpty,
      completeRestoreGate: completeRestoreGate,
    );
    if (kIsWeb &&
        (mergedVideoClips.isNotEmpty || mergedTrashedVideoClips.isNotEmpty)) {
      unawaited(_rehydrateWebIndexedDbVideoClips(session));
    }
  }

  Future<void> _rehydrateWebIndexedDbVideoClips(Object session) async {
    Future<List<VideoRollItem>> rehydrateList(List<VideoRollItem> list) async {
      final out = <VideoRollItem>[];
      for (final clip in list) {
        final freshUrl = await _recipeIo.restoreWebVideoClipUrl(clip.id);
        final freshDevUrl = clip.developedVideoPath != null
            ? await _recipeIo.restoreWebVideoClipUrl(
                webDevelopedVideoStorageKey(clip.id),
              )
            : null;
        var next = (freshUrl != null && freshUrl.isNotEmpty)
            ? clip.copyWith(videoFilePath: freshUrl)
            : clip;
        if (freshDevUrl != null && freshDevUrl.isNotEmpty) {
          next = next.copyWith(developedVideoPath: freshDevUrl);
        }
        out.add(next);
      }
      return out;
    }

    final cur = _currentStateOrNull;
    if (cur == null || !identical(_session, session)) {
      return;
    }
    final nextActive = await rehydrateList(cur.capturedVideoClips);
    final nextTrashed = await rehydrateList(cur.trashedVideoClips);
    if (!identical(_session, session) || _currentStateOrNull == null) {
      return;
    }
    _setState(
      _currentState.copyWith(
        capturedVideoClips: nextActive,
        trashedVideoClips: nextTrashed,
      ),
    );
  }

  FilmicStudioState _mergeRestoredLookAndSettings({
    required FilmicStudioState current,
    required RestoredRoll restoredRoll,
    required FilmRollSession restoredSession,
    required bool shouldRestoreCameraSessionLook,
  }) {
    final restoredCameraSession = restoredRoll.cameraSession;
    if (restoredRoll.studioSettings != null) {
      final studioMerged = _mergeRestoredStudioSettings(
        current: current,
        restoredSession: restoredSession,
        saved: restoredRoll.studioSettings,
      );
      return studioMerged.copyWith(
        showLevelIndicator: _userModifiedLevelBeforeRestore
            ? current.showLevelIndicator
            : (restoredRoll.studioSettings!.showLevelIndicator ??
                  restoredCameraSession?.showLevelIndicator ??
                  studioMerged.showLevelIndicator),
        autoExposureGuardrails: shouldRestoreCameraSessionLook
            ? restoredCameraSession!.autoExposureGuardrails
            : studioMerged.autoExposureGuardrails,
        photoFrameConfig:
            restoredCameraSession != null &&
                !studioMerged.photoFrameConfig.isEnabled
            ? restoredCameraSession.photoFrameConfig
            : studioMerged.photoFrameConfig,
      );
    }
    final (
      effectiveStockId,
      effectivePushPullStop,
      effectiveRecipe,
      effectiveToneCurves,
      effectiveEditHistory,
    ) = _resolveRestoredLook(
      current: current,
      restoredSession: restoredSession,
      restoredCameraSession: restoredCameraSession,
      shouldRestorePersistedLook: shouldRestoreCameraSessionLook,
    );
    return current.copyWith(
      activeStockId: effectiveStockId,
      activePushPullStop: effectivePushPullStop,
      activeRecipe: effectiveRecipe,
      clearActiveEditDocument: !identical(
        effectiveRecipe,
        current.activeRecipe,
      ),
      toneCurveSamples: effectiveToneCurves,
      editHistory: effectiveEditHistory,
      showLevelIndicator:
          (restoredCameraSession != null && !_userModifiedLevelBeforeRestore)
          ? restoredCameraSession.showLevelIndicator
          : current.showLevelIndicator,
      autoExposureGuardrails: shouldRestoreCameraSessionLook
          ? restoredCameraSession!.autoExposureGuardrails
          : current.autoExposureGuardrails,
      photoFrameConfig:
          restoredCameraSession != null && !current.photoFrameConfig.isEnabled
          ? restoredCameraSession.photoFrameConfig
          : current.photoFrameConfig,
      lastExportedDeepLink: shouldRestoreCameraSessionLook
          ? _bridge.encodeDeepLink(effectiveRecipe)
          : current.lastExportedDeepLink,
    );
  }

  void _syncPostRestoreHardwareAndVideos({
    required Object session,
    required RestoredRoll restoredRoll,
    required FilmicStudioState restoredState,
    required bool shouldRestoreCameraSessionLook,
    required bool hasMergedVideos,
    required VoidCallback completeRestoreGate,
  }) {
    if (_currentStateOrNull != null) {
      if (shouldRestoreCameraSessionLook ||
          restoredRoll.studioSettings != null) {
        _refreshViewfinder();
      }
      if (restoredState.liveCameraStatus is LiveCameraStreaming) {
        syncHardwareFlashConfiguration();
        if (!restoredState.activeRecipe.smartAwb) {
          _syncHardwareWhiteBalanceLock(locked: true);
        }
        if (restoredRoll.studioSettings?.lensFocalMm != null) {
          final targetRoute = restoredState.activeLensRoute;
          if (targetRoute != null) {
            unawaited(routeLensLatestWins(targetRoute));
          }
        }
        if (restoredState.focusExposureHud.exposureBiasEv.abs() >
            LayoutConstants.exposureCompVisibleThresholdEv) {
          unawaited(
            _dispatchExposureBiasLatestWins(
              restoredState.focusExposureHud.exposureBiasEv,
            ),
          );
        }
      }
    }
    completeRestoreGate();
    if (restoredRoll.pendingPhotoCaptures.isNotEmpty) {
      final recoveryFuture = Future<void>.microtask(() async {
        if (!identical(_session, session)) {
          return;
        }
        await resumePendingPhotoCaptures(
          session,
          restoredRoll.pendingPhotoCaptures,
        );
      });
      _trackInFlightCaptureFlush(
        _pendingPhotoRecoveryBatchFlushKey,
        recoveryFuture,
      );
    }
    if (restoredRoll.pendingVideoRecording != null || hasMergedVideos) {
      final videoRecoveryFuture = Future<void>.microtask(() async {
        if (!identical(_session, session)) {
          return;
        }
        await _recoverInterruptedVideoRecordingIfNeeded(
          session,
          restoredRoll.pendingVideoRecording,
        );
        if (!identical(_session, session)) {
          return;
        }
        await adoptPurgeableVideoFiles();
        if (!identical(_session, session)) {
          return;
        }
        if (!_cameraService.supportsVideoDevelop) {
          _clearStaleVideoDevelopJobs();
          await _resumePendingVideoLibraryAutoSaves(session);
          return;
        }
        await reconcileCompletedVideoDevelopmentsOnDisk();
        if (identical(_session, session) &&
            !_isLiveCameraViewfinderBlockingAutoVideoResume) {
          unawaited(resumePendingVideoDevelopments());
        }
      });
      _trackInFlightCaptureFlush(
        _pendingVideoRecoveryBatchFlushKey,
        videoRecoveryFuture,
      );
    }
  }

  (
    FilmStockId,
    FilmPushPullStop,
    FilmRecipe,
    ToneCurveSamples,
    EditHistoryState,
  )
  _resolveRestoredLook({
    required FilmicStudioState current,
    required FilmRollSession restoredSession,
    required PersistedCameraSession? restoredCameraSession,
    required bool shouldRestorePersistedLook,
  }) {
    final effectiveStockId = restoredSession.isStockLocked
        ? restoredSession.lockedStockId
        : (shouldRestorePersistedLook
              ? restoredCameraSession!.activeStockId
              : current.activeStockId);
    final effectivePushPullStop = shouldRestorePersistedLook
        ? restoredCameraSession!.activePushPullStop
        : (restoredSession.isStockLocked &&
                  effectiveStockId != current.activeStockId
              ? FilmPushPullStop.boxSpeed
              : current.activePushPullStop);
    final effectiveRecipe = shouldRestorePersistedLook
        ? _bridge.sanitize(restoredCameraSession!.activeRecipe)
        : (restoredSession.isStockLocked &&
                  effectiveStockId != current.activeStockId
              ? _bridge.sanitize(
                  _bridge.presetForStock(effectiveStockId).recipe,
                )
              : current.activeRecipe);
    if (shouldRestorePersistedLook) {
      _recipeBeforePushPull = effectivePushPullStop == FilmPushPullStop.boxSpeed
          ? null
          : _bridge.sanitize(
              effectivePushPullStop.removeFromRecipe(effectiveRecipe),
            );
    }
    final effectiveToneCurves =
        (shouldRestorePersistedLook || effectiveRecipe != current.activeRecipe)
        ? _bridge.evaluateToneCurves(effectiveRecipe)
        : current.toneCurveSamples;
    final effectiveEditHistory = shouldRestorePersistedLook
        ? EditHistoryState.seeded(
            recipe: effectiveRecipe,
            stockId: effectiveStockId,
            stockName: _stockNameForId(
              effectiveStockId,
              current.filmStockCatalog,
            ),
            pushPullStop: effectivePushPullStop,
          )
        : current.editHistory;
    return (
      effectiveStockId,
      effectivePushPullStop,
      effectiveRecipe,
      effectiveToneCurves,
      effectiveEditHistory,
    );
  }

  (List<CapturedFrameRecord>, List<CapturedFrameRecord>, String?, String?)
  _mergeRestoredRollFrames({
    required FilmicStudioState current,
    required RestoredRoll restoredRoll,
  }) {
    final baseNext = restoredRoll.nextFrameNumber;
    final preRestoreIssuedCount = _captureCounter - 1;
    final offset = baseNext > 1 ? baseNext - 1 : 0;
    _preRestoreFrameOffset = offset;
    final pendingPathUpdates =
        <
          String,
          ({String jpegPath, String? dngPath, String? originalJpegPath})
        >{};
    final pendingFlushUpdates = <String, Future<void>>{};
    final pendingJobIdUpdates = <String, String>{};
    final shiftedIdByOldId = <String, String>{};
    final progressiveFrame = _progressiveInitialRestoredFrame;
    _progressiveInitialRestoredFrame = null;

    if (offset > 0 && _cancelledOrTrashedFrameIds.isNotEmpty) {
      final extraShiftedCancelled = <String>{};
      for (final cancelledId in _cancelledOrTrashedFrameIds) {
        final num = parseRollFrameNumber(cancelledId);
        if (num != null && num <= preRestoreIssuedCount) {
          extraShiftedCancelled.add(formatRollFrameId(num + offset));
        }
      }
      _cancelledOrTrashedFrameIds.addAll(extraShiftedCancelled);
    }

    CapturedFrameRecord shiftStartupFrame(CapturedFrameRecord frame) {
      final num = parseRollFrameNumber(frame.id);
      if (offset > 0 &&
          num != null &&
          _unshiftedPreRestoreRecords.remove(frame)) {
        final assignedId = formatRollFrameId(num + offset);
        shiftedIdByOldId[frame.id] = assignedId;
        _shiftedRecordIds[frame] = assignedId;
        final filePaths = _fileBackedCapturePaths.remove(frame.id);
        if (filePaths != null) {
          pendingPathUpdates[assignedId] = filePaths;
        }
        final inFlightFlush = _inFlightCaptureFlushes.remove(frame.id);
        if (inFlightFlush != null) {
          pendingFlushUpdates[assignedId] = inFlightFlush;
        }
        final pendingJobId = _pendingPhotoJobIdByFrameId.remove(frame.id);
        if (pendingJobId != null) {
          pendingJobIdUpdates[assignedId] = pendingJobId;
        }
        return frame.copyWith(id: assignedId);
      }
      return frame;
    }

    final renumberedStartupFrames = <CapturedFrameRecord>[
      for (final frame in current.capturedRoll)
        if (!identical(frame, progressiveFrame)) shiftStartupFrame(frame),
    ];
    final renumberedStartupTrashed = <CapturedFrameRecord>[
      for (final frame in current.trashedRoll)
        if (!identical(frame, progressiveFrame)) shiftStartupFrame(frame),
    ];
    _fileBackedCapturePaths.addAll(pendingPathUpdates);
    _pendingPhotoJobIdByFrameId.addAll(pendingJobIdUpdates);
    pendingFlushUpdates.forEach(_trackInFlightCaptureFlush);
    final mergedRollFrames = <CapturedFrameRecord>[
      ...renumberedStartupFrames,
      for (final frame in restoredRoll.frames)
        if (!frame.isTrashed) frame,
    ];
    final mergedTrashedFrames = <CapturedFrameRecord>[
      ...renumberedStartupTrashed,
      for (final frame in restoredRoll.frames)
        if (frame.isTrashed) frame,
    ];
    final currentInFlightId = current.inFlightCaptureFrameId;
    final inFlightNum = currentInFlightId != null
        ? parseRollFrameNumber(currentInFlightId)
        : null;
    final updatedInFlightId =
        (offset > 0 &&
            inFlightNum != null &&
            _unshiftedPreRestoreNumbers.contains(inFlightNum))
        ? formatRollFrameId(inFlightNum + offset)
        : (currentInFlightId != null
              ? (shiftedIdByOldId[currentInFlightId] ?? currentInFlightId)
              : null);
    final currentSelectedId = current.selectedRollItemId;
    String? shiftedSelectedId;
    if (currentSelectedId != null &&
        !(progressiveFrame != null &&
            currentSelectedId == progressiveFrame.id &&
            renumberedStartupFrames.isEmpty)) {
      shiftedSelectedId =
          shiftedIdByOldId[currentSelectedId] ??
          ((currentSelectedId == currentInFlightId)
              ? updatedInFlightId
              : currentSelectedId);
    }
    final requiredNextCounter = baseNext + preRestoreIssuedCount;
    if (requiredNextCounter > _captureCounter) {
      _captureCounter = requiredNextCounter;
    }
    return (
      mergedRollFrames,
      mergedTrashedFrames,
      updatedInFlightId,
      shiftedSelectedId,
    );
  }
}
