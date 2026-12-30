part of 'filmic_controller.dart';

/// External photo & RAW `.dng` file/bytes/picker import methods for [FilmicStudioController].
extension FilmicStudioControllerPhotoImportX on FilmicStudioController {
  /// Imports an external `.dng`, `.jpg`, `.png`, or `.bmp` file from disk into the Darkroom roll
  /// and develops it with the active [FilmRecipe] on [_captureWorker].
  bool importExternalPhotoFile(String filePath, {bool openInFilmLab = false}) {
    final trimmed = filePath.trim();
    if (trimmed.isEmpty) {
      return false;
    }
    final fileName = trimmed.replaceAll(r'\', '/').split('/').last;
    if (_captureWorker.runsSynchronouslyInTests) {
      try {
        final bytes = _recipeIo.readBinaryFile(trimmed);
        return importExternalPhotoBytes(
          bytes: bytes,
          fileName: fileName,
          openInFilmLab: openInFilmLab,
        );
      } on Object catch (err) {
        _reportIoError('importExternalPhotoFile($trimmed)', err);
        return false;
      }
    }
    if (_recipeIo.fileByteLength(trimmed) <= 0) {
      _reportIoError(
        'importExternalPhotoFile($trimmed)',
        StateError('Photo file is missing or empty: $trimmed'),
      );
      return false;
    }
    unawaited(
      _importExternalPhotoFileAsync(
        trimmed,
        fileName: fileName,
        openInFilmLab: openInFilmLab,
      ),
    );
    return true;
  }

  Future<bool> _importExternalPhotoFileAsync(
    String trimmedPath, {
    required String fileName,
    required bool openInFilmLab,
  }) async {
    final bytes = await _recipeIo.tryReadBinaryFileAsync(trimmedPath);
    if (bytes == null || bytes.isEmpty) {
      _reportIoError(
        'importExternalPhotoFile($trimmedPath)',
        StateError('Failed to read photo file: $trimmedPath'),
      );
      return false;
    }
    return _importExternalPhotoBytesAsync(
      bytes: bytes,
      fileName: fileName,
      openInFilmLab: openInFilmLab,
    );
  }

  _ShutterInstant _resolveImportShutterInstant(ParsedPhotoExif sourceExif) {
    if (sourceExif.capturedAtUtc != null) {
      return (
        instant: sourceExif.capturedAtUtc!,
        timestamp: FmcMediaNaming.captureTimestampFrom(
          sourceExif.capturedAtUtc!,
          utcOffsetMinutes: sourceExif.utcOffsetMinutes,
        ),
      );
    }
    return _snapshotShutterInstant();
  }

  void _insertImportProvisionalRecord({
    required int frameNumber,
    required String frameId,
    required String fileName,
    required bool isDng,
    required FilmStockPreset stockPreset,
    required FilmRecipe importRecipe,
    required ParsedPhotoExif sourceExif,
    required _ShutterInstant importInstant,
  }) {
    _insertProvisionalQueuedCaptureRecord(
      frameNumber: frameNumber,
      frameId: frameId,
      mode: isDng ? CaptureMode.singleRawDng : CaptureMode.singleFilmJpeg,
      stockPreset: stockPreset,
      recipe: importRecipe,
      baseRecipe: importRecipe,
      captureOrientation: CaptureOrientation.deg0,
      snapshottedOptics: (
        focalMm: sourceExif.effectiveFocalLengthMm ?? 0.0,
        apertureF: sourceExif.apertureFNumber,
        cropFactor: LayoutConstants.unscaledCropFactor,
      ),
      shutterInstant: importInstant,
      cameraMake: sourceExif.make,
      cameraModel: sourceExif.model,
      gpsOverride: sourceExif.gps,
      isImported: true,
      explicitForegroundAction: true,
      stageDescriptionOverride: 'Importing $fileName…',
    );
  }

  /// Imports external photo bytes (`.dng`, `.raw`, `.cr2`, `.nef`, `.arw`, `.orf`, `.rw2`, `.jpg`, `.png`, `.jxl`, `.webp`, `.bmp`)
  /// directly into the Darkroom roll with an immediate `t = 0ms` provisional tile and develops them on [_captureWorker].
  bool importExternalPhotoBytes({
    required Uint8List bytes,
    required String fileName,
    bool openInFilmLab = false,
  }) {
    if (bytes.isEmpty) {
      return false;
    }
    if (!_captureWorker.runsSynchronouslyInTests ||
        _captureQueue.isPaused ||
        _captureQueue.hasActiveOrPendingWork) {
      unawaited(
        _importExternalPhotoBytesAsync(
          bytes: bytes,
          fileName: fileName,
          openInFilmLab: openInFilmLab,
        ),
      );
      return true;
    }
    var succeeded = true;
    int? frameNumber;
    try {
      final isDng = PhotoImportService.isRawPhoto(
        fileName: fileName,
        bytes: bytes,
      );
      final sourceExif = FmcExifParser.parse(bytes);
      final importInstant = _resolveImportShutterInstant(sourceExif);
      final current = _currentState;
      final importFormat = current.photoFileFormat;
      final resolvedLook = _resolveImportedPhotoLook(
        bytes: bytes,
        isDng: isDng,
        current: current,
        sourceExif: sourceExif,
      );
      frameNumber = _allocateProvisionalFrameNumber();
      final frameId = formatRollFrameId(frameNumber);
      _insertImportProvisionalRecord(
        frameNumber: frameNumber,
        frameId: frameId,
        fileName: fileName,
        isDng: isDng,
        stockPreset: resolvedLook.stockPreset,
        importRecipe: resolvedLook.recipe,
        sourceExif: sourceExif,
        importInstant: importInstant,
      );
      final allocatedNumber = frameNumber;
      unawaited(
        _captureWorker
            .developImportedPhoto(
              bytes: bytes,
              isRaw: isDng,
              recipe: resolvedLook.recipe,
              stockId: resolvedLook.stockPreset.id,
              format: importFormat.toRust,
              quality: current.photoCompressionQuality,
            )
            .then<void>(
              (output) {
                if (_session != null &&
                    !_isFrameCancelledOrTrashed(
                      _peekProvisionalFrameId(allocatedNumber),
                    )) {
                  _commitImportedPhotoOutput(
                    output: output,
                    bytes: bytes,
                    fileName: fileName,
                    isDng: isDng,
                    stockPreset: resolvedLook.stockPreset,
                    importRecipe: resolvedLook.recipe,
                    sourceExif: sourceExif,
                    importInstant: importInstant,
                    photoFormat: importFormat,
                    preallocatedFrameNumber: allocatedNumber,
                    openInFilmLab: openInFilmLab,
                  );
                }
              },
              onError: (Object err, StackTrace _) {
                succeeded = false;
                if (_session != null) {
                  _removeProvisionalCaptureOnErrorOrCancel(
                    _peekProvisionalFrameId(allocatedNumber),
                    frameNumber: allocatedNumber,
                  );
                  _reportIoError('importExternalPhotoBytes($fileName)', err);
                }
              },
            ),
      );
      return succeeded;
    } on Object catch (err) {
      if (frameNumber != null) {
        _removeProvisionalCaptureOnErrorOrCancel(
          _peekProvisionalFrameId(frameNumber),
          frameNumber: frameNumber,
        );
      }
      _reportIoError('importExternalPhotoBytes($fileName)', err);
      return false;
    }
  }

  Future<bool> _importExternalPhotoBytesAsync({
    required Uint8List bytes,
    required String fileName,
    required bool openInFilmLab,
  }) async {
    if (bytes.isEmpty) {
      return false;
    }
    final isDng = PhotoImportService.isRawPhoto(
      fileName: fileName,
      bytes: bytes,
    );
    final sourceExif = FmcExifParser.parse(bytes);
    final importInstant = _resolveImportShutterInstant(sourceExif);
    final current = _currentState;
    final importFormat = current.photoFileFormat;
    final photoQuality = current.photoCompressionQuality;
    final resolvedLook = _resolveImportedPhotoLook(
      bytes: bytes,
      isDng: isDng,
      current: current,
      sourceExif: sourceExif,
    );
    final frameNumber = _allocateProvisionalFrameNumber();
    final frameId = formatRollFrameId(frameNumber);
    _insertImportProvisionalRecord(
      frameNumber: frameNumber,
      frameId: frameId,
      fileName: fileName,
      isDng: isDng,
      stockPreset: resolvedLook.stockPreset,
      importRecipe: resolvedLook.recipe,
      sourceExif: sourceExif,
      importInstant: importInstant,
    );
    try {
      final output = await _runQueuedCaptureTask(
        frameNumber: frameNumber,
        frameId: frameId,
        task: () => _captureWorker.developImportedPhoto(
          bytes: bytes,
          isRaw: isDng,
          recipe: resolvedLook.recipe,
          stockId: resolvedLook.stockPreset.id,
          format: importFormat.toRust,
          quality: photoQuality,
        ),
      );
      if (_session == null || output == null) {
        return false;
      }
      _commitImportedPhotoOutput(
        output: output,
        bytes: bytes,
        fileName: fileName,
        isDng: isDng,
        stockPreset: resolvedLook.stockPreset,
        importRecipe: resolvedLook.recipe,
        sourceExif: sourceExif,
        importInstant: importInstant,
        photoFormat: importFormat,
        preallocatedFrameNumber: frameNumber,
        openInFilmLab: openInFilmLab,
      );
      return true;
    } on Object catch (err) {
      if (_session != null) {
        _removeProvisionalCaptureOnErrorOrCancel(
          _peekProvisionalFrameId(frameNumber),
          frameNumber: frameNumber,
        );
        _reportIoError('importExternalPhotoBytes($fileName)', err);
      }
      return false;
    }
  }

  static FilmRecipe _stripLiveMonitoringOverlays(FilmRecipe recipe) =>
      recipe.copyWith(
        peakingSensitivity: 0.0,
        zebraStripesEnabled: false,
        falseColorEnabled: false,
      );

  ({FilmRecipe recipe, FilmStockPreset stockPreset}) _resolveImportedPhotoLook({
    required Uint8List bytes,
    required bool isDng,
    required FilmicStudioState current,
    required ParsedPhotoExif sourceExif,
  }) {
    final editingItem =
        current.filmLabGradesSelectedPhoto &&
        _cameraRecipeBeforePhotoEdit != null;
    final baselineStockId = editingItem
        ? (_cameraStockBeforePhotoEdit ?? current.activeStockId)
        : current.activeStockId;
    final baselinePreset =
        current.filmStockCatalog
            .where((p) => p.id == baselineStockId)
            .firstOrNull ??
        _bridge.presetForStock(baselineStockId);
    if (isDng && FilmicBridgeService.isInitialized) {
      try {
        final embedded = _bridge.extractRecipeFromPhotoBytes(bytes);
        final embeddedStockId = embedded.filmStock ?? baselineStockId;
        final embeddedPreset =
            current.filmStockCatalog
                .where((p) => p.id == embeddedStockId)
                .firstOrNull ??
            _bridge.presetForStock(embeddedStockId);
        return (
          recipe: _bridge.sanitize(_stripLiveMonitoringOverlays(embedded)),
          stockPreset: embeddedPreset,
        );
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: no embedded Filmic XMP recipe in imported RAW ($err)',
        );
      }
    }
    final baseCameraRecipe = editingItem
        ? _cameraRecipeBeforePhotoEdit!
        : current.activeRecipe;
    final hasEvOverride = editingItem
        ? _cameraHasManualEvOverrideBeforePhotoEdit
        : current.hasManualEvOverride;
    final hasWbOverride = editingItem
        ? _cameraHasManualWbOverrideBeforePhotoEdit
        : current.hasManualWbOverride;
    final stockDefault = baselinePreset.recipe;
    final cleanCameraRecipe = _stripLiveMonitoringOverlays(
      baseCameraRecipe.copyWith(
        exposureCompensation: hasEvOverride
            ? stockDefault.exposureCompensation
            : baseCameraRecipe.exposureCompensation,
        smartAwb: hasWbOverride
            ? stockDefault.smartAwb
            : baseCameraRecipe.smartAwb,
        temperature: hasWbOverride
            ? stockDefault.temperature
            : baseCameraRecipe.temperature,
        tint: hasWbOverride ? stockDefault.tint : baseCameraRecipe.tint,
        awbShiftKelvin: hasWbOverride
            ? stockDefault.awbShiftKelvin
            : baseCameraRecipe.awbShiftKelvin,
        awbShiftTint: hasWbOverride
            ? stockDefault.awbShiftTint
            : baseCameraRecipe.awbShiftTint,
      ),
    );
    return (
      recipe: _resolveImportedPhotoRecipe(cleanCameraRecipe, sourceExif),
      stockPreset: baselinePreset,
    );
  }

  FilmRecipe _resolveImportedPhotoRecipe(
    FilmRecipe baseRecipe,
    ParsedPhotoExif sourceExif,
  ) {
    final parsedIso = sourceExif.iso;
    final parsedShutter = sourceExif.shutterSpeedS;
    if (parsedIso == null && parsedShutter == null) {
      return baseRecipe;
    }
    final updated = baseRecipe.copyWith(
      iso: parsedIso ?? baseRecipe.iso,
      exposureTimeNs: parsedShutter != null && parsedShutter > 0.0
          ? BigInt.from((parsedShutter * nanosecondsPerSecond).round())
          : baseRecipe.exposureTimeNs,
    );
    return _bridge.sanitize(updated);
  }

  RawMetadataInfo? _mergeImportedRawMetadata(
    RawMetadataInfo? metadata,
    ParsedPhotoExif sourceExif,
  ) {
    if (metadata == null) {
      return null;
    }
    final exifMake = sourceExif.make;
    final exifModel = sourceExif.model;
    final needsMake =
        (metadata.make.isEmpty ||
            metadata.make == 'Generic' ||
            metadata.make == 'Filmic') &&
        exifMake != null;
    final needsModel =
        (metadata.model.isEmpty ||
            metadata.model == 'Linear / ProRAW DNG' ||
            metadata.model == 'Filmic DNG') &&
        exifModel != null;
    if (!needsMake && !needsModel) {
      return metadata;
    }
    return RawMetadataInfo(
      make: needsMake ? exifMake : metadata.make,
      model: needsModel ? exifModel : metadata.model,
      width: metadata.width,
      height: metadata.height,
      cfaPattern: metadata.cfaPattern,
      wbCoeffs: metadata.wbCoeffs,
      blackLevels: metadata.blackLevels,
      whiteLevels: metadata.whiteLevels,
    );
  }

  void _commitImportedPhotoOutput({
    required SyntheticBurstCaptureOutput output,
    required Uint8List bytes,
    required String fileName,
    required bool isDng,
    required FilmStockPreset stockPreset,
    required FilmRecipe importRecipe,
    required ParsedPhotoExif sourceExif,
    required _ShutterInstant importInstant,
    required PhotoFileFormat photoFormat,
    required int preallocatedFrameNumber,
    required bool openInFilmLab,
  }) {
    final developed = output.developed;
    final mergedRawMeta = _mergeImportedRawMetadata(
      output.metadata,
      sourceExif,
    );
    final importedCaption = CapturedFrameRecord.normalizeUserCaption(
      _bridge.extractPhotoUserCaption(bytes),
    );
    final expectedId = _peekProvisionalFrameId(preallocatedFrameNumber);
    // Never auto-save an imported external photo back into DCIM/Filmic until
    // the user explicitly taps Save in Darkroom, and preserve source EXIF (`B9`)!
    var persistFuture = _recordCapture(
      mode: isDng ? CaptureMode.singleRawDng : CaptureMode.singleFilmJpeg,
      stockPreset: stockPreset,
      recipe: importRecipe,
      shutterInstant: importInstant,
      shutterSpeedOverride: sourceExif.shutterSpeedS,
      lensFocalMm: sourceExif.effectiveFocalLengthMm,
      lensApertureF: sourceExif.apertureFNumber,
      cameraMake: sourceExif.make ?? mergedRawMeta?.make,
      cameraModel: sourceExif.model ?? mergedRawMeta?.model,
      gpsOverride: sourceExif.gps,
      photoFormatOverride: photoFormat,
      preallocatedFrameNumber: preallocatedFrameNumber,
      developed: developed,
      rawMetadata: mergedRawMeta,
      originalJpegBytes: isDng ? null : bytes,
      isImported: true,
      hasUnsavedEdits: true,
      autoSaveToLibrary: false,
      summary:
          'Imported & developed $fileName (${developed.width}x${developed.height}) in ${developed.processingTimeMs.toStringAsFixed(1)} ms',
    );
    final createdRecord = _currentState.capturedRoll
        .where((r) => r.id == expectedId)
        .firstOrNull;
    final frameId = createdRecord?.id;
    if (createdRecord != null && importedCaption != null) {
      final captionedRecord = createdRecord.copyWith(
        userCaption: importedCaption,
      );
      _clearFramedPreviewCache();
      _replaceRollRecordIfPresent(captionedRecord);
      persistFuture = persistFuture.then<void>((_) async {
        final updatedSizes = await _rollStore.updateFrameEditableMetadata(
          captionedRecord,
        );
        if (_session != null && updatedSizes != null) {
          _applyRestampedSizesToRollRecord(captionedRecord.id, updatedSizes);
        }
      });
    }
    if (frameId != null) {
      _trackInFlightCaptureFlush(frameId, persistFuture);
    }
    if (openInFilmLab && frameId != null) {
      if (_currentState.filmLabGradesSelectedPhoto) {
        finishPhotoEdit(keepChanges: true, returnTo: WorkspaceTab.filmLab);
      }
      selectRollItemById(frameId);
      openSelectedPhotoInFilmLab();
    }
  }

  static String _importedVideoLogSourceLabel(HardwareLogSource source) =>
      switch (source) {
        HardwareLogSource.appleLog => 'Apple Log',
        HardwareLogSource.hlg10 => 'HLG10',
        HardwareLogSource.filmicLogFromRaw => 'Filmic Log',
        HardwareLogSource.none => '',
      };

  static String _sanitizeImportedVideoExtension(String fileName) {
    final dot = fileName.lastIndexOf('.');
    if (dot >= 0 && dot + 1 < fileName.length) {
      final ext = fileName.substring(dot + 1).toLowerCase();
      if (PhotoImportService.videoExtensions.contains(ext)) {
        return '.$ext';
      }
    }
    return AppConstants.mp4FileExtension;
  }

  /// Imports an external `.mp4`, `.mov`, or `.m4v` video file from disk into
  /// the Darkroom roll (non-destructively copying into Filmic's managed roll
  /// directory, inspecting resolution/fps/duration/poster and auto-detecting
  /// 10-bit `HLG10` / `Apple Log` transfer metadata).
  Future<bool> importExternalVideoFile(
    String filePath, {
    String? fileName,
    bool openInFilmLab = false,
  }) async {
    final trimmed = filePath.trim();
    if (trimmed.isEmpty || _session == null) {
      return false;
    }
    final displayName = (fileName != null && fileName.trim().isNotEmpty)
        ? fileName.trim()
        : trimmed.replaceAll(r'\', '/').split('/').last;
    final rollVideosDir = _ref.read(storageLocationsProvider).videoNegativesDir;
    final ext = _sanitizeImportedVideoExtension(displayName);
    final stagedName =
        'imported_video_${DateTime.now().toUtc().microsecondsSinceEpoch}$ext';
    final stagedPath = await _cameraService.copyVideoFileToDirectory(
      trimmed,
      rollVideosDir,
      targetFileName: stagedName,
    );
    if (stagedPath == null || stagedPath.isEmpty || _session == null) {
      _reportIoError(
        'importExternalVideoFile($trimmed)',
        StateError('Failed to copy external video file: $trimmed'),
      );
      return false;
    }
    final inspection = await _cameraService.inspectVideoClip(stagedPath);
    if (_session == null) {
      return false;
    }
    if (inspection != null && !inspection.valid) {
      await _deleteFileQuietly(stagedPath);
      _reportIoError(
        'importExternalVideoFile($displayName)',
        StateError('Unsupported or corrupted video file: $displayName'),
      );
      return false;
    }
    return _finalizeImportedVideoClip(
      videoPath: stagedPath,
      fileName: displayName,
      inspection: inspection,
      openInFilmLab: openInFilmLab,
    );
  }

  /// Imports external `.mp4` / `.mov` / `.m4v` [bytes] (e.g. from Web drag-and-drop
  /// or browser file picker) into the Darkroom roll.
  Future<bool> importExternalVideoBytes({
    required Uint8List bytes,
    required String fileName,
    bool openInFilmLab = false,
  }) async {
    if (bytes.isEmpty || _session == null) {
      return false;
    }
    final rollVideosDir = _ref.read(storageLocationsProvider).videoNegativesDir;
    final ext = _sanitizeImportedVideoExtension(fileName);
    final stagedName =
        'imported_video_${DateTime.now().toUtc().microsecondsSinceEpoch}$ext';
    final stagedPath = await _cameraService.writeVideoBytesToDirectory(
      bytes,
      rollVideosDir,
      targetFileName: stagedName,
    );
    if (stagedPath == null || stagedPath.isEmpty || _session == null) {
      return false;
    }
    final inspection = await _cameraService.inspectVideoClip(stagedPath);
    if (_session == null) {
      return false;
    }
    if (inspection != null && !inspection.valid) {
      await _deleteFileQuietly(stagedPath);
      _reportIoError(
        'importExternalVideoBytes($fileName)',
        StateError('Unsupported or corrupted video file: $fileName'),
      );
      return false;
    }
    return _finalizeImportedVideoClip(
      videoPath: stagedPath,
      fileName: fileName,
      inspection: inspection,
      openInFilmLab: openInFilmLab,
    );
  }

  Future<bool> _finalizeImportedVideoClip({
    required String videoPath,
    required String fileName,
    required RecoveredVideoClipInspection? inspection,
    required bool openInFilmLab,
  }) async {
    final current = _currentStateOrNull;
    if (current == null || _session == null) {
      return false;
    }
    final clipNumber = _captureCounter;
    _captureCounter += 1;
    final clipId = 'VID-${clipNumber.toString().padLeft(4, '0')}';
    final capturedAt = DateTime.now();
    final exportBasename = FmcMediaNaming.nextUniqueBasenameFromTimestamp(
      FmcMediaNaming.captureTimestampFrom(
        capturedAt.toUtc(),
        utcOffsetMinutes: capturedAt.timeZoneOffset.inMinutes,
      ),
      _allExistingExportBasenames(),
    );
    final is10BitLog = inspection?.is10BitLog ?? false;
    final logSource = is10BitLog
        ? (inspection?.logSource ?? HardwareLogSource.hlg10)
        : HardwareLogSource.none;
    final poster = inspection?.posterBmpBytes ?? Uint8List(0);
    final width = (inspection != null && inspection.width > 0)
        ? inspection.width
        : FilmicStudioControllerVideoX.defaultClipWidth;
    final height = (inspection != null && inspection.height > 0)
        ? inspection.height
        : FilmicStudioControllerVideoX.defaultClipHeight;
    final fps = (inspection != null && inspection.fps > 0)
        ? inspection.fps
        : FilmicStudioControllerVideoX.defaultCinemaFps;
    final durationMs = (inspection != null && inspection.durationMs > 0)
        ? inspection.durationMs
        : 1000;
    final orientationDegrees = inspection?.orientationDegrees ?? 0;

    final item = VideoRollItem(
      id: clipId,
      capturedAt: capturedAt,
      utcOffsetMinutes: capturedAt.timeZoneOffset.inMinutes,
      videoFilePath: videoPath,
      fileStatus: VideoClipFileStatus.recorded,
      posterBmpBytes: poster,
      rawLogPosterBmpBytes: is10BitLog && poster.isNotEmpty ? poster : null,
      width: width,
      height: height,
      fps: fps,
      duration: Duration(milliseconds: durationMs),
      droppedFrames: 0,
      orientationDegrees: orientationDegrees,
      is10BitLog: is10BitLog,
      logSource: logSource,
      logSourceLabel: _importedVideoLogSourceLabel(logSource),
      stockId: current.activeStockId,
      pushPullStop: current.activePushPullStop,
      recipeSnapshot: _bridge.sanitize(current.effectiveLiveOrCaptureRecipe),
      recordedFrameBmps: poster.isNotEmpty
          ? <Uint8List>[poster]
          : const <Uint8List>[],
      exportBasename: exportBasename,
      pendingLibraryAutoSave: false,
      hasUnsavedEdits: true,
    );
    _finalizeVideoRecording(item, clipId, isExternalImport: true);
    if (poster.isNotEmpty) {
      unawaited(ensureVideoClipScopesHydrated(clipId));
    }
    if (openInFilmLab) {
      if (_currentState.filmLabGradesSelectedPhoto) {
        finishPhotoEdit(keepChanges: true, returnTo: WorkspaceTab.filmLab);
      }
      selectVideoClip(clipId);
      openSelectedPhotoInFilmLab();
    }
    return true;
  }

  /// Prompts the system file picker to select a RAW, image, or video
  /// (`.mp4`/`.mov`/`.m4v`) and imports it directly into the Darkroom roll.
  Future<bool> pickAndImportExternalPhoto({bool openInFilmLab = false}) async {
    final result = await const PhotoImportService().pickMediaResult(
      recipeIo: _recipeIo,
    );
    if (_session == null) {
      return false;
    }
    final PickedMediaPayload picked;
    switch (result) {
      case MediaPickCancelled<PickedMediaPayload>():
        return false;
      case MediaPickFailed<PickedMediaPayload>(:final reason):
        _failCaptureWithMessage(_currentState, reason);
        return false;
      case MediaPickSelected<PickedMediaPayload>(:final value):
        picked = value;
    }
    if (PhotoImportService.isVideoFileName(picked.name)) {
      if (picked.path != null && picked.path!.isNotEmpty) {
        return importExternalVideoFile(
          picked.path!,
          fileName: picked.name,
          openInFilmLab: openInFilmLab,
        );
      }
      if (picked.bytes != null && picked.bytes!.isNotEmpty) {
        return importExternalVideoBytes(
          bytes: picked.bytes!,
          fileName: picked.name,
          openInFilmLab: openInFilmLab,
        );
      }
      return false;
    }
    final bytes = picked.bytes;
    if (bytes == null || bytes.isEmpty) {
      return false;
    }
    return _importExternalPhotoBytesAsync(
      bytes: bytes,
      fileName: picked.name,
      openInFilmLab: openInFilmLab,
    );
  }

  /// Imports an external photo file (`.dng`, `.jpg`, `.png`, `.bmp`) into the roll
  /// and opens it directly in [FilmLabWorkspace] in interactive photo-grading mode.
  bool importExternalPhotoIntoFilmLab(String filePath) =>
      importExternalPhotoFile(filePath, openInFilmLab: true);
}
