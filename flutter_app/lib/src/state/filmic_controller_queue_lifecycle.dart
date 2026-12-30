part of 'filmic_controller.dart';

const String _posixTempPathSegment = '/tmp/';
const String _windowsTempPathSegment = r'\Temp\';
const String _darwinUserTempPathSegment = '/var/folders/';
const String _queuedExecutionBackendLabel = 'Queued';
const int _placeholderRgbChannelBytes = 3;
const int _placeholderScopeDimension = 1;

/// Universal `t = 0ms` provisional capture queue insertion, non-hijacking
/// background completion commit, queue cancellation guards, and staged file
/// persistence for [FilmicStudioController] (`S61.2`).
extension FilmicStudioControllerQueueLifecycleX on FilmicStudioController {
  bool _isFrameCancelledOrTrashed(String frameId) {
    if (frameId.isEmpty) {
      return false;
    }
    if (_cancelledOrTrashedFrameIds.contains(frameId) ||
        _captureQueue.isCancelledFrameId(frameId)) {
      return true;
    }
    return _currentStateOrNull?.trashedRoll.any((r) => r.id == frameId) ??
        false;
  }

  int _allocateProvisionalFrameNumber() {
    final assigned = _captureCounter;
    _captureCounter += 1;
    if (_rollRestoreGate != null) {
      _unshiftedPreRestoreNumbers.add(assigned);
    }
    return assigned;
  }

  String _peekProvisionalFrameId(int frameNumber) {
    if (_rollRestoreGate == null &&
        _unshiftedPreRestoreNumbers.contains(frameNumber) &&
        _preRestoreFrameOffset > 0) {
      return formatRollFrameId(frameNumber + _preRestoreFrameOffset);
    }
    return formatRollFrameId(frameNumber);
  }

  FrameScopes _placeholderScopes() =>
      _cachedPlaceholderScopes ??= _bridge.computeScopes(
        rgbBytes: Uint8List(_placeholderRgbChannelBytes),
        width: _placeholderScopeDimension,
        height: _placeholderScopeDimension,
        awbAlgorithm: _currentState.awbAlgorithm,
      );

  bool _shouldSelectNewlyQueuedItem(
    FilmicStudioState current, {
    bool explicitForegroundAction = false,
  }) {
    if (current.filmLabGradesSelectedPhoto) {
      return false;
    }
    if (explicitForegroundAction ||
        current.activeWorkspace == WorkspaceTab.viewfinder ||
        current.selectedRollItem == null) {
      return true;
    }
    return false;
  }

  /// Inserts a real provisional `isDeveloping: true` [CapturedFrameRecord] into
  /// `capturedRoll` immediately at `t = 0ms` with a snapshotted [shutterInstant]
  /// across every hardware, in-memory, Calibration Bench, import, and composite
  /// pipeline (including while `_rollRestoreGate != null`).
  CapturedFrameRecord? _insertProvisionalQueuedCaptureRecord({
    required int frameNumber,
    required String frameId,
    required CaptureMode mode,
    required FilmStockPreset stockPreset,
    required FilmRecipe recipe,
    required FilmRecipe baseRecipe,
    required CaptureOrientation captureOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required _ShutterInstant shutterInstant,
    HardwareCameraCaptureTier? captureTier,
    String? fallbackReason,
    String? cameraMake,
    String? cameraModel,
    FrameScopes? previewScopes,
    Uint8List? previewBytesOverride,
    Uint8List? ungradedBytesOverride,
    int? widthOverride,
    int? heightOverride,
    GpsCoordinates? gpsOverride,
    PendingPhotoCaptureEntry? pendingMetadata,
    bool isImported = false,
    bool explicitForegroundAction = false,
    String? stageDescriptionOverride,
  }) {
    if (_isFrameCancelledOrTrashed(frameId)) {
      return null;
    }
    final current = _currentState;
    final existing = current.capturedRoll
        .where((r) => r.id == frameId)
        .firstOrNull;
    if (existing != null) {
      return existing;
    }
    final reserved = !isImported ? _reservedRollExposures[frameNumber] : null;
    final live = current.inFlightPreviewFrame ?? current.liveFrame;
    final previewBytes =
        previewBytesOverride ?? live?.gradedBmpBytes ?? Uint8List(0);
    final ungradedBytes =
        ungradedBytesOverride ?? live?.ungradedBmpBytes ?? Uint8List(0);
    final scopes = previewScopes ?? live?.scopes ?? _placeholderScopes();
    final tierPrefix = captureTier != null
        ? '${captureTier.code}${StringConstants.readoutSeparator}'
        : '';
    final provisional = CapturedFrameRecord(
      id: frameId,
      timestampIso:
          '$tierPrefix${mode.code}${StringConstants.readoutSeparator}'
          '${stockPreset.code}${StringConstants.readoutSeparator}'
          '${StringConstants.isoPrefix}${recipe.iso}',
      captureMode: mode,
      stockPreset: stockPreset,
      recipeSnapshot: recipe,
      baseRecipeSnapshot: baseRecipe,
      developed: DevelopedFrameSummary(
        width:
            widthOverride ?? live?.width ?? AppConstants.viewfinderDefaultWidth,
        height:
            heightOverride ??
            live?.height ??
            AppConstants.viewfinderDefaultHeight,
        previewBmpBytes: previewBytes,
        ungradedBmpBytes: ungradedBytes,
        scopes: scopes,
        executionBackend:
            live?.executionBackend ?? _queuedExecutionBackendLabel,
        processingTimeMs: 0.0,
        developedSizeBytes: previewBytes.length,
        negativeSizeBytes: null,
      ),
      shutterSpeedS: pendingMetadata?.shutterSpeedS ?? current.shutterSpeedS,
      focusDistanceM: pendingMetadata?.focusDistanceM ?? current.focusDistanceM,
      lensFocalMm: snapshottedOptics.focalMm,
      hasCalibratedFocalLength: isImported
          ? (snapshottedOptics.focalMm.isFinite &&
                snapshottedOptics.focalMm > 0.0)
          : (pendingMetadata?.hasCalibratedFocalLength ??
                current.hasCalibratedFocalLength),
      lensApertureF: snapshottedOptics.apertureF,
      cropFactor: snapshottedOptics.cropFactor,
      capturedAt: shutterInstant.instant.toUtc(),
      utcOffsetMinutes: shutterInstant.timestamp.utcOffsetMinutes,
      cameraMake: FilmicStudioControllerRollX._nonEmptyCameraIdentity(
        cameraMake,
      ),
      cameraModel: FilmicStudioControllerRollX._nonEmptyCameraIdentity(
        cameraModel,
      ),
      captureTier: captureTier,
      fallbackReason: fallbackReason,
      captureOrientation: captureOrientation,
      rollNumber:
          reserved?.rollNumber ??
          (current.filmRollSession.rollNumber > 0
              ? current.filmRollSession.rollNumber
              : null),
      rollFrameNumber: reserved?.rollFrameNumber ?? frameNumber,
      pushPullStop: pendingMetadata?.pushPullStop ?? current.activePushPullStop,
      gps: gpsOverride ?? pendingMetadata?.finishing.gps,
      isDeveloping: true,
      isImported: isImported,
      photoFormat: pendingMetadata?.photoFormat ?? current.photoFileFormat,
      savedCubeLutId: pendingMetadata != null
          ? pendingMetadata.savedCubeLutId
          : (isImported ? null : current.activeSavedCubeLutId),
      customLutMixStrength: pendingMetadata != null
          ? pendingMetadata.customLutMixStrength
          : (!isImported &&
                    (current.activeSavedCubeLutId != null ||
                        current.customLutSummary != null)
                ? current.proStudioPrefs.customLutMixStrength
                : null),
    );
    if (_rollRestoreGate != null) {
      _unshiftedPreRestoreRecords.add(provisional);
    }
    final shouldSelect = _shouldSelectNewlyQueuedItem(
      current,
      explicitForegroundAction: explicitForegroundAction,
    );
    final clearInFlight =
        current.inFlightCaptureFrameId == null ||
        current.inFlightCaptureFrameId == frameId;
    _setState(
      current.copyWith(
        capturedRoll: <CapturedFrameRecord>[
          provisional,
          ...current.capturedRoll,
        ],
        selectedRollItemId: shouldSelect ? provisional.effectiveStackId : null,
        clearSelectedVideoClipId: shouldSelect,
        clearInFlightCaptureFrameId: clearInFlight,
        captureStatus: CaptureStatusInProgress(
          stageDescription:
              stageDescriptionOverride ?? 'Queued $frameId for development…',
        ),
      ),
    );
    return provisional;
  }

  void _removeProvisionalCaptureOnErrorOrCancel(
    String frameId, {
    int? frameNumber,
  }) {
    if (frameNumber != null) {
      _rollbackReservedExposureForFrame(frameNumber);
    }
    final current = _currentStateOrNull;
    if (current == null) {
      return;
    }
    final hasDeveloping = current.capturedRoll.any(
      (r) => r.id == frameId && r.isDeveloping,
    );
    final matchesInFlight = current.inFlightCaptureFrameId == frameId;
    if (!hasDeveloping && !matchesInFlight) {
      return;
    }
    final nextRoll = hasDeveloping
        ? current.capturedRoll
              .where((r) => r.id != frameId || !r.isDeveloping)
              .toList(growable: false)
        : current.capturedRoll;
    final selection = _resolveSelectionAfterRemovingIds(
      current: current,
      removedIds: <String>{frameId},
      nextCapturedRoll: nextRoll,
    );
    _commitTrashOrUndoState(
      _applySelectionAndBanner(
        current.copyWith(
          capturedRoll: nextRoll,
          clearInFlightCaptureFrameId: matchesInFlight,
        ),
        selection: selection,
      ),
    );
    _ensureSelectedPhotoPreviewLoaded(selection.newlySelectedPhoto);
  }

  /// Runs a non-file capture/import/composite task on [_captureQueue] in FIFO
  /// order, tracking it in [_inFlightCaptureFlushes] and returning `null` if
  /// cancelled via `cancelByFrameId` / `_cancelledOrTrashedFrameIds`.
  Future<T?> _runQueuedCaptureTask<T>({
    required int frameNumber,
    required String frameId,
    required Future<T> Function() task,
    String? pendingPhotoJobId,
  }) async {
    final session = _session;
    if (_isFrameCancelledOrTrashed(frameId)) {
      if (pendingPhotoJobId != null) {
        await _discardPendingPhotoJob(pendingPhotoJobId, frameId: frameId);
      }
      _removeProvisionalCaptureOnErrorOrCancel(
        frameId,
        frameNumber: frameNumber,
      );
      return null;
    }
    final completer = Completer<void>();
    _trackInFlightCaptureFlush(frameId, completer.future);
    try {
      final result = await _captureQueue.enqueueCustomTask<T>(
        frameId: frameId,
        task: task,
      );
      if (!identical(_session, session) || _captureQueue.isDisposed) {
        return null;
      }
      final currentEffectiveId = _peekProvisionalFrameId(frameNumber);
      if (result == null || _isFrameCancelledOrTrashed(currentEffectiveId)) {
        if (pendingPhotoJobId != null) {
          await _discardPendingPhotoJob(
            pendingPhotoJobId,
            frameId: currentEffectiveId,
          );
        }
        _removeProvisionalCaptureOnErrorOrCancel(
          currentEffectiveId,
          frameNumber: frameNumber,
        );
        return null;
      }
      return result;
    } on Object {
      final currentEffectiveId = _peekProvisionalFrameId(frameNumber);
      if (identical(_session, session) && !_captureQueue.isDisposed) {
        if (pendingPhotoJobId != null) {
          await _discardPendingPhotoJob(
            pendingPhotoJobId,
            frameId: currentEffectiveId,
          );
        }
        _removeProvisionalCaptureOnErrorOrCancel(
          currentEffectiveId,
          frameNumber: frameNumber,
        );
      }
      rethrow;
    } finally {
      if (!completer.isCompleted) {
        completer.complete();
      }
    }
  }

  /// Runs [task] on [_captureQueue] and commits via [onComplete].
  ///
  /// When video recording is active (`_currentState.isRecordingVideo`),
  /// [_captureQueue] is system-paused until `stopVideoCapture()`, so this
  /// returns immediately (`unawaited`, matching `_enqueueAndFinishFileCaptureDevelopment`)
  /// while tracking the entire queued development + [onComplete] in
  /// `_inFlightCaptureFlushes`.
  Future<void> _runAndCommitQueuedCaptureTask<T>({
    required int frameNumber,
    required String frameId,
    required Future<T> Function() task,
    required Future<void> Function(T result) onComplete,
    String? pendingPhotoJobId,
  }) {
    final wasPausedByVideoRecording = _currentState.isRecordingVideo;
    Future<void> executeAndCommit() async {
      final result = await _runQueuedCaptureTask<T>(
        frameNumber: frameNumber,
        frameId: frameId,
        task: task,
        pendingPhotoJobId: pendingPhotoJobId,
      );
      if (result == null || _session == null) {
        return;
      }
      await onComplete(result);
    }

    final pipelineFuture = executeAndCommit();
    _trackInFlightCaptureFlush(frameId, pipelineFuture);
    if (wasPausedByVideoRecording) {
      unawaited(pipelineFuture);
      return SynchronousFuture<void>(null);
    }
    return pipelineFuture;
  }

  bool _shouldSelectCompletedBackgroundShot({
    required FilmicStudioState current,
    required List<CapturedFrameRecord> updatedRoll,
    required CapturedFrameRecord completedRecord,
  }) {
    final completedStackId = completedRecord.effectiveStackId;
    final priorSelectedId =
        current.selectedRollItemId ?? current.selectedRollItem?.id;
    if (priorSelectedId == null) {
      return true;
    }
    if (priorSelectedId == completedStackId ||
        priorSelectedId == completedRecord.id) {
      return true;
    }
    if (current.activeWorkspace == WorkspaceTab.viewfinder &&
        !current.filmLabGradesSelectedPhoto) {
      final priorNum = parseRollFrameNumber(priorSelectedId);
      final completedNum = parseRollFrameNumber(completedStackId);
      if (priorNum != null && completedNum != null && priorNum > completedNum) {
        final newerStillPresent = updatedRoll.any(
          (r) =>
              r.effectiveStackId == priorSelectedId || r.id == priorSelectedId,
        );
        if (newerStillPresent) {
          return false;
        }
      }
      return true;
    }
    return false;
  }

  void _commitCapturedRecordToState({
    required CapturedFrameRecord record,
    required FilmRollSession updatedSession,
    required RawMetadataInfo? rawMetadata,
    required String summary,
    required double processingTimeMs,
  }) {
    if (_isFrameCancelledOrTrashed(record.id)) {
      return;
    }
    if (_rollRestoreGate != null) {
      _unshiftedPreRestoreRecords.add(record);
    }
    final current = _currentState;
    final existingIdx = current.capturedRoll.indexWhere(
      (r) => r.id == record.id,
    );
    if (existingIdx >= 0) {
      _unshiftedPreRestoreRecords.remove(current.capturedRoll[existingIdx]);
    }
    final updatedRoll = existingIdx >= 0
        ? (List<CapturedFrameRecord>.of(current.capturedRoll)
            ..[existingIdx] = record)
        : <CapturedFrameRecord>[record, ...current.capturedRoll];
    final currentInFlight = current.inFlightCaptureFrameId;
    final shouldClearInFlight =
        currentInFlight == null || currentInFlight == record.id;
    if (record.hasLoadedPreview) {
      _touchPreviewLru(record.id);
    }
    final selectCompleted = _shouldSelectCompletedBackgroundShot(
      current: current,
      updatedRoll: updatedRoll,
      completedRecord: record,
    );
    final hasOtherDeveloping = updatedRoll.any((r) => r.isDeveloping);
    _setState(
      current.copyWith(
        capturedRoll: updatedRoll,
        filmRollSession: updatedSession,
        showRewindRollPromptBanner: false,
        selectedRollItemId: selectCompleted ? record.effectiveStackId : null,
        clearSelectedVideoClipId: selectCompleted,
        clearInFlightCaptureFrameId: shouldClearInFlight,
        inspectedDngMetadata: selectCompleted
            ? rawMetadata
            : current.inspectedDngMetadata,
        clearInspectedDngMetadata: selectCompleted && rawMetadata == null,
        captureStatus: (shouldClearInFlight && !hasOtherDeveloping)
            ? CaptureStatusSucceeded(
                summary: summary,
                processingTimeMs: processingTimeMs,
              )
            : current.captureStatus,
      ),
    );
    _evictOverflowPreviewsIfNeeded();
  }

  bool _isTemporaryCaptureCachePath(String? filePath) {
    if (filePath == null || filePath.isEmpty) {
      return false;
    }
    final normalized = normalizeStoragePathSeparators(filePath);
    final rollDir = _storageLocations.rollDir;
    if (rollDir.isNotEmpty &&
        normalized.startsWith(normalizeStoragePathSeparators(rollDir))) {
      return false;
    }
    return normalized.contains(StorageConstants.androidPurgeableCacheSegment) ||
        normalized.contains(StorageConstants.purgeableCacheSegment) ||
        normalized.contains(_posixTempPathSegment) ||
        normalized.contains(_darwinUserTempPathSegment) ||
        filePath.contains(_windowsTempPathSegment);
  }

  void _cleanupTempCaptureCacheFiles({
    required String frameId,
    required bool hasNegative,
    required bool hasOriginalJpeg,
    required PhotoFileFormat photoFormat,
    required String? tempNegativePath,
    required String? tempDevelopedJpegPath,
    required String? tempOriginalJpegPath,
  }) {
    final persistedPaths = _rollStore.describeFramePaths(
      frameId,
      hasNegative: hasNegative,
      hasOriginalJpeg: hasOriginalJpeg,
      photoFormat: photoFormat,
    );
    if (!persistedPaths.jpegPath.startsWith(_memoryRollUriPrefix)) {
      _fileBackedCapturePaths[frameId] = persistedPaths;
    }
    for (final candidate in <String?>{
      tempNegativePath,
      tempDevelopedJpegPath,
      tempOriginalJpegPath,
    }) {
      if (_isTemporaryCaptureCachePath(candidate) &&
          candidate != persistedPaths.jpegPath &&
          candidate != persistedPaths.dngPath &&
          candidate != persistedPaths.originalJpegPath) {
        _recipeIo.deleteFileIfExists(candidate!);
      }
    }
  }

  void _persistDevelopedFileRoll({
    required String frameId,
    required CapturedFrameRecord record,
    required DevelopedFrameManifest manifest,
    required DevelopedCaptureFile developedFile,
    required String? negativePath,
    required String? originalJpegPath,
    required bool persistRollSession,
    required FilmRollSession updatedSession,
    String? pendingPhotoJobId,
  }) {
    if (_isFrameCancelledOrTrashed(frameId)) {
      if (pendingPhotoJobId != null) {
        unawaited(_discardPendingPhotoJob(pendingPhotoJobId, frameId: frameId));
      }
      _deleteTempCaptureFiles(<String?>[
        developedFile.outputJpegPath,
        negativePath,
        originalJpegPath,
      ]);
      return;
    }
    final probePaths = _rollStore.describeFramePaths(
      frameId,
      hasNegative: negativePath != null,
      hasOriginalJpeg: originalJpegPath != null,
      photoFormat: record.photoFormat,
    );
    final worker = _captureWorker;
    if (worker case final NativeRollFileCopier fileCopier
        when !_isNonFilesystemRollPath(probePaths.jpegPath)) {
      Future<bool> moveOrCopyToRoll({
        required String sourcePath,
        required String destinationPath,
      }) =>
          (_isTemporaryCaptureCachePath(sourcePath) ||
              _isPendingCapturePath(sourcePath))
          ? fileCopier.moveFileAtomically(
              sourcePath: sourcePath,
              destinationPath: destinationPath,
            )
          : fileCopier.copyFileAtomically(
              sourcePath: sourcePath,
              destinationPath: destinationPath,
            );

      Future<void> stageForEffectiveRecord(
        CapturedFrameRecord effectiveRecord,
      ) {
        final targetId = effectiveRecord.id;
        if (_isFrameCancelledOrTrashed(targetId)) {
          _deleteTempCaptureFiles(<String?>[
            developedFile.outputJpegPath,
            negativePath,
            originalJpegPath,
          ]);
          return pendingPhotoJobId != null
              ? _discardPendingPhotoJob(pendingPhotoJobId, frameId: targetId)
              : SynchronousFuture<void>(null);
        }
        final persistedPaths = _rollStore.describeFramePaths(
          targetId,
          hasNegative: negativePath != null,
          hasOriginalJpeg: originalJpegPath != null,
          photoFormat: effectiveRecord.photoFormat,
        );
        final Future<void> walCommit = pendingPhotoJobId != null
            ? _rollStore.markPendingPhotoCaptureCommitting(
                pendingPhotoJobId,
                targetId,
              )
            : SynchronousFuture<void>(null);
        return walCommit
            .then((_) {
              final stageJpeg = moveOrCopyToRoll(
                sourcePath: developedFile.outputJpegPath,
                destinationPath: persistedPaths.jpegPath,
              );
              final stageNeg =
                  (negativePath != null && persistedPaths.dngPath != null)
                  ? moveOrCopyToRoll(
                      sourcePath: negativePath,
                      destinationPath: persistedPaths.dngPath!,
                    )
                  : SynchronousFuture<bool>(false);
              final stageOrig =
                  (originalJpegPath != null &&
                      persistedPaths.originalJpegPath != null)
                  ? moveOrCopyToRoll(
                      sourcePath: originalJpegPath,
                      destinationPath: persistedPaths.originalJpegPath!,
                    )
                  : SynchronousFuture<bool>(false);
              return stageJpeg.then((copiedJpeg) {
                if (!copiedJpeg) {
                  throw StateError(
                    'Missing developed photo at ${developedFile.outputJpegPath}',
                  );
                }
                return stageNeg.then((copiedNegative) {
                  if (negativePath != null && !copiedNegative) {
                    throw StateError('Missing RAW negative at $negativePath');
                  }
                  return stageOrig.then((copiedOriginal) {
                    if (_cancelledOrTrashedFrameIds.contains(targetId)) {
                      _recipeIo.deleteFileIfExists(persistedPaths.jpegPath);
                      if (persistedPaths.dngPath != null) {
                        _recipeIo.deleteFileIfExists(persistedPaths.dngPath!);
                      }
                      if (persistedPaths.originalJpegPath != null) {
                        _recipeIo.deleteFileIfExists(
                          persistedPaths.originalJpegPath!,
                        );
                      }
                      return pendingPhotoJobId != null
                          ? _discardPendingPhotoJob(
                              pendingPhotoJobId,
                              frameId: targetId,
                            )
                          : SynchronousFuture<void>(null);
                    }
                    final finalizedSummary = DevelopedFrameSummary(
                      width: effectiveRecord.developed.width,
                      height: effectiveRecord.developed.height,
                      previewBmpBytes:
                          effectiveRecord.developed.previewBmpBytes,
                      ungradedBmpBytes:
                          effectiveRecord.developed.ungradedBmpBytes,
                      scopes: effectiveRecord.developed.scopes,
                      executionBackend:
                          effectiveRecord.developed.executionBackend,
                      processingTimeMs:
                          effectiveRecord.developed.processingTimeMs,
                      developedSizeBytes: _recipeIo.fileByteLength(
                        persistedPaths.jpegPath,
                      ),
                      negativeSizeBytes:
                          copiedNegative && persistedPaths.dngPath != null
                          ? _recipeIo.fileByteLength(persistedPaths.dngPath!)
                          : null,
                    );
                    final finalizedRecord = effectiveRecord.copyWith(
                      developed: finalizedSummary,
                    );
                    _replaceRollRecordIfPresent(finalizedRecord);
                    _fileBackedCapturePaths[targetId] = (
                      jpegPath: persistedPaths.jpegPath,
                      dngPath: copiedNegative ? persistedPaths.dngPath : null,
                      originalJpegPath: copiedOriginal
                          ? persistedPaths.originalJpegPath
                          : null,
                    );
                    final developedPhoto = DevelopedPhotoResult(
                      width: manifest.width,
                      height: manifest.height,
                      jpegBytes: Uint8List(0),
                      previewBmpBytes: developedFile.previewJpegBytes,
                      ungradedBmpBytes: developedFile.ungradedPreviewJpegBytes,
                      scopes: manifest.scopes,
                      executionBackend: manifest.executionBackend,
                      processingTimeMs: manifest.processingTimeMs,
                      dngBytes: null,
                    );
                    final persistFuture =
                        _persistCaptureNow(
                          finalizedRecord,
                          developedPhoto,
                          writeNegativeFile: false,
                          writeDevelopedJpegFile: false,
                          writeOriginalJpegFile: false,
                          hasExternalOriginalJpeg: copiedOriginal,
                          originalJpegBytes: null,
                          autoSaveToLibrary: true,
                          pendingPhotoJobId: pendingPhotoJobId,
                        ).then<void>((_) {
                          _cleanupTempCaptureCacheFiles(
                            frameId: targetId,
                            hasNegative: copiedNegative,
                            hasOriginalJpeg: copiedOriginal,
                            photoFormat: finalizedRecord.photoFormat,
                            tempNegativePath: negativePath,
                            tempDevelopedJpegPath: developedFile.outputJpegPath,
                            tempOriginalJpegPath: originalJpegPath,
                          );
                        });
                    if (persistRollSession) {
                      return persistFuture.then<void>(
                        (_) => _rollStore.persistRollSession(updatedSession),
                      );
                    }
                    return persistFuture;
                  });
                });
              });
            })
            .then<void>(
              (_) {},
              onError: (Object err, StackTrace st) {
                _reportPersistFailure(targetId, err, st);
              },
            );
      }

      final gate = _rollRestoreGate;
      if (gate != null) {
        final deferred = gate.then((_) {
          final shiftedId = _shiftedRecordIds.remove(record);
          final effectiveRecord = shiftedId != null
              ? record.copyWith(id: shiftedId)
              : record;
          final stageFuture = stageForEffectiveRecord(effectiveRecord);
          _trackInFlightCaptureFlush(effectiveRecord.id, stageFuture);
          return stageFuture;
        });
        _trackInFlightCaptureFlush(frameId, deferred);
        return;
      }
      final shiftedId = _shiftedRecordIds.remove(record);
      final effectiveRecord = shiftedId != null
          ? record.copyWith(id: shiftedId)
          : record;
      final flushFuture = stageForEffectiveRecord(effectiveRecord);
      _trackInFlightCaptureFlush(effectiveRecord.id, flushFuture);
      return;
    }

    final readJpegFuture = _recipeIo.tryReadBinaryFileAsync(
      developedFile.outputJpegPath,
    );
    final readNegativeFuture = _tryReadOptionalBinaryFile(negativePath);
    final readOriginalFuture = _tryReadOptionalBinaryFile(originalJpegPath);

    final flushFuture = readJpegFuture.then(
      (jpegBytes) => readNegativeFuture.then(
        (negativeBytes) => readOriginalFuture.then((originalJpegBytes) {
          if (_isFrameCancelledOrTrashed(frameId)) {
            _deleteTempCaptureFiles(<String?>[
              developedFile.outputJpegPath,
              negativePath,
              originalJpegPath,
            ]);
            return pendingPhotoJobId != null
                ? _discardPendingPhotoJob(pendingPhotoJobId, frameId: frameId)
                : SynchronousFuture<void>(null);
          }
          final developedPhoto = DevelopedPhotoResult(
            width: manifest.width,
            height: manifest.height,
            jpegBytes: jpegBytes ?? Uint8List(0),
            previewBmpBytes: developedFile.previewJpegBytes,
            ungradedBmpBytes: developedFile.ungradedPreviewJpegBytes,
            scopes: manifest.scopes,
            executionBackend: manifest.executionBackend,
            processingTimeMs: manifest.processingTimeMs,
            dngBytes: negativeBytes,
          );
          final persistCaptureFuture =
              _persistCapture(
                record,
                developedPhoto,
                originalJpegBytes: originalJpegBytes,
                pendingPhotoJobId: pendingPhotoJobId,
              ).then<void>((_) {
                _cleanupTempCaptureCacheFiles(
                  frameId: frameId,
                  hasNegative:
                      negativeBytes != null && negativeBytes.isNotEmpty,
                  hasOriginalJpeg:
                      originalJpegBytes != null && originalJpegBytes.isNotEmpty,
                  photoFormat: record.photoFormat,
                  tempNegativePath: negativePath,
                  tempDevelopedJpegPath: developedFile.outputJpegPath,
                  tempOriginalJpegPath: originalJpegPath,
                );
              });
          if (persistRollSession) {
            return persistCaptureFuture.then<void>(
              (_) => _rollStore.persistRollSession(updatedSession),
            );
          }
          return persistCaptureFuture;
        }),
      ),
    );

    _trackInFlightCaptureFlush(frameId, flushFuture);
  }

  CapturedFrameRecord _buildDevelopedFrameRecord({
    required String frameId,
    required CaptureMode mode,
    required FilmStockPreset stockPreset,
    required FilmRecipe recipe,
    required FilmRecipe baseRecipe,
    required DevelopedCaptureFile developedFile,
    required String? negativePath,
    required HardwareCameraCaptureTier captureTier,
    required CaptureOrientation captureOrientation,
    required _SnapshottedOptics snapshottedOptics,
    _ShutterInstant? shutterInstant,
    PhotoFileFormat? photoFormatOverride,
    required String? fallbackReason,
    String? cameraMake,
    String? cameraModel,
    required int? rollNumber,
    required int rollFrameNumber,
    PendingPhotoCaptureEntry? pendingMetadata,
  }) {
    final manifest = developedFile.manifest;
    final effectiveShutter = _resolveShutterInstantForFrame(
      frameId,
      shutterInstant,
    );
    final capturedAt = effectiveShutter.instant.toUtc();
    final exportBasename = FmcMediaNaming.nextUniqueBasenameFromTimestamp(
      effectiveShutter.timestamp,
      _allExistingExportBasenames(),
    );
    final effectiveFormat =
        photoFormatOverride ?? _currentState.photoFileFormat;
    return CapturedFrameRecord(
      id: frameId,
      timestampIso:
          '${captureTier.code}${StringConstants.readoutSeparator}'
          '${mode.code}${StringConstants.readoutSeparator}'
          '${stockPreset.code}${StringConstants.readoutSeparator}'
          '${StringConstants.isoPrefix}${recipe.iso}',
      captureMode: mode,
      stockPreset: stockPreset,
      recipeSnapshot: recipe,
      baseRecipeSnapshot: baseRecipe,
      developed: DevelopedFrameSummary(
        width: manifest.width,
        height: manifest.height,
        previewBmpBytes: developedFile.previewJpegBytes,
        ungradedBmpBytes: developedFile.ungradedPreviewJpegBytes,
        scopes: manifest.scopes,
        executionBackend: manifest.executionBackend,
        processingTimeMs: manifest.processingTimeMs,
        developedSizeBytes: _recipeIo.fileByteLength(
          developedFile.outputJpegPath,
        ),
        negativeSizeBytes: negativePath != null
            ? _recipeIo.fileByteLength(negativePath)
            : null,
      ),
      shutterSpeedS:
          pendingMetadata?.shutterSpeedS ?? _currentState.shutterSpeedS,
      focusDistanceM:
          pendingMetadata?.focusDistanceM ?? _currentState.focusDistanceM,
      lensFocalMm: snapshottedOptics.focalMm,
      hasCalibratedFocalLength:
          pendingMetadata?.hasCalibratedFocalLength ??
          _currentState.hasCalibratedFocalLength,
      lensApertureF: snapshottedOptics.apertureF,
      cropFactor: snapshottedOptics.cropFactor,
      capturedAt: capturedAt,
      utcOffsetMinutes: effectiveShutter.timestamp.utcOffsetMinutes,
      cameraMake:
          FilmicStudioControllerRollX._nonEmptyCameraIdentity(cameraMake) ??
          FilmicStudioControllerRollX._nonEmptyCameraIdentity(
            manifest.rawMetadata?.make,
          ),
      cameraModel:
          FilmicStudioControllerRollX._nonEmptyCameraIdentity(cameraModel) ??
          FilmicStudioControllerRollX._nonEmptyCameraIdentity(
            manifest.rawMetadata?.model,
          ),
      rawMetadata: manifest.rawMetadata,
      captureTier: captureTier,
      fallbackReason: fallbackReason,
      captureOrientation: captureOrientation,
      rollNumber: rollNumber,
      rollFrameNumber: rollFrameNumber,
      pushPullStop:
          pendingMetadata?.pushPullStop ?? _currentState.activePushPullStop,
      gps: manifest.gps ?? pendingMetadata?.finishing.gps,
      exportBasename: exportBasename,
      hasUnsavedEdits: kIsWeb,
      photoFormat: effectiveFormat,
      savedCubeLutId: pendingMetadata != null
          ? pendingMetadata.savedCubeLutId
          : _currentState.activeSavedCubeLutId,
      customLutMixStrength: pendingMetadata != null
          ? pendingMetadata.customLutMixStrength
          : ((_currentState.activeSavedCubeLutId != null ||
                    _currentState.customLutSummary != null)
                ? _currentState.proStudioPrefs.customLutMixStrength
                : null),
    );
  }
}
