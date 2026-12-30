part of 'filmic_controller.dart';

/// Archive redevelopment, EXIF restamping, bordered export encoding,
/// hardware shutter events, and background processing coordination for
/// [FilmicStudioController].
extension FilmicStudioControllerArchiveRedevelopAndShutterX
    on FilmicStudioController {
  Future<(CapturedFrameRecord, DevelopedPhotoResult)>
  _redevelopFrameFromArchive({
    required CapturedFrameRecord record,
    required FilmRecipe targetRecipe,
  }) async {
    final effectiveRecipe = record.showFullNegative
        ? targetRecipe.copyWith(
            framingMask: FramingAspectRatio.openGate.toRust(),
          )
        : targetRecipe;
    final effectiveCropFactor = record.showFullNegative
        ? LayoutConstants.unscaledCropFactor
        : record.cropFactor;
    final targetFormat = record.photoFormat.toRust;
    final targetQuality = _currentState.photoCompressionQuality;
    final DevelopedPhotoResult redeveloped;
    Uint8List? sourceExifBytes;
    if (record.summary.hasNegative) {
      final dngBytes = await _rollStore.readNegative(record.id);
      if (dngBytes == null || dngBytes.isEmpty) {
        throw StateError(
          'RAW negative for ${record.id} is missing from roll storage',
        );
      }
      sourceExifBytes = dngBytes;
      redeveloped = await _captureWorker.developDngFileBytesCropped(
        dngBytes: dngBytes,
        recipe: effectiveRecipe,
        stockId: record.stockPreset.id,
        cropFactor: effectiveCropFactor,
        jpegQuality: targetQuality,
        format: targetFormat,
      );
    } else {
      final originalJpeg = await _rollStore.readOriginalJpeg(record.id);
      if (originalJpeg != null && originalJpeg.isNotEmpty) {
        sourceExifBytes = originalJpeg;
        redeveloped = await _captureWorker.developEncodedPhotoCropped(
          encodedBytes: originalJpeg,
          recipe: effectiveRecipe,
          stockId: record.stockPreset.id,
          cropFactor: effectiveCropFactor,
          jpegQuality: targetQuality,
          format: targetFormat,
        );
      } else {
        final ungradedBytes = await _rollStore.readUngradedPreview(record.id);
        redeveloped = await _captureWorker.developEncodedPhotoCropped(
          encodedBytes: ungradedBytes,
          recipe: effectiveRecipe,
          stockId: record.stockPreset.id,
          jpegQuality: targetQuality,
          format: targetFormat,
        );
      }
    }

    final restampedEncodedBytes = _restampEncodedPhotoForRecord(
      record: record,
      targetRecipe: targetRecipe,
      encodedBytes: redeveloped.jpegBytes,
      existingEncodedBytes: sourceExifBytes,
    );
    final restampedResult = DevelopedPhotoResult(
      width: redeveloped.width,
      height: redeveloped.height,
      jpegBytes: restampedEncodedBytes,
      previewBmpBytes: redeveloped.previewBmpBytes,
      ungradedBmpBytes: redeveloped.ungradedBmpBytes,
      scopes: redeveloped.scopes,
      executionBackend: redeveloped.executionBackend,
      processingTimeMs: redeveloped.processingTimeMs,
      dngBytes: redeveloped.dngBytes,
    );
    final summary = DevelopedFrameSummary(
      width: restampedResult.width,
      height: restampedResult.height,
      previewBmpBytes: restampedResult.previewBmpBytes,
      ungradedBmpBytes: restampedResult.ungradedBmpBytes,
      scopes: restampedResult.scopes,
      executionBackend: restampedResult.executionBackend,
      processingTimeMs: restampedResult.processingTimeMs,
      developedSizeBytes: restampedEncodedBytes.length,
      negativeSizeBytes: record.summary.negativeSizeBytes,
    );
    final updatedRecord = record.copyWith(
      recipeSnapshot: targetRecipe,
      clearEditDocument: true,
      developed: summary,
    );
    return (updatedRecord, restampedResult);
  }

  static String _firstNonDefaultCameraIdentity(
    String? a,
    String? b,
    String? c, {
    required bool deferGenericFallbackToExistingBytes,
  }) {
    String? fallback;
    for (final candidate in <String?>[a, b, c]) {
      if (candidate != null) {
        final trimmed = candidate.trim();
        if (trimmed.isNotEmpty) {
          if (trimmed != AppConstants.appTitle) {
            return trimmed;
          }
          fallback ??= trimmed;
        }
      }
    }
    if (deferGenericFallbackToExistingBytes) {
      return '';
    }
    return fallback ?? '';
  }

  static const double _preserveExistingShutterSpeedS = 0.0;
  static const int _preserveExistingIso = 0;

  /// Builds the [PhotoMetadataRestampRequest] for archive redevelopment / undo
  /// re-stamping, passing `shutterSpeedS: 0.0` and `iso: 0` when
  /// [existingEncodedBytes] is present so Rust preserves true shot exposure.
  @visibleForTesting
  static PhotoMetadataRestampRequest buildRestampRequestForRecord({
    required CapturedFrameRecord record,
    required FilmRecipe targetRecipe,
    required Uint8List encodedBytes,
    Uint8List? existingEncodedBytes,
  }) {
    final hasExistingBytes =
        existingEncodedBytes != null && existingEncodedBytes.isNotEmpty;
    final parsedExif = FmcExifParser.parse(
      hasExistingBytes ? existingEncodedBytes : encodedBytes,
    );
    final recordFocalMm = record.hasKnownLensFocalMm ? record.lensFocalMm : 0.0;
    final parsedPhysicalFocalMm = parsedExif.focalLengthMm ?? 0.0;
    final safeFocalMm =
        parsedPhysicalFocalMm.isFinite && parsedPhysicalFocalMm > 0.0
        ? parsedPhysicalFocalMm
        : recordFocalMm;
    final safeFocal35Mm = recordFocalMm > 0.0
        ? recordFocalMm.round()
        : ((parsedExif.focalLength35mmEquiv != null &&
                  parsedExif.focalLength35mmEquiv! > 0.0)
              ? parsedExif.focalLength35mmEquiv!.round()
              : 0);
    final captureTimestamp = record.capturedAt != null
        ? FmcMediaNaming.captureTimestampFrom(
            record.capturedAt!,
            utcOffsetMinutes: record.utcOffsetMinutes,
          )
        : null;
    final make = _firstNonDefaultCameraIdentity(
      record.cameraMake,
      record.rawMetadata?.make,
      parsedExif.make,
      deferGenericFallbackToExistingBytes: hasExistingBytes,
    );
    final model = _firstNonDefaultCameraIdentity(
      record.cameraModel,
      record.rawMetadata?.model,
      parsedExif.model,
      deferGenericFallbackToExistingBytes: hasExistingBytes,
    );
    return PhotoMetadataRestampRequest(
      make: make,
      model: model,
      lensModel: record.lensLabel,
      shutterSpeedS: hasExistingBytes
          ? _preserveExistingShutterSpeedS
          : record.shutterSpeedS,
      iso: hasExistingBytes ? _preserveExistingIso : targetRecipe.iso,
      focalLengthMm: safeFocalMm,
      focalLength35MmEquiv: safeFocal35Mm,
      apertureFNumber: record.lensApertureF ?? parsedExif.apertureFNumber,
      captureTimestamp: captureTimestamp,
      gps: record.gps,
      userCaption: record.userCaption,
      recipe: targetRecipe,
      stockId: record.stockPreset.id,
    );
  }

  Uint8List _restampEncodedPhotoForRecord({
    required CapturedFrameRecord record,
    required FilmRecipe targetRecipe,
    required Uint8List encodedBytes,
    Uint8List? existingEncodedBytes,
  }) {
    if (encodedBytes.isEmpty || !FilmicBridgeService.isInitialized) {
      return encodedBytes;
    }
    return _bridge.reStampEncodedPhotoMetadata(
      encodedBytes: encodedBytes,
      request: buildRestampRequestForRecord(
        record: record,
        targetRecipe: targetRecipe,
        encodedBytes: encodedBytes,
        existingEncodedBytes: existingEncodedBytes,
      ),
    );
  }

  Future<void> _redevelopAndPersistSnapshotForUndo(
    CapturedFrameRecord snapshot,
  ) async {
    try {
      final effectiveRecipe = snapshot.showFullNegative
          ? snapshot.recipeSnapshot.copyWith(
              framingMask: FramingAspectRatio.openGate.toRust(),
            )
          : snapshot.recipeSnapshot;
      final effectiveCropFactor = snapshot.showFullNegative
          ? LayoutConstants.unscaledCropFactor
          : snapshot.cropFactor;
      final targetFormat = snapshot.photoFormat.toRust;
      final targetQuality = _currentState.photoCompressionQuality;
      DevelopedPhotoResult? redeveloped;
      Uint8List? sourceExifBytes;
      if (snapshot.summary.hasNegative) {
        final dngBytes = await _loadRawNegativeForEdit(snapshot.id);
        if (dngBytes != null && dngBytes.isNotEmpty) {
          sourceExifBytes = dngBytes;
          redeveloped = await _captureWorker.developDngFileBytesCropped(
            dngBytes: dngBytes,
            recipe: effectiveRecipe,
            stockId: snapshot.stockPreset.id,
            cropFactor: effectiveCropFactor,
            jpegQuality: targetQuality,
            format: targetFormat,
          );
        }
      } else {
        final originalJpeg = await _rollStore.readOriginalJpeg(snapshot.id);
        if (originalJpeg != null && originalJpeg.isNotEmpty) {
          sourceExifBytes = originalJpeg;
          redeveloped = await _captureWorker.developEncodedPhotoCropped(
            encodedBytes: originalJpeg,
            recipe: effectiveRecipe,
            stockId: snapshot.stockPreset.id,
            cropFactor: effectiveCropFactor,
            jpegQuality: targetQuality,
            format: targetFormat,
          );
        } else {
          final ungradedBytes = await _rollStore.readUngradedPreview(
            snapshot.id,
          );
          redeveloped = await _captureWorker.developEncodedPhotoCropped(
            encodedBytes: ungradedBytes,
            recipe: effectiveRecipe,
            stockId: snapshot.stockPreset.id,
            jpegQuality: targetQuality,
            format: targetFormat,
          );
        }
      }
      if (redeveloped == null) {
        await _rollStore.updateFrameSaveMetadata(snapshot);
        return;
      }
      final restampedEncodedBytes = _restampEncodedPhotoForRecord(
        record: snapshot,
        targetRecipe: snapshot.recipeSnapshot,
        encodedBytes: redeveloped.jpegBytes,
        existingEncodedBytes: sourceExifBytes,
      );
      final restampedResult = DevelopedPhotoResult(
        width: redeveloped.width,
        height: redeveloped.height,
        jpegBytes: restampedEncodedBytes,
        previewBmpBytes: redeveloped.previewBmpBytes,
        ungradedBmpBytes: redeveloped.ungradedBmpBytes,
        scopes: redeveloped.scopes,
        executionBackend: redeveloped.executionBackend,
        processingTimeMs: redeveloped.processingTimeMs,
        dngBytes: redeveloped.dngBytes,
      );
      final persistedSnapshot = snapshot.hasLoadedPreview
          ? snapshot.copyWith(
              developed: DevelopedFrameSummary(
                width: snapshot.developed.width,
                height: snapshot.developed.height,
                previewBmpBytes: snapshot.developed.previewBmpBytes,
                ungradedBmpBytes: snapshot.developed.hasInMemoryUngradedPreview
                    ? snapshot.developed.ungradedBmpBytes
                    : null,
                scopes: snapshot.developed.scopes,
                executionBackend: snapshot.developed.executionBackend,
                processingTimeMs: snapshot.developed.processingTimeMs,
                developedSizeBytes: restampedEncodedBytes.length,
                negativeSizeBytes: snapshot.summary.negativeSizeBytes,
              ),
            )
          : snapshot.copyWith(
              developed: DevelopedFrameSummary.of(
                restampedResult,
                fallbackNegativeSizeBytes: snapshot.summary.negativeSizeBytes,
              ),
            );
      if (!identical(persistedSnapshot, snapshot) && _session != null) {
        final idx = _currentState.capturedRoll.indexWhere(
          (r) => r.id == persistedSnapshot.id,
        );
        if (idx >= 0) {
          final updatedRoll = List<CapturedFrameRecord>.of(
            _currentState.capturedRoll,
          )..[idx] = persistedSnapshot;
          if (persistedSnapshot.hasLoadedPreview) {
            _touchPreviewLru(persistedSnapshot.id);
          }
          _commitTrashOrUndoState(
            _currentState.copyWith(capturedRoll: updatedRoll),
          );
          _evictOverflowPreviewsIfNeeded();
        }
      }
      await _rollStore.persist(
        persistedSnapshot,
        restampedResult,
        writeNegativeFile: false,
      );
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: undo archive re-persist for ${snapshot.id} fell back to metadata: $err',
      );
      await _rollStore.updateFrameSaveMetadata(snapshot);
    }
  }

  /// Renders the active photographic frame (`GalleryWhite`, `ObsidianMatte`,
  /// `InstantCaption`, or `FilmRebate35mm`) with Film Simulation & EXIF metadata
  /// onto [cleanJpegBytes] in Rust, falling back to comment-marker injection only
  /// when synthetic stub bytes cannot be decoded as an image.
  Future<Uint8List> _encodeBorderedExportJpeg(
    CapturedFrameRecord record,
    Uint8List cleanJpegBytes,
  ) async {
    final frameConfig = effectivePhotoFrameConfig;
    if (!frameConfig.isEnabled) {
      return cleanJpegBytes;
    }
    final spec = frameConfig.buildSpecForCapture(
      record,
      defaultRollNumber: _currentState.filmRollSession.rollNumber,
    );
    try {
      final worker = _captureWorker;
      if (worker is AuxiliaryOffThreadCaptureWorker) {
        return await worker.renderFramedPhoto(
          photoBytes: cleanJpegBytes,
          spec: spec,
          recipe: record.recipeSnapshot,
          stockId: record.stockPreset.id,
          format: record.photoFormat.toRust,
          quality: _currentState.photoCompressionQuality,
        );
      }
      return _bridge.renderFramedPhoto(
        photoBytes: cleanJpegBytes,
        spec: spec,
        recipe: record.recipeSnapshot,
        stockId: record.stockPreset.id,
        format: record.photoFormat.toRust,
        quality: _currentState.photoCompressionQuality,
      );
    } on Object catch (err) {
      debugPrint(
        '[FilmicControllerRollMode] renderFramedPhoto fallback to COM marker for ${record.id}: $err',
      );
      return record.photoFormat == PhotoFileFormat.jpeg
          ? _injectCommentMarker(record, cleanJpegBytes)
          : cleanJpegBytes;
    }
  }

  /// Embeds the `FILMIC-BORDER:` JPEG comment marker segment in Rust (`img-meta`).
  Uint8List _injectCommentMarker(
    CapturedFrameRecord record,
    Uint8List jpegBytes,
  ) {
    final rollNum =
        record.rollNumber ?? _currentState.filmRollSession.rollNumber;
    return injectJpegBorderCommentForFrame(
      jpegBytes: jpegBytes,
      stockName: record.stockPreset.name,
      rollNumber: rollNum < 0 ? 0 : rollNum,
      dxFrameLabel: record.dxFrameLabel,
    );
  }

  void _ensureHardwareShutterSubscription(Object session) {
    final existing = _hardwareShutterSubscription;
    if (existing != null) {
      unawaited(existing.cancel());
    }
    _hardwareShutterSubscription = _cameraService.hardwareShutterEvents.listen(
      (event) {
        if (!identical(_session, session)) {
          return;
        }
        _handleHardwareShutterEvent(event);
      },
      onError: (Object error, StackTrace stack) {
        debugPrint(
          'FilmicStudioController: hardwareShutterEvents error: $error\n$stack',
        );
      },
    );
    unawaited(_cameraService.setHardwareShutterEnabled(enabled: true));
  }

  void _handleHardwareShutterEvent(HardwareShutterEvent event) {
    if (_session == null ||
        _currentState.activeWorkspace != WorkspaceTab.viewfinder) {
      return;
    }
    switch (event.action) {
      case HardwareShutterAction.triggerShutter:
        unawaited(triggerShutterCapture());
      case HardwareShutterAction.halfPressFocus:
        unawaited(triggerHardwareShutterHalfPress());
      case HardwareShutterAction.cancelHalfPress:
        _handleHardwareCancelHalfPress();
      case HardwareShutterAction.zoomChanged:
        if (event.value case final double value) {
          unawaited(applyCameraControlZoom(value));
        }
      case HardwareShutterAction.exposureBiasChanged:
        if (event.value case final double value) {
          setExposureCompensation(value);
        }
      case HardwareShutterAction.filmStockSelected:
        if (event.value case final double value) {
          selectCameraControlFilmStock(value.round());
        }
    }
  }

  void _handleHardwareCancelHalfPress() {
    if (_isCapturingStill) {
      return;
    }
    unawaited(_cameraService.cancelShutterHalfPress());
    final hud = _currentState.focusExposureHud;
    final clearHalfPressHud =
        !hud.aeAfLocked &&
        hud.focusReticleNormalized == null &&
        (hud.afLocked || hud.hardwareAfState != HardwareAfState.inactive);
    final clearHalfPressStatus = switch (_currentState.captureStatus) {
      CaptureStatusSucceeded(:final summary) => summary.startsWith(
        StringConstants.focusLockedSummaryPrefix,
      ),
      CaptureStatusIdle() ||
      CaptureStatusInProgress() ||
      CaptureStatusFailed() => false,
    };
    if (clearHalfPressHud || clearHalfPressStatus) {
      _setState(
        _currentState.copyWith(
          focusExposureHud: clearHalfPressHud
              ? hud.copyWith(
                  afLocked: false,
                  afFailed: false,
                  hardwareAfState: HardwareAfState.inactive,
                )
              : hud,
          captureStatus: clearHalfPressStatus
              ? const CaptureStatusIdle()
              : _currentState.captureStatus,
        ),
      );
    }
  }

  void _onCaptureQueueIdle() {
    if (_session == null) {
      return;
    }
    _syncBackgroundProcessingPauseState();
  }

  void _clearQueuedVideoDevelopJobs() {
    final entries = _queuedVideoDevelopJobs.values.toList(growable: false);
    _queuedVideoDevelopJobs.clear();
    for (final entry in entries) {
      if (!entry.completer.isCompleted) {
        entry.completer.complete(false);
      }
    }
  }

  /// Synchronizes background photo and video development queues with active
  /// foreground still capture (`_isCapturingStill`) and video recording (`isRecordingVideo`).
  void _syncBackgroundProcessingPauseState() {
    if (_isSyncingBackgroundPauseState || _session == null) {
      return;
    }
    final current = _currentStateOrNull;
    if (current == null) {
      return;
    }
    _isSyncingBackgroundPauseState = true;
    try {
      final isHardwareSensorGrabInFlight =
          _activeHardwareGrabCompleter != null &&
          !_activeHardwareGrabCompleter!.isCompleted;
      final shouldPausePhotos =
          isHardwareSensorGrabInFlight || current.isRecordingVideo;
      _captureQueue.setSystemPaused(shouldPausePhotos);
      if (!shouldPausePhotos &&
          !_captureQueue.isPaused &&
          !_captureQueue.hasActiveOrPendingWork) {
        _drainQueuedVideoDevelopments();
      }
    } finally {
      _isSyncingBackgroundPauseState = false;
    }
  }
}
