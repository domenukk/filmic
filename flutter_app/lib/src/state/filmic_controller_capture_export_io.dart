part of 'filmic_controller.dart';

Uint8List Function() _buildStripForShareTask(Uint8List borderedBytes) =>
    () => PhotoMetadataStripper.stripForShare(borderedBytes);

Uint8List Function() _buildStripPhotoLocationOnlyForShareTask(
  Uint8List borderedBytes,
) =>
    () => PhotoMetadataStripper.stripPhotoLocationOnlyForShare(borderedBytes);

/// Capture bundle export, system photo library saving, native share sheet
/// staging, Web roll download, and in-flight capture flush tracking for
/// [FilmicStudioController].
extension FilmicStudioControllerCaptureExportIoX on FilmicStudioController {
  /// Exports the currently selected Darkroom capture as a `.jpg` + `.filmic` sidecar (+ `.dng` if RAW)
  /// using its canonical `FMC_YYYYMMDD_HHMMSS` stem and saves it into the system camera roll.
  Future<ExportedPhotoBundle?> exportSelectedCaptureBundle({
    String? exportDirOverride,
    CapturedFrameRecord? captureOverride,
  }) async {
    final current = captureOverride ?? _currentState.selectedCapture;
    if (current == null) {
      return null;
    }
    final safeStem = AppConstants.safeFileStem(current.effectiveExportBasename);

    Future<ExportedPhotoBundle> writeBundle(
      (Uint8List, Uint8List?) loaded,
    ) async {
      final (cleanJpegBytes, dngBytes) = loaded;
      final jpegBytes = effectivePhotoFrameConfig.isEnabled
          ? await _encodeBorderedExportJpeg(current, cleanJpegBytes)
          : cleanJpegBytes;
      final paths = _fileBackedCapturePaths[current.id];
      final originalJpegBytes =
          await _rollStore.readOriginalJpeg(current.id) ??
          (paths?.originalJpegPath != null
              ? await _recipeIo.tryReadBinaryFileAsync(paths!.originalJpegPath!)
              : null);
      final serializedFilmic = _bridge.toJson(current.recipeSnapshot);
      final bundle = await _recipeIo.exportCaptureBundleAsync(
        frameId: safeStem,
        jpegBytes: jpegBytes,
        serializedFilmicJson: serializedFilmic,
        dngBytes: dngBytes,
        originalJpegBytes: originalJpegBytes,
        exportDirOverride: exportDirOverride,
      );

      final hasReusableExternalDng =
          current.savedDngLibraryUri != null &&
          current.savedDngLibraryUri!.isNotEmpty &&
          !isPhotoKitUriOrIdentifier(current.savedDngLibraryUri!);
      final includeDng = !hasReusableExternalDng;
      final savingDngPayload = includeDng && bundle.dngPath != null;
      final replaceJpegUri = _resolveSafeReplaceJpegUri(
        record: current,
        savingDngPayload: savingDngPayload,
      );
      final saveResult = await _persistBundleToSystemLibrary(
        safeId: safeStem,
        bundle: bundle,
        includeDng: includeDng,
        replaceJpegUri: replaceJpegUri,
        photoFormat: current.photoFormat,
        capturedAtEpochMs: current.capturedAt?.millisecondsSinceEpoch,
      );
      if (saveResult?.savedPhotosLocation != null &&
          saveResult!.savedPhotosLocation!.isNotEmpty) {
        _sessionPhotosLibraryUris[current.id] = saveResult.savedPhotosLocation!;
      }
      final cameraRollLocation = saveResult == null
          ? null
          : (saveResult.savedJpegLocation ?? saveResult.destinationFolder);
      _markCaptureSavedInRollState(
        current.id,
        savedJpegUri: cameraRollLocation ?? bundle.jpgPath,
        savedDngUri:
            saveResult?.savedDngLocation ??
            current.savedDngLibraryUri ??
            bundle.dngPath,
        savedPhotosUri:
            saveResult?.savedPhotosLocation ?? current.savedPhotosLibraryUri,
        savedRecipeHash: serializedFilmic.hashCode,
        hasUnsavedEdits: false,
      );

      final rollNotice = cameraRollLocation != null
          ? ' & Camera Roll ($cameraRollLocation)'
          : '';
      final originalJpgNotice = bundle.originalJpgPath != null
          ? ', ${bundle.originalJpgPath}'
          : '';
      final dngNotice = bundle.dngPath != null ? ', ${bundle.dngPath}' : '';
      _setState(
        _currentState.copyWith(
          lastExportedBundle: bundle,
          captureStatus: CaptureStatusSucceeded(
            summary:
                'Exported ${bundle.jpgPath}$originalJpgNotice$dngNotice & ${bundle.filmicSidecarPath}$rollNotice',
            processingTimeMs: AppConstants.defaultExportProcessingTimeMs,
          ),
        ),
      );
      return bundle;
    }

    try {
      await _awaitInFlightCaptureFlush(current.id);
      final loaded = await _safeLoadExportBytes(current);
      return await writeBundle(loaded);
    } on Object catch (err) {
      _reportIoError('exportSelectedCaptureBundle', err);
      return null;
    }
  }

  /// 1-tap Save / Download action for the selected Darkroom photo, snapshotting
  /// the active `frameId` immediately at call entry (`D-5`).
  Future<String?> saveSelectedCaptureToLibrary({bool saveAsCopy = false}) {
    final targetId = _currentState.selectedCapture?.id;
    if (targetId == null) {
      return SynchronousFuture<String?>(null);
    }
    return saveCaptureToLibraryById(targetId, saveAsCopy: saveAsCopy);
  }

  /// Target-ID-bound 1-tap Save / Download action for [frameId] (`D-5`, `S61.2`).
  Future<String?> saveCaptureToLibraryById(
    String frameId, {
    bool saveAsCopy = false,
  }) async {
    final trimmed = frameId.trim();
    if (trimmed.isEmpty) {
      return null;
    }
    final initial = _currentState.capturedRoll
        .where((r) => r.id == trimmed)
        .firstOrNull;
    if (initial == null || initial.isRawOnly) {
      return null;
    }
    try {
      await _awaitInFlightCaptureFlush(trimmed);
      final latest =
          _currentState.capturedRoll
              .where((r) => r.id == trimmed)
              .firstOrNull ??
          initial;
      if (latest.isRawOnly) {
        return null;
      }
      if (!kIsWeb && !saveAsCopy && !latest.needsLibrarySave) {
        _setState(
          _currentState.copyWith(
            captureStatus: const CaptureStatusSucceeded(
              summary: FilterStackStrings.mediaAlreadySavedSummary,
              processingTimeMs: 0.0,
            ),
          ),
        );
        return latest.savedJpegLibraryUri;
      }

      final targetStem = AppConstants.safeFileStem(
        saveAsCopy
            ? FmcMediaNaming.nextEditCopyBasename(
                latest.effectiveExportBasename,
                _allExistingExportBasenames(),
              )
            : latest.effectiveExportBasename,
      );
      final recipeHash = _bridge.toJson(latest.recipeSnapshot).hashCode;

      if (kIsWeb) {
        final cleanBytes = await _rollStore.readDevelopedJpeg(latest.id);
        final finalBytes = effectivePhotoFrameConfig.isEnabled
            ? await _encodeBorderedExportJpeg(latest, cleanBytes)
            : cleanBytes;
        final webResult = await _systemPhotoLibraryService
            .saveCaptureWithMetadata(
              basename: targetStem,
              stem: targetStem,
              jpegBytes: finalBytes,
              photoFormat: latest.photoFormat,
              capturedAtEpochMs: latest.capturedAt?.millisecondsSinceEpoch,
            );
        final savedLoc =
            webResult.savedJpegLocation ?? webResult.destinationFolder;
        _markCaptureSavedInRollState(
          latest.id,
          savedJpegUri: savedLoc,
          savedRecipeHash: recipeHash,
          hasUnsavedEdits: false,
        );
        _setState(
          _currentState.copyWith(
            captureStatus: CaptureStatusSucceeded(
              summary: 'Downloaded $targetStem.${latest.photoFormat.extension}',
              processingTimeMs: AppConstants.defaultExportProcessingTimeMs,
            ),
          ),
        );
        return savedLoc;
      }

      final hasReusableExternalDng =
          !saveAsCopy &&
          latest.savedDngLibraryUri != null &&
          latest.savedDngLibraryUri!.isNotEmpty &&
          !isPhotoKitUriOrIdentifier(latest.savedDngLibraryUri!);
      final includeRawDng =
          _currentState.saveRawDngToLibrary &&
          latest.developed.hasNegative &&
          !hasReusableExternalDng;
      final savePaths = await _rollStore.loadSavePaths(
        latest.id,
        hasNegative: includeRawDng,
        photoFormat: latest.photoFormat,
      );
      final fileBackedPaths = _fileBackedCapturePaths[latest.id];
      final directPhotoPath = !effectivePhotoFrameConfig.isEnabled
          ? (savePaths?.jpegPath ?? fileBackedPaths?.jpegPath)
          : null;
      final Uint8List? photoBytesForLibrary;
      if (directPhotoPath != null && directPhotoPath.isNotEmpty) {
        photoBytesForLibrary = null;
      } else {
        final cleanBytes = await _rollStore.readDevelopedJpeg(latest.id);
        photoBytesForLibrary = effectivePhotoFrameConfig.isEnabled
            ? await _encodeBorderedExportJpeg(latest, cleanBytes)
            : cleanBytes;
      }
      final effectiveDngPath = includeRawDng
          ? (savePaths?.dngPath ?? fileBackedPaths?.dngPath)
          : null;
      final effectiveDngBytes = (includeRawDng && effectiveDngPath == null)
          ? await _rollStore.readNegative(latest.id)
          : null;
      final hasDngPayload =
          (effectiveDngPath != null && effectiveDngPath.isNotEmpty) ||
          (effectiveDngBytes != null && effectiveDngBytes.isNotEmpty);
      final replaceJpegUri = _resolveSafeReplaceJpegUri(
        record: latest,
        savingDngPayload: hasDngPayload,
        saveAsCopy: saveAsCopy,
      );
      final saveResult = await _systemPhotoLibraryService
          .saveCaptureWithMetadata(
            basename: targetStem,
            stem: targetStem,
            jpegPath: directPhotoPath,
            jpegBytes: photoBytesForLibrary,
            dngPath: effectiveDngPath,
            dngBytes: effectiveDngBytes,
            replaceJpegUri: replaceJpegUri,
            photoFormat: latest.photoFormat,
            capturedAtEpochMs: latest.capturedAt?.millisecondsSinceEpoch,
          );
      final savedLocation =
          saveResult.savedJpegLocation ?? saveResult.destinationFolder;
      if (saveResult.saved) {
        if (saveResult.savedPhotosLocation != null &&
            saveResult.savedPhotosLocation!.isNotEmpty) {
          _sessionPhotosLibraryUris[latest.id] =
              saveResult.savedPhotosLocation!;
        }
        _markCaptureSavedInRollState(
          latest.id,
          savedJpegUri: savedLocation,
          savedDngUri:
              saveResult.savedDngLocation ??
              (!saveAsCopy ? latest.savedDngLibraryUri : null),
          savedPhotosUri:
              saveResult.savedPhotosLocation ??
              (!saveAsCopy ? latest.savedPhotosLibraryUri : null),
          savedRecipeHash: recipeHash,
          hasUnsavedEdits: false,
        );
      }
      _setState(
        _currentState.copyWith(
          captureStatus: CaptureStatusSucceeded(
            summary: 'Saved $targetStem to $savedLocation',
            processingTimeMs: AppConstants.defaultExportProcessingTimeMs,
          ),
        ),
      );
      return savedLocation;
    } on Object catch (err) {
      _reportIoError('saveSelectedCaptureToLibrary', err);
      return null;
    }
  }

  Future<void> _awaitInFlightCaptureFlush(String frameId) async {
    while (true) {
      final inFlight = _inFlightCaptureFlushes[frameId];
      if (inFlight == null) {
        return;
      }
      try {
        await inFlight;
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: inFlight flush completed with error: $err',
        );
        break;
      }
    }
  }

  void _trackInFlightCaptureFlush(String frameId, Future<void> flushFuture) {
    _inFlightCaptureFlushes[frameId] = flushFuture;
    flushFuture.whenComplete(() {
      if (_inFlightCaptureFlushes[frameId] == flushFuture) {
        _inFlightCaptureFlushes.remove(frameId);
      }
    });
  }

  /// Waits for any pending roll restore and all in-flight capture flushes to
  /// complete.
  Future<void> waitForPendingCaptureFlushes() async {
    final gate = _rollRestoreGate;
    if (gate != null) {
      await gate;
    }
    while (_inFlightCaptureFlushes.isNotEmpty) {
      final snapshot = List<Future<void>>.of(_inFlightCaptureFlushes.values);
      for (final flush in snapshot) {
        await flush;
      }
    }
  }

  Future<SystemLibrarySaveResult?> _persistBundleToSystemLibrary({
    required String safeId,
    required ExportedPhotoBundle bundle,
    bool includeDng = true,
    String? replaceJpegUri,
    PhotoFileFormat photoFormat = PhotoFileFormat.jpeg,
    int? capturedAtEpochMs,
  }) async {
    try {
      final saveResult = await _systemPhotoLibraryService
          .saveCaptureWithMetadata(
            basename: safeId,
            stem: safeId,
            jpegPath: bundle.jpgPath,
            dngPath: includeDng ? bundle.dngPath : null,
            replaceJpegUri: replaceJpegUri,
            photoFormat: photoFormat,
            capturedAtEpochMs: capturedAtEpochMs,
          );
      final location =
          saveResult.savedJpegLocation ?? saveResult.destinationFolder;
      debugPrint(
        'FilmicStudioController: saved capture $safeId to system library ($location)',
      );
      return saveResult;
    } on Object catch (saveErr) {
      debugPrint(
        'FilmicStudioController: non-fatal system library save failed for $safeId: $saveErr',
      );
      return null;
    }
  }

  Future<(Uint8List, Uint8List?)> _resolveExportLoadFallbackOrThrow(
    String frameId,
    Object err,
  ) async {
    debugPrint(
      'FilmicStudioController: export load failed for $frameId: $err, falling back to disk buffer',
    );
    final fallback = await _fallbackCaptureFileBytes(frameId);
    if (fallback != null) {
      return fallback;
    }
    Error.throwWithStackTrace(err, StackTrace.current);
  }

  Future<(Uint8List, Uint8List?)> _safeLoadExportBytes(
    CapturedFrameRecord record,
  ) async {
    try {
      return await _loadExportBytes(record);
    } on Object catch (err) {
      return _resolveExportLoadFallbackOrThrow(record.id, err);
    }
  }

  Future<(Uint8List, Uint8List?)?> _fallbackCaptureFileBytes(
    String frameId,
  ) async {
    final paths = _fileBackedCapturePaths[frameId];
    if (paths == null) {
      return null;
    }
    final jpegBytes = await _recipeIo.tryReadBinaryFileAsync(paths.jpegPath);
    if (jpegBytes == null) {
      return null;
    }
    final dngBytes = paths.dngPath != null
        ? await _recipeIo.tryReadBinaryFileAsync(paths.dngPath!)
        : null;
    return (jpegBytes, dngBytes);
  }

  static String? _resolveSafeReplaceJpegUri({
    required CapturedFrameRecord record,
    required bool savingDngPayload,
    bool saveAsCopy = false,
  }) {
    if (saveAsCopy) {
      return null;
    }
    final candidate = record.savedJpegLibraryUri;
    if (candidate == null || candidate.isEmpty) {
      return null;
    }
    final savedDngUri = record.savedDngLibraryUri;
    if (!savingDngPayload &&
        savedDngUri != null &&
        savedDngUri == candidate &&
        isPhotoKitUriOrIdentifier(savedDngUri)) {
      return null;
    }
    final savedPhotosUri = record.savedPhotosLibraryUri;
    final isLocalPicturesPath =
        !candidate.startsWith(_contentUriSchemePrefix) &&
        !isPhotoKitUriOrIdentifier(candidate);
    if (isLocalPicturesPath &&
        savedPhotosUri != null &&
        savedPhotosUri.isNotEmpty &&
        (savingDngPayload || savedDngUri == null)) {
      return savedPhotosUri;
    }
    return candidate;
  }

  /// Exports a batch of Darkroom captures by frame ID as `.jpg` + `.filmic` sidecars (+ `.dng` if RAW)
  /// and saves them into the system camera roll.
  Future<List<ExportedPhotoBundle>> exportBatchCaptures(
    List<String> frameIds, {
    String? exportDirOverride,
  }) async {
    final results = <ExportedPhotoBundle>[];
    final roll = _currentState.capturedRoll;

    for (final id in frameIds) {
      final index = roll.indexWhere((r) => r.id == id);
      if (index == -1) continue;
      final bundle = await exportSelectedCaptureBundle(
        exportDirOverride: exportDirOverride,
        captureOverride: roll[index],
      );
      if (bundle != null) {
        results.add(bundle);
      }
    }

    _setState(
      _currentState.copyWith(
        captureStatus: CaptureStatusSucceeded(
          summary: 'Exported batch of ${results.length} photos to camera roll',
          processingTimeMs: AppConstants.defaultExportProcessingTimeMs,
        ),
      ),
    );
    return results;
  }

  /// Shares the currently selected photo directly from temporary staging cache
  /// WITHOUT saving a duplicate copy to `DCIM/Filmic` or iOS Photos,
  /// snapshotting the active `frameId` immediately at call entry (`D-5`).
  Future<bool> shareSelectedCapture() {
    final targetId = _currentState.selectedCapture?.id;
    if (targetId == null) {
      return SynchronousFuture<bool>(false);
    }
    return shareCaptureById(targetId);
  }

  /// Target-ID-bound Share action for [frameId] (`D-5`, `S61.2`).
  Future<bool> shareCaptureById(String frameId) async {
    final trimmed = frameId.trim();
    if (trimmed.isEmpty) {
      return false;
    }
    final initial = _currentState.capturedRoll
        .where((r) => r.id == trimmed)
        .firstOrNull;
    if (initial == null || initial.isRawOnly) {
      return false;
    }
    String? stagedPath;
    try {
      await _awaitInFlightCaptureFlush(trimmed);
      final current =
          _currentState.capturedRoll
              .where((r) => r.id == trimmed)
              .firstOrNull ??
          initial;
      if (current.isRawOnly) {
        return false;
      }
      final cleanJpegBytes = await _rollStore.readDevelopedJpeg(current.id);
      final borderedBytes = effectivePhotoFrameConfig.isEnabled
          ? await _encodeBorderedExportJpeg(current, cleanJpegBytes)
          : cleanJpegBytes;
      final shareBytes =
          switch (_currentState.proStudioPrefs.shareMetadataPolicy) {
            ShareMetadataPolicy.keepAll => borderedBytes,
            ShareMetadataPolicy.stripLocationOnly => await runNativeRustOffload(
              _buildStripPhotoLocationOnlyForShareTask(borderedBytes),
              interactive: false,
            ),
            ShareMetadataPolicy.stripAll => await runNativeRustOffload(
              _buildStripForShareTask(borderedBytes),
              interactive: false,
            ),
          };
      final safeStem = AppConstants.safeFileStem(
        current.effectiveExportBasename,
      );
      final fileName = '$safeStem.${current.photoFormat.extension}';
      stagedPath = await _recipeIo.stageShareFileAsync(
        fileName: fileName,
        mimeType: current.photoFormat.mimeType,
        bytes: shareBytes,
      );
      final shared = await const NativeShareService().shareFiles(
        paths: <String>[stagedPath],
      );
      if (shared) {
        _scheduleDeferredStagedShareCleanup(stagedPath);
      } else {
        await _recipeIo.copyTextToClipboard(stagedPath);
      }
      return shared;
    } on Object catch (err) {
      MediaMetadataScrubber.deleteStagedShareFileQuietly(stagedPath);
      _reportIoError('shareCaptureById($trimmed)', err);
      return false;
    }
  }

  /// Downloads all active rendered photos and recorded video clips from the browser roll on Web.
  Future<int> downloadAllRollItemsForWeb() async {
    var downloaded = 0;
    final photoIds = <String>[
      for (final r in _currentState.capturedRoll)
        if (!r.isDeveloping && !r.isRawOnly && !r.isTrashed) r.id,
    ];
    for (final id in photoIds) {
      final loc = await saveCaptureToLibraryById(id);
      if (loc != null && loc.isNotEmpty) {
        downloaded += 1;
      }
    }
    final videoIds = <String>[
      for (final c in _currentState.capturedVideoClips)
        if (!c.isDeveloping &&
            !c.isTrashed &&
            c.fileStatus == VideoClipFileStatus.recorded)
          c.id,
    ];
    for (final id in videoIds) {
      final loc = await exportVideoClipById(id);
      if (loc != null && loc.isNotEmpty) {
        downloaded += 1;
      }
    }
    if (downloaded > 0) {
      _setState(
        _currentState.copyWith(
          captureStatus: CaptureStatusSucceeded(
            summary:
                'Downloaded $downloaded roll item${downloaded == 1 ? '' : 's'}',
            processingTimeMs: AppConstants.defaultExportProcessingTimeMs,
          ),
        ),
      );
    }
    return downloaded;
  }
}
