part of 'filmic_controller.dart';

/// Non-blocking FIFO file-development queue commit/rollback, 16-bit Bayer burst
/// merge tier, and hardware JPEG/WebP fallback tier for [FilmicStudioController].
/// Ephemeral Pass 1 encoded image bytes for in-memory/Web 2× double-exposure captures.
final Expando<Uint8List> _pendingInMemoryMultiExpPass1 = Expando<Uint8List>(
  'pendingInMemoryMultiExpPass1',
);

extension FilmicStudioControllerHardwareCaptureTiersX
    on FilmicStudioController {
  Future<void> _enqueueAndFinishFileCaptureDevelopment({
    required int frameNumber,
    required String frameId,
    required bool isLatentPass,
    required List<String> orderedInputPaths,
    required bool mergeInputs,
    required String outputJpegPath,
    required CaptureMode mode,
    required CaptureMode recordedMode,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required CaptureFinishing finishing,
    required HardwareCameraCaptureTier captureTier,
    required CaptureOrientation snapshottedOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required _ShutterInstant shutterInstant,
    required PhotoFileFormat photoFormat,
    required int photoQuality,
    required String Function(DevelopedCaptureFile developedFile) buildSummary,
    int? autoLoadedRollNumber,
    FrameScopes? previewScopes,
    String? negativePath,
    String? rawNegativePathForLatent,
    String? originalJpegPath,
    String? fallbackReason,
    String? cameraMake,
    String? cameraModel,
    VoidCallback? onHardwareCaptured,
    VoidCallback? onQueueHandoffCompleted,
  }) async {
    final session = _session;
    final wasPausedWhenEnqueued =
        _currentState.isRecordingVideo && !isLatentPass;
    final initialEffectiveId = _peekProvisionalFrameId(frameNumber);
    if (_isFrameCancelledOrTrashed(initialEffectiveId)) {
      _deleteTempCaptureFiles(<String?>[
        ...orderedInputPaths,
        outputJpegPath,
        negativePath,
        originalJpegPath,
      ]);
      onQueueHandoffCompleted?.call();
      _removeProvisionalCaptureOnErrorOrCancel(
        initialEffectiveId,
        frameNumber: frameNumber,
      );
      onHardwareCaptured?.call();
      return;
    }

    _StagedFilePendingCapture? staged;
    if (!isLatentPass) {
      staged = await _stageFileCaptureIntoPendingJournal(
        frameNumber: frameNumber,
        orderedInputPaths: orderedInputPaths,
        mergeInputs: mergeInputs,
        mode: mode,
        recordedMode: recordedMode,
        captureTier: captureTier,
        stockId: stockId,
        effectiveRecipe: effectiveRecipe,
        baseRecipe: baseRecipe,
        finishing: finishing,
        captureOrientation: snapshottedOrientation,
        snapshottedOptics: snapshottedOptics,
        shutterInstant: shutterInstant,
        photoFormat: photoFormat,
        photoQuality: photoQuality,
        cameraMake: cameraMake ?? '',
        cameraModel: cameraModel ?? '',
        fallbackReason: fallbackReason,
        autoLoadedRollNumber: autoLoadedRollNumber,
      );
      if (!identical(_session, session) || _captureQueue.isDisposed) {
        if (staged != null) {
          onQueueHandoffCompleted?.call();
        }
        return;
      }
    }
    final effectiveFrameId = _peekProvisionalFrameId(frameNumber);
    if (!isLatentPass && _isFrameCancelledOrTrashed(effectiveFrameId)) {
      if (staged != null) {
        await _discardPendingPhotoJob(staged.jobId, frameId: effectiveFrameId);
      } else {
        _deleteTempCaptureFiles(<String?>[
          ...orderedInputPaths,
          outputJpegPath,
          negativePath,
          originalJpegPath,
        ]);
      }
      onQueueHandoffCompleted?.call();
      _removeProvisionalCaptureOnErrorOrCancel(
        effectiveFrameId,
        frameNumber: frameNumber,
      );
      onHardwareCaptured?.call();
      return;
    }
    if (staged != null) {
      _pendingPhotoJobIdByFrameId[effectiveFrameId] = staged.jobId;
    }

    final effectiveInputPaths = staged?.stagedInputPaths ?? orderedInputPaths;
    final effectiveInputPath = effectiveInputPaths.first;
    final effectiveAdditionalInputPaths = effectiveInputPaths
        .skip(1)
        .toList(growable: false);
    final effectiveOutputPhotoPath = staged?.outputPhotoPath ?? outputJpegPath;
    final effectiveOutputDngPath =
        staged?.outputDngPath ?? (mergeInputs ? negativePath : null);
    final effectiveNegativePath = staged != null
        ? staged.negativePath
        : negativePath;
    final effectiveOriginalJpegPath = staged != null
        ? staged.originalJpegPath
        : originalJpegPath;
    final pendingPhotoJobId = staged?.jobId;

    if (!isLatentPass) {
      _insertProvisionalQueuedCaptureRecord(
        frameNumber: frameNumber,
        frameId: effectiveFrameId,
        mode: recordedMode,
        stockPreset: stockPreset,
        recipe: effectiveRecipe,
        baseRecipe: baseRecipe,
        captureTier: captureTier,
        captureOrientation: snapshottedOrientation,
        snapshottedOptics: snapshottedOptics,
        shutterInstant: shutterInstant,
        fallbackReason: fallbackReason,
        cameraMake: cameraMake,
        cameraModel: cameraModel,
        previewScopes: previewScopes,
      );
    }
    final trackedExtraPaths = <String>[
      ...effectiveAdditionalInputPaths,
      if (effectiveNegativePath != null &&
          effectiveNegativePath.isNotEmpty &&
          effectiveNegativePath != effectiveInputPath)
        effectiveNegativePath,
      if (effectiveOriginalJpegPath != null &&
          effectiveOriginalJpegPath.isNotEmpty &&
          effectiveOriginalJpegPath != effectiveInputPath)
        effectiveOriginalJpegPath,
    ];
    final job = CaptureDevelopmentJob(
      frameId: effectiveFrameId,
      inputPath: effectiveInputPath,
      outputJpegPath: effectiveOutputPhotoPath,
      additionalInputPaths: trackedExtraPaths,
      recipe: effectiveRecipe,
      finishing: finishing,
    );
    final ticket = _captureQueue.enqueueCaptureDevelopment(
      job: job,
      developTask: () => mergeInputs
          ? _mergeAndDevelopBurstDelivered(
              inputPaths: effectiveInputPaths,
              outputPhotoPath: effectiveOutputPhotoPath,
              outputDngPath: effectiveOutputDngPath,
              recipe: effectiveRecipe,
              stockId: stockId,
              finishing: finishing,
              format: photoFormat,
              quality: photoQuality,
              captureTimestamp: shutterInstant.timestamp,
            )
          : _developCaptureFileDelivered(
              inputPath: effectiveInputPath,
              outputPhotoPath: effectiveOutputPhotoPath,
              recipe: effectiveRecipe,
              stockId: stockId,
              finishing: finishing,
              format: photoFormat,
              quality: photoQuality,
              captureTimestamp: shutterInstant.timestamp,
            ),
    );
    onQueueHandoffCompleted?.call();
    onHardwareCaptured?.call();
    final finishFuture = _awaitAndCommitQueuedFileDevelopment(
      session: session,
      ticket: ticket,
      wasPausedWhenEnqueued: wasPausedWhenEnqueued,
      frameNumber: frameNumber,
      frameId: effectiveFrameId,
      inputPath: effectiveInputPath,
      additionalInputPaths: effectiveAdditionalInputPaths,
      outputJpegPath: effectiveOutputPhotoPath,
      mode: mode,
      recordedMode: recordedMode,
      effectiveRecipe: effectiveRecipe,
      baseRecipe: baseRecipe,
      stockPreset: stockPreset,
      captureTier: captureTier,
      snapshottedOrientation: snapshottedOrientation,
      snapshottedOptics: snapshottedOptics,
      shutterInstant: shutterInstant,
      photoFormat: photoFormat,
      buildSummary: buildSummary,
      negativePath: effectiveNegativePath,
      rawNegativePathForLatent: rawNegativePathForLatent,
      originalJpegPath: effectiveOriginalJpegPath,
      fallbackReason: fallbackReason,
      cameraMake: cameraMake,
      cameraModel: cameraModel,
      pendingPhotoJobId: pendingPhotoJobId,
    );
    if (wasPausedWhenEnqueued) {
      unawaited(finishFuture);
    } else {
      await finishFuture;
    }
  }

  DevelopedCaptureFile? _unwrapCompletedQueuedFileOrNullIfCancelled(
    QueuedCaptureTicket completedTicket,
    String frameId,
  ) {
    switch (completedTicket.state) {
      case QueuedCompleted(developedFile: final file?):
        return file;
      case QueuedCancelled():
        return null;
      case QueuedCompleted():
        throw HardwareCaptureFailedException(
          code: 'DEVELOP_FAILED',
          message: 'Queued development returned no output for $frameId',
        );
      case QueuedFailed(:final error):
        debugPrint(
          'FilmicStudioController: queued development failed for $frameId: $error',
        );
        throw HardwareCaptureFailedException(
          code: 'DEVELOP_FAILED',
          message: FilmicErrorSanitizer.sanitize(error),
        );
      case QueuedDeveloping():
        throw HardwareCaptureFailedException(
          code: 'DEVELOP_FAILED',
          message: 'Queued development did not complete for $frameId',
        );
    }
  }

  Future<void> _awaitAndCommitQueuedFileDevelopment({
    required Object? session,
    required QueuedCaptureTicket ticket,
    required bool wasPausedWhenEnqueued,
    required int frameNumber,
    required String frameId,
    required String inputPath,
    required String outputJpegPath,
    required CaptureMode mode,
    required CaptureMode recordedMode,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required FilmStockPreset stockPreset,
    required HardwareCameraCaptureTier captureTier,
    required CaptureOrientation snapshottedOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required _ShutterInstant shutterInstant,
    required PhotoFileFormat photoFormat,
    required String Function(DevelopedCaptureFile developedFile) buildSummary,
    List<String> additionalInputPaths = const <String>[],
    String? negativePath,
    String? rawNegativePathForLatent,
    String? originalJpegPath,
    String? fallbackReason,
    String? cameraMake,
    String? cameraModel,
    String? pendingPhotoJobId,
  }) async {
    try {
      final completedTicket = await ticket.whenCompleted;
      if (!identical(_session, session) || _captureQueue.isDisposed) {
        if (pendingPhotoJobId == null) {
          _deleteTempCaptureFiles(<String?>[
            inputPath,
            ...additionalInputPaths,
            outputJpegPath,
            if (completedTicket.state case QueuedCompleted(
              outputJpegPath: final completedOut,
            ))
              completedOut,
            if (completedTicket.state case QueuedCompleted(
              outputDngPath: final completedDng?,
            ))
              completedDng,
            negativePath,
            originalJpegPath,
          ]);
        }
        return;
      }
      final currentEffectiveId = _peekProvisionalFrameId(frameNumber);
      final developedFile = _unwrapCompletedQueuedFileOrNullIfCancelled(
        completedTicket,
        currentEffectiveId,
      );
      if (developedFile == null ||
          _isFrameCancelledOrTrashed(currentEffectiveId)) {
        if (pendingPhotoJobId != null) {
          await _discardPendingPhotoJob(
            pendingPhotoJobId,
            frameId: currentEffectiveId,
          );
        }
        _deleteTempCaptureFiles(<String?>[
          inputPath,
          ...additionalInputPaths,
          outputJpegPath,
          negativePath,
          originalJpegPath,
        ]);
        _removeProvisionalCaptureOnErrorOrCancel(
          currentEffectiveId,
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
      if (_consumeMultiExposureLatentPassOrClear(
        mode: mode,
        previewBytes: developedFile.previewJpegBytes,
        recipe: matchedRecipe,
        processingTimeMs: developedFile.manifest.processingTimeMs,
        rawNegativePath: rawNegativePathForLatent ?? negativePath,
      )) {
        _reservedRollExposures.remove(frameNumber);
        _deleteTempCaptureFiles(<String?>[outputJpegPath]);
        return;
      }
      _recordDevelopedFileCapture(
        mode: recordedMode,
        stockPreset: stockPreset,
        recipe: matchedRecipe,
        baseRecipe: matchedBaseRecipe,
        developedFile: developedFile,
        negativePath: negativePath,
        originalJpegPath: originalJpegPath,
        captureTier: captureTier,
        captureOrientation: snapshottedOrientation,
        snapshottedOptics: snapshottedOptics,
        shutterInstant: shutterInstant,
        photoFormatOverride: photoFormat,
        preallocatedFrameNumber: frameNumber,
        fallbackReason: fallbackReason,
        cameraMake: cameraMake,
        cameraModel: cameraModel,
        summary: buildSummary(developedFile),
        pendingPhotoJobId: pendingPhotoJobId,
      );
    } on Object catch (err) {
      if (!identical(_session, session) || _captureQueue.isDisposed) {
        return;
      }
      final currentEffectiveId = _peekProvisionalFrameId(frameNumber);
      if (pendingPhotoJobId != null) {
        await _discardPendingPhotoJob(
          pendingPhotoJobId,
          frameId: currentEffectiveId,
        );
      }
      _deleteTempCaptureFiles(<String?>[
        inputPath,
        ...additionalInputPaths,
        outputJpegPath,
        negativePath,
        originalJpegPath,
      ]);
      _handleQueuedFileDevelopmentFailure(
        err: err,
        session: session,
        frameNumber: frameNumber,
        frameId: currentEffectiveId,
        wasPausedWhenEnqueued: wasPausedWhenEnqueued,
      );
    }
  }

  void _handleQueuedFileDevelopmentFailure({
    required Object err,
    required Object? session,
    required int frameNumber,
    required String frameId,
    required bool wasPausedWhenEnqueued,
  }) {
    if (identical(_session, session)) {
      _removeProvisionalCaptureOnErrorOrCancel(
        frameId,
        frameNumber: frameNumber,
      );
    }
    if (!wasPausedWhenEnqueued) {
      Error.throwWithStackTrace(err, StackTrace.current);
    }
    if (!identical(_session, session)) {
      return;
    }
    debugPrint('FilmicStudioController: queued capture $frameId failed: $err');
    final sanitized = FilmicErrorSanitizer.sanitize(err);
    _setState(
      _currentState.copyWith(
        clearInFlightCaptureFrameId:
            _currentState.inFlightCaptureFrameId == frameId,
        captureStatus: CaptureStatusFailed(errorMessage: sanitized),
      ),
    );
  }

  List<String> _extractFileBurstInputPaths(List<CapturedNegative> negatives) {
    final inputPaths = <String>[
      for (final CapturedNegative negative in negatives)
        switch (negative) {
          FileNegative(:final path) => path,
          InMemoryNegative() => throw const HardwareCaptureUnavailableException(
            'Burst RAW merge requires file-backed DNG negatives',
          ),
        },
    ];
    if (inputPaths.isEmpty) {
      throw const HardwareCaptureUnavailableException(
        'Burst capture returned zero DNG negatives',
      );
    }
    return inputPaths;
  }

  Future<void> _handleHardwareBayerBurst16Capture({
    required HardwareCameraPhotoPayload payload,
    required CaptureMode mode,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required CaptureFinishing finishing,
    required CaptureOrientation snapshottedOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required _ShutterInstant shutterInstant,
    required bool isAutoExposure,
    int? autoLoadedRollNumber,
    FrameScopes? previewScopes,
    int? preallocatedFrameNumber,
    VoidCallback? onHardwareCaptured,
    VoidCallback? onQueueHandoffCompleted,
  }) async {
    final inMemoryFrames = <Uint8List>[
      for (final CapturedNegative negative in payload.negatives)
        if (negative case InMemoryNegative(:final bytes)) bytes,
    ];
    if (inMemoryFrames.isNotEmpty &&
        inMemoryFrames.length == payload.negatives.length) {
      await _handleInMemoryBayerBurst16Capture(
        inMemoryFrames: inMemoryFrames,
        payload: payload,
        mode: mode,
        effectiveRecipe: effectiveRecipe,
        baseRecipe: baseRecipe,
        stockId: stockId,
        stockPreset: stockPreset,
        finishing: finishing,
        snapshottedOrientation: snapshottedOrientation,
        snapshottedOptics: snapshottedOptics,
        shutterInstant: shutterInstant,
        autoLoadedRollNumber: autoLoadedRollNumber,
        preallocatedFrameNumber: preallocatedFrameNumber,
        onHardwareCaptured: onHardwareCaptured,
      );
      return;
    }
    final inputPaths = _extractFileBurstInputPaths(payload.negatives);
    final matchedFinishing = _withPreviewExposureMatch(
      finishing: finishing,
      previewScopes: previewScopes,
      effectiveRecipe: effectiveRecipe,
      baseRecipe: baseRecipe,
      isAutoExposure: isAutoExposure,
    );
    final photoFormat = _currentState.photoFileFormat;
    final photoQuality = _currentState.photoCompressionQuality;
    final firstPath = inputPaths.first;
    final outputDngPath = '$firstPath.merged.dng';
    final outputPhotoPath = _developedOutputPath('$firstPath.merged');
    final frameNumber =
        preallocatedFrameNumber ?? _allocateProvisionalFrameNumber();
    final frameId = formatRollFrameId(frameNumber);
    await _enqueueAndFinishFileCaptureDevelopment(
      frameNumber: frameNumber,
      frameId: frameId,
      isLatentPass: false,
      orderedInputPaths: inputPaths,
      mergeInputs: true,
      outputJpegPath: outputPhotoPath,
      mode: mode,
      recordedMode: mode,
      effectiveRecipe: effectiveRecipe,
      baseRecipe: baseRecipe,
      stockId: stockId,
      stockPreset: stockPreset,
      finishing: matchedFinishing,
      captureTier: HardwareCameraCaptureTier.hardwareBayerBurst16,
      snapshottedOrientation: snapshottedOrientation,
      snapshottedOptics: snapshottedOptics,
      shutterInstant: shutterInstant,
      photoFormat: photoFormat,
      photoQuality: photoQuality,
      autoLoadedRollNumber: autoLoadedRollNumber,
      previewScopes: previewScopes,
      negativePath: outputDngPath,
      cameraMake: payload.deviceMake,
      cameraModel: payload.deviceModel,
      onHardwareCaptured: onHardwareCaptured,
      onQueueHandoffCompleted: onQueueHandoffCompleted,
      buildSummary: (developedFile) =>
          FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
            autoLoadedRollNumber,
            'Stacked & merged ${inputPaths.length}× 16-bit Hardware RAW DNG (${payload.deviceMake} ${payload.deviceModel}) in ${developedFile.manifest.processingTimeMs.toStringAsFixed(1)} ms',
          ),
    );
  }

  Future<void> _handleHardwareJpegFallbackCapture({
    required HardwareCameraPhotoPayload payload,
    required CaptureMode mode,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required CaptureFinishing finishing,
    required CaptureOrientation snapshottedOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required _ShutterInstant shutterInstant,
    int? autoLoadedRollNumber,
    int? preallocatedFrameNumber,
    VoidCallback? onHardwareCaptured,
    VoidCallback? onQueueHandoffCompleted,
  }) async {
    final fallbackReason =
        payload.fallbackReason ??
        _currentState.hardwareCapabilities.fallbackReason;
    final recordedMode = mode == CaptureMode.multiExposure2x
        ? CaptureMode.multiExposure2x
        : CaptureMode.singleFilmJpeg;
    switch (payload.negatives.single) {
      case FileNegative(:final path):
        await _handleFileHardwareJpegFallback(
          path: path,
          payload: payload,
          mode: mode,
          recordedMode: recordedMode,
          effectiveRecipe: effectiveRecipe,
          baseRecipe: baseRecipe,
          stockId: stockId,
          stockPreset: stockPreset,
          finishing: finishing,
          snapshottedOrientation: snapshottedOrientation,
          snapshottedOptics: snapshottedOptics,
          shutterInstant: shutterInstant,
          fallbackReason: fallbackReason,
          autoLoadedRollNumber: autoLoadedRollNumber,
          preallocatedFrameNumber: preallocatedFrameNumber,
          onHardwareCaptured: onHardwareCaptured,
          onQueueHandoffCompleted: onQueueHandoffCompleted,
        );
      case InMemoryNegative(:final bytes):
        await _handleInMemoryHardwareJpegFallback(
          bytes: bytes,
          payload: payload,
          mode: mode,
          recordedMode: recordedMode,
          effectiveRecipe: effectiveRecipe,
          baseRecipe: baseRecipe,
          stockId: stockId,
          stockPreset: stockPreset,
          finishing: finishing,
          snapshottedOrientation: snapshottedOrientation,
          snapshottedOptics: snapshottedOptics,
          shutterInstant: shutterInstant,
          fallbackReason: fallbackReason,
          autoLoadedRollNumber: autoLoadedRollNumber,
          preallocatedFrameNumber: preallocatedFrameNumber,
          onHardwareCaptured: onHardwareCaptured,
        );
    }
  }

  Future<void> _handleFileHardwareJpegFallback({
    required String path,
    required HardwareCameraPhotoPayload payload,
    required CaptureMode mode,
    required CaptureMode recordedMode,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required CaptureFinishing finishing,
    required CaptureOrientation snapshottedOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required _ShutterInstant shutterInstant,
    required String? fallbackReason,
    int? autoLoadedRollNumber,
    int? preallocatedFrameNumber,
    VoidCallback? onHardwareCaptured,
    VoidCallback? onQueueHandoffCompleted,
  }) async {
    final photoFormat = _currentState.photoFileFormat;
    final photoQuality = _currentState.photoCompressionQuality;
    final outputPhotoPath = _developedOutputPath(path);
    final isLatentPass =
        mode == CaptureMode.multiExposure2x &&
        _isHardwareLatentMultiExposurePass;
    final frameNumber =
        preallocatedFrameNumber ??
        (isLatentPass ? _captureCounter : _allocateProvisionalFrameNumber());
    final frameId = formatRollFrameId(frameNumber);
    await _enqueueAndFinishFileCaptureDevelopment(
      frameNumber: frameNumber,
      frameId: frameId,
      isLatentPass: isLatentPass,
      orderedInputPaths: <String>[path],
      mergeInputs: false,
      outputJpegPath: outputPhotoPath,
      mode: mode,
      recordedMode: recordedMode,
      effectiveRecipe: effectiveRecipe,
      baseRecipe: baseRecipe,
      stockId: stockId,
      stockPreset: stockPreset,
      finishing: finishing,
      captureTier: HardwareCameraCaptureTier.hardwareJpegFallback,
      snapshottedOrientation: snapshottedOrientation,
      snapshottedOptics: snapshottedOptics,
      shutterInstant: shutterInstant,
      photoFormat: photoFormat,
      photoQuality: photoQuality,
      autoLoadedRollNumber: autoLoadedRollNumber,
      originalJpegPath: path,
      fallbackReason: fallbackReason,
      cameraMake: payload.deviceMake,
      cameraModel: payload.deviceModel,
      onHardwareCaptured: onHardwareCaptured,
      onQueueHandoffCompleted: onQueueHandoffCompleted,
      buildSummary: (developedFile) =>
          FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
            autoLoadedRollNumber,
            'Developed Hardware ${photoFormat.code} (${payload.deviceMake} ${payload.deviceModel}, ${developedFile.manifest.width}x${developedFile.manifest.height}) in ${developedFile.manifest.processingTimeMs.toStringAsFixed(1)} ms',
          ),
    );
  }

  Future<void> _handleInMemoryHardwareJpegFallback({
    required Uint8List bytes,
    required HardwareCameraPhotoPayload payload,
    required CaptureMode mode,
    required CaptureMode recordedMode,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required FilmStockId stockId,
    required FilmStockPreset stockPreset,
    required CaptureFinishing finishing,
    required CaptureOrientation snapshottedOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required _ShutterInstant shutterInstant,
    required String? fallbackReason,
    int? autoLoadedRollNumber,
    int? preallocatedFrameNumber,
    VoidCallback? onHardwareCaptured,
  }) async {
    final session = _session;
    final photoFormat = _currentState.photoFileFormat;
    final photoQuality = _currentState.photoCompressionQuality;
    final isLatentPass =
        mode == CaptureMode.multiExposure2x &&
        _isHardwareLatentMultiExposurePass;
    final frameNumber = !isLatentPass
        ? (preallocatedFrameNumber ?? _allocateProvisionalFrameNumber())
        : (preallocatedFrameNumber ?? _captureCounter);
    if (isLatentPass) {
      onHardwareCaptured?.call();
      _pendingInMemoryMultiExpPass1[this] = bytes;
      final latentDev = await _captureWorker.developEncodedPhotoCropped(
        encodedBytes: bytes,
        recipe: effectiveRecipe,
        stockId: stockId,
        jpegQuality: photoQuality,
        cropFactor: snapshottedOptics.cropFactor,
        format: photoFormat.toRust,
      );
      if (_consumeMultiExposureLatentPassOrClear(
        mode: mode,
        previewBytes: latentDev.previewBmpBytes,
        recipe: effectiveRecipe,
        processingTimeMs: latentDev.processingTimeMs,
      )) {
        return;
      }
      _pendingInMemoryMultiExpPass1[this] = null;
    }
    final effectiveId = _peekProvisionalFrameId(frameNumber);
    if (_isFrameCancelledOrTrashed(effectiveId)) {
      _removeProvisionalCaptureOnErrorOrCancel(
        effectiveId,
        frameNumber: frameNumber,
      );
      onHardwareCaptured?.call();
      return;
    }
    final pass1Bytes = mode == CaptureMode.multiExposure2x
        ? _pendingInMemoryMultiExpPass1[this]
        : null;
    _pendingInMemoryMultiExpPass1[this] = null;
    final blendMode = _currentState.multiExposureSession.blendMode;
    final autoEv = _currentState.multiExposureSession.autoEvCompensation;
    final isComposite =
        mode == CaptureMode.multiExposure2x &&
        pass1Bytes != null &&
        pass1Bytes.isNotEmpty;
    final pendingJobId = await _stageInMemoryCaptureIntoPendingJournal(
      frameNumber: frameNumber,
      orderedBlobs: isComposite
          ? <Uint8List>[pass1Bytes, bytes]
          : <Uint8List>[bytes],
      mergeInputs: isComposite,
      mode: mode,
      recordedMode: recordedMode,
      captureTier: HardwareCameraCaptureTier.hardwareJpegFallback,
      stockId: stockId,
      effectiveRecipe: effectiveRecipe,
      baseRecipe: baseRecipe,
      finishing: finishing,
      captureOrientation: snapshottedOrientation,
      snapshottedOptics: snapshottedOptics,
      shutterInstant: shutterInstant,
      photoFormat: photoFormat,
      photoQuality: photoQuality,
      cameraMake: payload.deviceMake,
      cameraModel: payload.deviceModel,
      fallbackReason: fallbackReason,
      autoLoadedRollNumber: autoLoadedRollNumber,
      sensorWidth: payload.width,
      sensorHeight: payload.height,
      multiExposureBlendMode: isComposite ? blendMode.toRust : null,
      multiExposureAutoEv: autoEv,
    );
    if (!identical(_session, session) || _captureQueue.isDisposed) {
      return;
    }
    final effectiveFrameId = _peekProvisionalFrameId(frameNumber);
    if (_isFrameCancelledOrTrashed(effectiveFrameId)) {
      await _discardPendingPhotoJob(pendingJobId, frameId: effectiveFrameId);
      _removeProvisionalCaptureOnErrorOrCancel(
        effectiveFrameId,
        frameNumber: frameNumber,
      );
      onHardwareCaptured?.call();
      return;
    }
    _pendingPhotoJobIdByFrameId[effectiveFrameId] = pendingJobId;
    _insertProvisionalQueuedCaptureRecord(
      frameNumber: frameNumber,
      frameId: effectiveFrameId,
      mode: recordedMode,
      stockPreset: stockPreset,
      recipe: effectiveRecipe,
      baseRecipe: baseRecipe,
      captureTier: HardwareCameraCaptureTier.hardwareJpegFallback,
      captureOrientation: snapshottedOrientation,
      snapshottedOptics: snapshottedOptics,
      shutterInstant: shutterInstant,
      fallbackReason: fallbackReason,
      cameraMake: payload.deviceMake,
      cameraModel: payload.deviceModel,
    );
    onHardwareCaptured?.call();
    await _runAndCommitQueuedCaptureTask<DevelopedPhotoResult>(
      frameNumber: frameNumber,
      frameId: effectiveFrameId,
      pendingPhotoJobId: pendingJobId,
      task: () async => isComposite
          ? _bridge.compositeAndDevelop(
              frames: <Uint8List>[pass1Bytes, bytes],
              blendMode: blendMode.toRust,
              autoEv: autoEv,
              recipe: effectiveRecipe,
              stockId: stockId,
              format: photoFormat.toRust,
              quality: photoQuality,
            )
          : await _captureWorker.developEncodedPhotoCropped(
              encodedBytes: bytes,
              recipe: effectiveRecipe,
              stockId: stockId,
              jpegQuality: photoQuality,
              cropFactor: snapshottedOptics.cropFactor,
              format: photoFormat.toRust,
            ),
      onComplete: (developed) {
        if (mode == CaptureMode.multiExposure2x) {
          _setState(_currentState.copyWith(clearMultiExposureSession: true));
        }
        return _recordCapture(
          mode: recordedMode,
          stockPreset: stockPreset,
          recipe: effectiveRecipe,
          baseRecipe: baseRecipe,
          shutterInstant: shutterInstant,
          photoFormatOverride: photoFormat,
          preallocatedFrameNumber: frameNumber,
          developed: developed,
          cameraMake: payload.deviceMake,
          cameraModel: payload.deviceModel,
          captureTier: HardwareCameraCaptureTier.hardwareJpegFallback,
          captureOrientation: snapshottedOrientation,
          cropFactor: snapshottedOptics.cropFactor,
          lensFocalMm: snapshottedOptics.focalMm,
          lensApertureF: snapshottedOptics.apertureF,
          fallbackReason: fallbackReason,
          originalJpegBytes: bytes,
          pendingPhotoJobId: pendingJobId,
          summary: FilmicStudioControllerCaptureX._prefixAutoLoadedRollSummary(
            autoLoadedRollNumber,
            'Developed Hardware ${photoFormat.code} (${payload.deviceMake} ${payload.deviceModel}, ${developed.width}x${developed.height}) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
          ),
        );
      },
    );
  }
}
