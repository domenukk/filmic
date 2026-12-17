part of 'filmic_controller.dart';

/// Post-restore automatic FIFO crash recovery for durable pending photo capture
/// journal entries (both native file-backed and Web/in-memory blob-backed) in
/// [FilmicStudioController].
extension FilmicStudioControllerPendingCapturesResumeX
    on FilmicStudioController {
  ({List<String> inputPaths, bool mergeInputs}) _resolvePendingFileSources(
    PendingPhotoCaptureEntry entry,
  ) {
    for (final format in PhotoFileFormat.values) {
      final staleDeveloped = _rollStore.describePendingCaptureKey(
        PendingPhotoCaptureIndexCodec.developedOutputBlobKey(
          entry.jobId,
          format,
        ),
      );
      _recipeIo.deleteFileIfExists(staleDeveloped);
    }
    final mergedPath = _rollStore.describePendingCaptureKey(
      PendingPhotoCaptureIndexCodec.mergedDngBlobKey(entry.jobId),
    );
    final stagedPaths = <String>[
      for (final key in entry.inputBlobKeys)
        _rollStore.describePendingCaptureKey(key),
    ];
    final allInputsIntact = stagedPaths.isNotEmpty &&
        stagedPaths.every((p) => _recipeIo.fileByteLength(p) > 0);
    if (allInputsIntact) {
      if (entry.mergeInputs) {
        _recipeIo.deleteFileIfExists(mergedPath);
      }
      return (inputPaths: stagedPaths, mergeInputs: entry.mergeInputs);
    }
    if (entry.mergeInputs && _recipeIo.fileByteLength(mergedPath) > 0) {
      return (inputPaths: <String>[mergedPath], mergeInputs: false);
    }
    final commitId = entry.committingFrameId;
    if (commitId != null) {
      final isJpegTier =
          entry.captureTier == HardwareCameraCaptureTier.hardwareJpegFallback;
      final committedPaths = _rollStore.describeFramePaths(
        commitId,
        hasNegative: !isJpegTier,
        hasOriginalJpeg: isJpegTier,
        photoFormat: entry.photoFormat,
      );
      if (!isJpegTier &&
          committedPaths.dngPath != null &&
          _recipeIo.fileByteLength(committedPaths.dngPath!) > 0) {
        return (
          inputPaths: <String>[committedPaths.dngPath!],
          mergeInputs: false,
        );
      }
      if (isJpegTier &&
          committedPaths.originalJpegPath != null &&
          _recipeIo.fileByteLength(committedPaths.originalJpegPath!) > 0) {
        return (
          inputPaths: <String>[committedPaths.originalJpegPath!],
          mergeInputs: false,
        );
      }
    }
    return (inputPaths: const <String>[], mergeInputs: false);
  }

  bool _isRecoveryFrameIdOccupied(
    FilmicStudioState cur,
    String candidateId,
  ) =>
      cur.capturedRoll.any((r) => r.id == candidateId) ||
      cur.trashedRoll.any((r) => r.id == candidateId) ||
      cur.damagedRollEntries.any((d) => d.id == candidateId) ||
      cur.capturedVideoClips.any((v) => v.id == candidateId) ||
      cur.trashedVideoClips.any((v) => v.id == candidateId);

  Future<({int frameNumber, String frameId})?>
      _resolveCollisionFreeRecoveryFrameId({
    required Object session,
    required PendingPhotoCaptureEntry entry,
  }) async {
    final cur = _currentStateOrNull;
    if (!identical(_session, session) ||
        _captureQueue.isDisposed ||
        cur == null) {
      return null;
    }
    final desiredId = entry.committingFrameId ?? entry.frameId;
    final desiredNum = parseRollFrameNumber(desiredId);
    var idTaken = _isRecoveryFrameIdOccupied(cur, desiredId);
    if (!idTaken && entry.committingFrameId == null) {
      final hasFolder = await _rollStore.hasFrameFolder(desiredId);
      final afterAwait = _currentStateOrNull;
      if (!identical(_session, session) ||
          _captureQueue.isDisposed ||
          afterAwait == null) {
        return null;
      }
      idTaken = hasFolder || _isRecoveryFrameIdOccupied(afterAwait, desiredId);
    }
    if (!idTaken && desiredNum != null && desiredNum > 0) {
      if (_captureCounter <= desiredNum) {
        _captureCounter = desiredNum + 1;
      }
      return (frameNumber: desiredNum, frameId: formatRollFrameId(desiredNum));
    }
    while (true) {
      final allocated = _allocateProvisionalFrameNumber();
      final allocatedId = formatRollFrameId(allocated);
      final liveBefore = _currentStateOrNull;
      if (!identical(_session, session) ||
          _captureQueue.isDisposed ||
          liveBefore == null) {
        return null;
      }
      if (_isRecoveryFrameIdOccupied(liveBefore, allocatedId)) {
        continue;
      }
      final hasFolder = await _rollStore.hasFrameFolder(allocatedId);
      final liveAfter = _currentStateOrNull;
      if (!identical(_session, session) ||
          _captureQueue.isDisposed ||
          liveAfter == null) {
        return null;
      }
      if (!hasFolder && !_isRecoveryFrameIdOccupied(liveAfter, allocatedId)) {
        return (frameNumber: allocated, frameId: allocatedId);
      }
    }
  }

  Future<T> _runWithScopedPendingCubeLut<T>({
    required Object session,
    required PendingPhotoCaptureEntry entry,
    required Future<T> Function() action,
  }) async {
    final needsLutOverride =
        entry.savedCubeLutId != null || _engineHasActiveCustomLut;
    if (!needsLutOverride) {
      return action();
    }
    final priorCameraLut = _snapshotActiveCustomLut();
    final targetLut = entry.savedCubeLutId != null
        ? _resolveSavedCubeLutSnapshot(
            savedCubeLutId: entry.savedCubeLutId,
            customLutMixStrength: entry.customLutMixStrength,
          )
        : CustomLutSessionSnapshot(
            mixStrength: priorCameraLut.mixStrength,
          );
    final expectedLutEpoch = ++_lutRestoreEpoch;
    _applyEngineCustomLutSnapshot(
      targetLut,
      context: 'resumePendingCapture:${entry.jobId}',
      invalidatePendingRestore: false,
    );
    try {
      return await action();
    } finally {
      if (identical(_session, session) &&
          _lutRestoreEpoch == expectedLutEpoch &&
          _currentStateOrNull != null &&
          !_currentState.filmLabGradesSelectedPhoto) {
        _applyEngineCustomLutSnapshot(
          priorCameraLut,
          context: 'restoreAfterPendingCapture:${entry.jobId}',
          invalidatePendingRestore: false,
        );
      }
    }
  }

  String _buildRecoveredFileSummary(
    PendingPhotoCaptureEntry entry,
    DevelopedCaptureFile developedFile,
  ) =>
      switch (entry.captureTier) {
        HardwareCameraCaptureTier.hardwareRaw16Dng =>
          FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
            entry.autoLoadedRollNumber,
            'Developed 16-bit Hardware RAW DNG '
            '(${entry.cameraMake} ${entry.cameraModel}, '
            '${developedFile.manifest.rawMetadata?.cfaPattern ?? "RAW"}) in '
            '${developedFile.manifest.processingTimeMs.toStringAsFixed(1)} ms',
          ),
        HardwareCameraCaptureTier.hardwareBayerBurst16 =>
          FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
            entry.autoLoadedRollNumber,
            'Stacked & merged ${entry.inputBlobKeys.length}× 16-bit Hardware '
            'RAW DNG (${entry.cameraMake} ${entry.cameraModel}) in '
            '${developedFile.manifest.processingTimeMs.toStringAsFixed(1)} ms',
          ),
        HardwareCameraCaptureTier.hardwareJpegFallback =>
          FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
            entry.autoLoadedRollNumber,
            'Developed Hardware ${entry.photoFormat.code} '
            '(${entry.cameraMake} ${entry.cameraModel}, '
            '${developedFile.manifest.width}x${developedFile.manifest.height}) '
            'in ${developedFile.manifest.processingTimeMs.toStringAsFixed(1)} ms',
          ),
      };

  /// Automatically resumes all journaled pending photo captures in FIFO order
  /// after roll restore completes, deduplicating post-commit entries, finishing
  /// interrupted system-library auto-saves, and guarding against crash loops.
  Future<void> resumePendingPhotoCaptures(
    Object session,
    List<PendingPhotoCaptureEntry> entries,
  ) async {
    final resumedFutures = <Future<void>>[];
    for (final entry in entries) {
      if (!identical(_session, session) || _captureQueue.isDisposed) {
        return;
      }
      if (_activePendingPhotoJobIds.contains(entry.jobId)) {
        continue;
      }
      final commitId = entry.committingFrameId;
      if (commitId != null) {
        final cur = _currentState;
        if (cur.trashedRoll.any((r) => r.id == commitId)) {
          await _rollStore.removePendingPhotoCapture(
            entry.jobId,
            deleteFiles: true,
          );
          continue;
        }
        final existing = cur.capturedRoll
            .where((r) => r.id == commitId && !r.isDeveloping)
            .firstOrNull;
        if (existing != null) {
          final needsAutoSave = (existing.savedJpegLibraryUri == null ||
                  existing.savedJpegLibraryUri!.isEmpty) &&
              !existing.isImported &&
              !cur.filmRollSession.arePreviewsHidden;
          if (needsAutoSave) {
            await _autoSaveRecordToSystemLibrary(existing);
          }
          if (!identical(_session, session) || _captureQueue.isDisposed) {
            return;
          }
          await _rollStore.removePendingPhotoCapture(
            entry.jobId,
            deleteFiles: true,
          );
          continue;
        }
      }
      if (entry.recoveryAttempts >=
          StorageConstants.maxPendingCaptureRecoveryAttempts) {
        _surfacePendingCaptureDamagedEntry(entry);
        continue;
      }
      await _enqueueResumedPendingPhotoEntry(
        session: session,
        entry: entry,
        resumedFutures: resumedFutures,
      );
    }
    if (resumedFutures.isNotEmpty) {
      await Future.wait<void>(resumedFutures);
    }
  }

  Future<void> _enqueueResumedPendingPhotoEntry({
    required Object session,
    required PendingPhotoCaptureEntry entry,
    required List<Future<void>> resumedFutures,
  }) async {
    late final FilmRecipe effectiveRecipe;
    late final FilmRecipe baseRecipe;
    try {
      effectiveRecipe = _bridge.sanitize(
        _bridge.fromJson(entry.effectiveRecipeJson),
      );
      baseRecipe = _bridge.sanitize(
        _bridge.fromJson(entry.baseRecipeJson),
      );
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: pending capture ${entry.jobId} recipe decode '
        'failed ($err); surfacing damaged entry',
      );
      _surfacePendingCaptureDamagedEntry(entry);
      return;
    }

    final stockPreset = _currentState.filmStockCatalog
            .where((p) => p.id == entry.stockId)
            .firstOrNull ??
        _bridge.presetForStock(entry.stockId);
    final capturedUtc = DateTime.fromMillisecondsSinceEpoch(
      entry.capturedAtEpochMs,
      isUtc: true,
    );
    final _ShutterInstant shutterInstant = (
      instant: capturedUtc,
      timestamp: FmcMediaNaming.captureTimestampFrom(
        capturedUtc,
        utcOffsetMinutes: entry.utcOffsetMinutes,
      ),
    );
    final _SnapshottedOptics snapshottedOptics = (
      focalMm: entry.lensFocalMm,
      apertureF: entry.lensApertureF,
      cropFactor: entry.cropFactor,
    );

    switch (entry.storageKind) {
      case PendingCaptureStorageKind.rollFile:
        final resolvedSources = _resolvePendingFileSources(entry);
        if (resolvedSources.inputPaths.isEmpty) {
          debugPrint(
            'FilmicStudioController: removing orphan pending file capture '
            '${entry.jobId} (no valid source files found)',
          );
          await _rollStore.removePendingPhotoCapture(
            entry.jobId,
            deleteFiles: true,
          );
          return;
        }
        final resolvedFrame = await _resolveCollisionFreeRecoveryFrameId(
          session: session,
          entry: entry,
        );
        if (resolvedFrame == null) {
          return;
        }
        resumedFutures.add(
          _enqueueResumedFilePendingCapture(
            session: session,
            entry: entry,
            resolvedFrame: resolvedFrame,
            inputPaths: resolvedSources.inputPaths,
            mergeInputs: resolvedSources.mergeInputs,
            effectiveRecipe: effectiveRecipe,
            baseRecipe: baseRecipe,
            stockPreset: stockPreset,
            shutterInstant: shutterInstant,
            snapshottedOptics: snapshottedOptics,
          ),
        );
      case PendingCaptureStorageKind.rollBlob:
        final blobs = <Uint8List>[];
        for (final key in entry.inputBlobKeys) {
          final bytes = await _rollStore.readPendingCaptureBlob(key);
          if (bytes == null || bytes.isEmpty) {
            debugPrint(
              'FilmicStudioController: removing orphan pending blob capture '
              '${entry.jobId} (missing $key)',
            );
            await _rollStore.removePendingPhotoCapture(
              entry.jobId,
              deleteFiles: true,
            );
            return;
          }
          blobs.add(bytes);
        }
        final resolvedFrame = await _resolveCollisionFreeRecoveryFrameId(
          session: session,
          entry: entry,
        );
        if (resolvedFrame == null) {
          return;
        }
        resumedFutures.add(
          _enqueueResumedBlobPendingCapture(
            session: session,
            entry: entry,
            resolvedFrame: resolvedFrame,
            blobs: blobs,
            effectiveRecipe: effectiveRecipe,
            baseRecipe: baseRecipe,
            stockPreset: stockPreset,
            shutterInstant: shutterInstant,
            snapshottedOptics: snapshottedOptics,
          ),
        );
    }
  }

  void _prepareProvisionalResumedCapture({
    required PendingPhotoCaptureEntry entry,
    required ({int frameNumber, String frameId}) resolvedFrame,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required FilmStockPreset stockPreset,
    required _ShutterInstant shutterInstant,
    required _SnapshottedOptics snapshottedOptics,
  }) {
    _reservedRollExposures[resolvedFrame.frameNumber] =
        _RollExposureReservation(
      rollNumber: entry.rollNumber,
      rollFrameNumber: entry.rollFrameNumber ?? resolvedFrame.frameNumber,
      didAdvanceActiveRoll: entry.rollExposureAlreadyReserved,
    );
    _activePendingPhotoJobIds.add(entry.jobId);
    _pendingPhotoJobIdByFrameId[resolvedFrame.frameId] = entry.jobId;
    _insertProvisionalQueuedCaptureRecord(
      frameNumber: resolvedFrame.frameNumber,
      frameId: resolvedFrame.frameId,
      mode: entry.recordedMode,
      stockPreset: stockPreset,
      recipe: effectiveRecipe,
      baseRecipe: baseRecipe,
      captureTier: entry.captureTier,
      captureOrientation: entry.captureOrientation,
      snapshottedOptics: snapshottedOptics,
      shutterInstant: shutterInstant,
      fallbackReason: entry.fallbackReason,
      cameraMake: entry.cameraMake,
      cameraModel: entry.cameraModel,
      gpsOverride: entry.finishing.gps,
      pendingMetadata: entry,
      stageDescriptionOverride: 'Resuming ${resolvedFrame.frameId}…',
    );
  }

  void _handleResumedPendingRecoveryError({
    required Object session,
    required PendingPhotoCaptureEntry entry,
    required int frameNumber,
    required String frameId,
    required int latestAttempts,
    required Object err,
  }) {
    debugPrint(
      'FilmicStudioController: pending recovery failed for '
      '${entry.jobId} ($frameId): $err',
    );
    if (!identical(_session, session) || _captureQueue.isDisposed) {
      return;
    }
    _reservedRollExposures.remove(frameNumber);
    _untrackPendingPhotoJob(entry.jobId, frameId: frameId);
    _removeProvisionalCaptureOnErrorOrCancel(frameId);
    if (latestAttempts >= StorageConstants.maxPendingCaptureRecoveryAttempts) {
      _surfacePendingCaptureDamagedEntry(
        entry.copyWith(recoveryAttempts: latestAttempts),
      );
    }
  }

  Future<void> _enqueueResumedFilePendingCapture({
    required Object session,
    required PendingPhotoCaptureEntry entry,
    required ({int frameNumber, String frameId}) resolvedFrame,
    required List<String> inputPaths,
    required bool mergeInputs,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required FilmStockPreset stockPreset,
    required _ShutterInstant shutterInstant,
    required _SnapshottedOptics snapshottedOptics,
  }) {
    final (:frameNumber, :frameId) = resolvedFrame;
    _prepareProvisionalResumedCapture(
      entry: entry,
      resolvedFrame: resolvedFrame,
      effectiveRecipe: effectiveRecipe,
      baseRecipe: baseRecipe,
      stockPreset: stockPreset,
      shutterInstant: shutterInstant,
      snapshottedOptics: snapshottedOptics,
    );
    final outputPhotoPath = _rollStore.describePendingCaptureKey(
      PendingPhotoCaptureIndexCodec.developedOutputBlobKey(
        entry.jobId,
        entry.photoFormat,
      ),
    );
    final outputDngPath = mergeInputs
        ? _rollStore.describePendingCaptureKey(
            PendingPhotoCaptureIndexCodec.mergedDngBlobKey(entry.jobId),
          )
        : null;
    final isJpegTier =
        entry.captureTier == HardwareCameraCaptureTier.hardwareJpegFallback;
    final negativePath =
        isJpegTier ? null : (outputDngPath ?? inputPaths.first);
    final originalJpegPath = isJpegTier ? inputPaths.first : null;
    var latestAttempts = entry.recoveryAttempts;

    final ticket = _captureQueue.enqueueCaptureDevelopment(
      job: CaptureDevelopmentJob(
        frameId: frameId,
        inputPath: inputPaths.first,
        outputJpegPath: outputPhotoPath,
        additionalInputPaths: <String>[
          ...inputPaths.skip(1),
          if (outputDngPath != null) outputDngPath,
        ],
        recipe: effectiveRecipe,
        finishing: entry.finishing,
      ),
      developTask: () async {
        if (!identical(_session, session) ||
            _captureQueue.isDisposed ||
            _isFrameCancelledOrTrashed(frameId)) {
          return null;
        }
        latestAttempts =
            await _rollStore.incrementPendingPhotoCaptureAttempts(entry.jobId);
        if (!identical(_session, session) ||
            _captureQueue.isDisposed ||
            _isFrameCancelledOrTrashed(frameId)) {
          return null;
        }
        _recipeIo.ensureParentDirectoryExists(outputPhotoPath);
        return _runWithScopedPendingCubeLut<DevelopedCaptureFile>(
          session: session,
          entry: entry,
          action: () => mergeInputs
              ? _mergeAndDevelopBurstDelivered(
                  inputPaths: inputPaths,
                  outputPhotoPath: outputPhotoPath,
                  outputDngPath: outputDngPath,
                  recipe: effectiveRecipe,
                  stockId: entry.stockId,
                  finishing: entry.finishing,
                  format: entry.photoFormat,
                  quality: entry.photoQuality,
                  captureTimestamp: shutterInstant.timestamp,
                )
              : _developCaptureFileDelivered(
                  inputPath: inputPaths.first,
                  outputPhotoPath: outputPhotoPath,
                  recipe: effectiveRecipe,
                  stockId: entry.stockId,
                  finishing: entry.finishing,
                  format: entry.photoFormat,
                  quality: entry.photoQuality,
                  captureTimestamp: shutterInstant.timestamp,
                ),
        );
      },
    );

    final recoveryCompleter = Completer<void>();
    _trackInFlightCaptureFlush(frameId, recoveryCompleter.future);

    Future<void> run() async {
      try {
        final completedTicket = await ticket.whenCompleted;
        if (!identical(_session, session) || _captureQueue.isDisposed) {
          return;
        }
        if (_isFrameCancelledOrTrashed(frameId) ||
            completedTicket.state is QueuedCancelled) {
          await _discardPendingPhotoJob(entry.jobId, frameId: frameId);
          _removeProvisionalCaptureOnErrorOrCancel(
            frameId,
            frameNumber: frameNumber,
          );
          return;
        }
        final developedFile = _unwrapCompletedQueuedFileOrNullIfCancelled(
          completedTicket,
          frameId,
        );
        if (developedFile == null) {
          await _discardPendingPhotoJob(entry.jobId, frameId: frameId);
          _removeProvisionalCaptureOnErrorOrCancel(
            frameId,
            frameNumber: frameNumber,
          );
          return;
        }
        final (matchedRecipe, matchedBaseRecipe) = _applyExposureMatchToRecipes(
          matchEv: developedFile.exposureMatchEv,
          contrastMatchDelta: developedFile.contrastMatchDelta,
          effectiveRecipe: effectiveRecipe,
          baseRecipe: baseRecipe,
        );
        _recordDevelopedFileCapture(
          mode: entry.recordedMode,
          stockPreset: stockPreset,
          recipe: matchedRecipe,
          baseRecipe: matchedBaseRecipe,
          developedFile: developedFile,
          negativePath: negativePath,
          originalJpegPath: originalJpegPath,
          captureTier: entry.captureTier,
          captureOrientation: entry.captureOrientation,
          snapshottedOptics: snapshottedOptics,
          shutterInstant: shutterInstant,
          photoFormatOverride: entry.photoFormat,
          preallocatedFrameNumber: frameNumber,
          fallbackReason: entry.fallbackReason,
          cameraMake: entry.cameraMake,
          cameraModel: entry.cameraModel,
          summary: _buildRecoveredFileSummary(entry, developedFile),
          pendingPhotoJobId: entry.jobId,
          pendingMetadata: entry,
        );
        final persistFuture = _inFlightCaptureFlushes[frameId];
        if (persistFuture != null &&
            !identical(persistFuture, recoveryCompleter.future)) {
          await persistFuture;
        }
      } on Object catch (err) {
        _handleResumedPendingRecoveryError(
          session: session,
          entry: entry,
          frameNumber: frameNumber,
          frameId: frameId,
          latestAttempts: latestAttempts,
          err: err,
        );
      } finally {
        if (!recoveryCompleter.isCompleted) {
          recoveryCompleter.complete();
        }
      }
    }

    unawaited(run());
    return recoveryCompleter.future;
  }

  Future<void> _enqueueResumedBlobPendingCapture({
    required Object session,
    required PendingPhotoCaptureEntry entry,
    required ({int frameNumber, String frameId}) resolvedFrame,
    required List<Uint8List> blobs,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required FilmStockPreset stockPreset,
    required _ShutterInstant shutterInstant,
    required _SnapshottedOptics snapshottedOptics,
  }) {
    final (:frameNumber, :frameId) = resolvedFrame;
    _prepareProvisionalResumedCapture(
      entry: entry,
      resolvedFrame: resolvedFrame,
      effectiveRecipe: effectiveRecipe,
      baseRecipe: baseRecipe,
      stockPreset: stockPreset,
      shutterInstant: shutterInstant,
      snapshottedOptics: snapshottedOptics,
    );
    var latestAttempts = entry.recoveryAttempts;

    Future<({DevelopedPhotoResult developed, RawMetadataInfo? metadata})>
        developBlobTask() async {
      latestAttempts =
          await _rollStore.incrementPendingPhotoCaptureAttempts(entry.jobId);
      return _runWithScopedPendingCubeLut<
          ({DevelopedPhotoResult developed, RawMetadataInfo? metadata})>(
        session: session,
        entry: entry,
        action: () async {
          switch (entry.captureTier) {
            case HardwareCameraCaptureTier.hardwareRaw16Dng:
              if (entry.mergeInputs && blobs.length >= 2) {
                final frames = List<Uint8List>.of(blobs);
                if (!entry.isInMemoryTiff) {
                  final converted =
                      await _captureWorker.developInMemoryRawOrDngCropped(
                    bytes: frames.last,
                    isTiff: false,
                    sensorWidth: entry.sensorWidth,
                    sensorHeight: entry.sensorHeight,
                    deviceMake: entry.cameraMake,
                    deviceModel: entry.cameraModel,
                    recipe: effectiveRecipe,
                    stockId: entry.stockId,
                    cropFactor: entry.cropFactor,
                    includeDng: true,
                    format: entry.photoFormat.toRust,
                    quality: entry.photoQuality,
                  );
                  if (converted.developed.dngBytes != null &&
                      converted.developed.dngBytes!.isNotEmpty) {
                    frames[frames.length - 1] = converted.developed.dngBytes!;
                  }
                }
                final merged = await _captureWorker.mergeAndDevelopBurstFrames(
                  frames: frames,
                  width: entry.sensorWidth,
                  height: entry.sensorHeight,
                  recipe: effectiveRecipe,
                  stockId: entry.stockId,
                  cropFactor: entry.cropFactor,
                  format: entry.photoFormat.toRust,
                  quality: entry.photoQuality,
                );
                return (
                  developed: merged.developed,
                  metadata: merged.metadata,
                );
              }
              final single =
                  await _captureWorker.developInMemoryRawOrDngCropped(
                bytes: blobs.first,
                isTiff: entry.isInMemoryTiff,
                sensorWidth: entry.sensorWidth,
                sensorHeight: entry.sensorHeight,
                deviceMake: entry.cameraMake,
                deviceModel: entry.cameraModel,
                recipe: effectiveRecipe,
                stockId: entry.stockId,
                cropFactor: entry.cropFactor,
                includeDng: entry.mode == CaptureMode.singleRawDng ||
                    entry.mode == CaptureMode.photo ||
                    entry.mode == CaptureMode.multiExposure2x,
                format: entry.photoFormat.toRust,
                quality: entry.photoQuality,
              );
              return (
                developed: single.developed,
                metadata: single.metadata,
              );
            case HardwareCameraCaptureTier.hardwareBayerBurst16:
              final merged = await _captureWorker.mergeAndDevelopBurstFrames(
                frames: blobs,
                width: entry.sensorWidth,
                height: entry.sensorHeight,
                recipe: effectiveRecipe,
                stockId: entry.stockId,
                cropFactor: entry.cropFactor,
                format: entry.photoFormat.toRust,
                quality: entry.photoQuality,
              );
              return (developed: merged.developed, metadata: merged.metadata);
            case HardwareCameraCaptureTier.hardwareJpegFallback:
              final developed = (entry.mergeInputs && blobs.length >= 2)
                  ? _bridge.compositeAndDevelop(
                      frames: blobs,
                      blendMode: entry.multiExposureBlendMode ??
                          MultiExposureBlendMode.additive,
                      autoEv: entry.multiExposureAutoEv,
                      recipe: effectiveRecipe,
                      stockId: entry.stockId,
                      format: entry.photoFormat.toRust,
                      quality: entry.photoQuality,
                    )
                  : await _captureWorker.developEncodedPhotoCropped(
                      encodedBytes: blobs.first,
                      recipe: effectiveRecipe,
                      stockId: entry.stockId,
                      jpegQuality: entry.photoQuality,
                      cropFactor: entry.cropFactor,
                      format: entry.photoFormat.toRust,
                    );
              return (developed: developed, metadata: null);
          }
        },
      );
    }

    final recoveryCompleter = Completer<void>();
    _trackInFlightCaptureFlush(frameId, recoveryCompleter.future);

    Future<void> run() async {
      try {
        final resolved = await _captureQueue.enqueueCustomTask<
            ({DevelopedPhotoResult developed, RawMetadataInfo? metadata})>(
          frameId: frameId,
          task: developBlobTask,
        );
        if (!identical(_session, session) || _captureQueue.isDisposed) {
          return;
        }
        if (resolved == null || _isFrameCancelledOrTrashed(frameId)) {
          await _discardPendingPhotoJob(entry.jobId, frameId: frameId);
          _removeProvisionalCaptureOnErrorOrCancel(
            frameId,
            frameNumber: frameNumber,
          );
          return;
        }
        final summary = switch (entry.captureTier) {
          HardwareCameraCaptureTier.hardwareRaw16Dng =>
            FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
              entry.autoLoadedRollNumber,
              'Developed 16-bit Hardware RAW DNG '
              '(${entry.cameraMake} ${entry.cameraModel}, '
              '${resolved.metadata?.cfaPattern ?? "RAW"}) in '
              '${resolved.developed.processingTimeMs.toStringAsFixed(1)} ms',
            ),
          HardwareCameraCaptureTier.hardwareBayerBurst16 =>
            FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
              entry.autoLoadedRollNumber,
              'Stacked & merged ${blobs.length}× 16-bit Hardware RAW '
              '(${entry.cameraMake} ${entry.cameraModel}) in '
              '${resolved.developed.processingTimeMs.toStringAsFixed(1)} ms',
            ),
          HardwareCameraCaptureTier.hardwareJpegFallback =>
            FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
              entry.autoLoadedRollNumber,
              'Developed Hardware ${entry.photoFormat.code} '
              '(${entry.cameraMake} ${entry.cameraModel}, '
              '${resolved.developed.width}x${resolved.developed.height}) in '
              '${resolved.developed.processingTimeMs.toStringAsFixed(1)} ms',
            ),
        };
        await _recordCapture(
          mode: entry.recordedMode,
          stockPreset: stockPreset,
          recipe: effectiveRecipe,
          baseRecipe: baseRecipe,
          shutterInstant: shutterInstant,
          photoFormatOverride: entry.photoFormat,
          preallocatedFrameNumber: frameNumber,
          developed: resolved.developed,
          rawMetadata: resolved.metadata,
          cameraMake: entry.cameraMake,
          cameraModel: entry.cameraModel,
          captureTier: entry.captureTier,
          captureOrientation: entry.captureOrientation,
          cropFactor: entry.cropFactor,
          lensFocalMm: entry.lensFocalMm,
          lensApertureF: entry.lensApertureF,
          fallbackReason: entry.fallbackReason,
          originalJpegBytes: entry.captureTier ==
                  HardwareCameraCaptureTier.hardwareJpegFallback
              ? blobs.last
              : null,
          summary: summary,
          pendingPhotoJobId: entry.jobId,
          pendingMetadata: entry,
        );
      } on Object catch (err) {
        _handleResumedPendingRecoveryError(
          session: session,
          entry: entry,
          frameNumber: frameNumber,
          frameId: frameId,
          latestAttempts: latestAttempts,
          err: err,
        );
      } finally {
        if (!recoveryCompleter.isCompleted) {
          recoveryCompleter.complete();
        }
      }
    }

    unawaited(run());
    return recoveryCompleter.future;
  }
}
