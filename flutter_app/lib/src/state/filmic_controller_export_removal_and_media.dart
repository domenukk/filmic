part of 'filmic_controller.dart';

Uint8List Function() _buildScrubDngForShareTask(Uint8List dngBytes) =>
    () => MediaMetadataScrubber.scrubDngBytesForShare(dngBytes);

/// External export removal, RAW negative export/share, and video clip
/// export/share handlers for [FilmicStudioController].
extension FilmicStudioControllerExportRemovalAndMediaX
    on FilmicStudioController {
  /// Removes exported disk and OS library copies for the currently selected
  /// Darkroom item (photo or video clip) while keeping the internal roll intact.
  Future<bool> removeSelectedCaptureExport() {
    if (_currentState.selectedVideoClip != null) {
      return _removeSelectedVideoExport();
    }
    final selected = _currentState.selectedCapture;
    if (selected == null || selected.isDeveloping) {
      return SynchronousFuture<bool>(false);
    }
    return removeCaptureExportById(selected.id);
  }

  Future<bool> _removeSelectedVideoExport() {
    final clip = _currentState.selectedVideoClip;
    if (clip == null || clip.isDeveloping) {
      return SynchronousFuture<bool>(false);
    }
    return removeVideoClipExportById(clip.id);
  }

  /// Removes exported disk and OS library copies for [clipId] while protecting
  /// all internal roll video files under `rollDir` (`S38.3`).
  Future<bool> removeVideoClipExportById(String clipId) async {
    while (true) {
      final inFlight = _inFlightVideoLibraryAutoSavesByClipId[clipId];
      if (inFlight == null) {
        break;
      }
      await inFlight.future;
    }
    final current = _currentStateOrNull;
    if (current == null) {
      return false;
    }
    final idx = current.capturedVideoClips.indexWhere((c) => c.id == clipId);
    if (idx < 0) {
      return false;
    }
    final clip = current.capturedVideoClips[idx];
    if (clip.isDeveloping) {
      return false;
    }

    final rollDir = _ref.read(storageLocationsProvider).rollDir;
    final safeStem = AppConstants.safeFileStem(clip.effectiveExportBasename);
    final secondaryPhotosUri = _sessionPhotosLibraryUris[clipId];
    final savedUris = _collectFilteredExportUris(
      <String?>[clip.savedVideoLibraryUri, secondaryPhotosUri],
      rollDir: rollDir,
      clip: clip,
    );

    final deletedExportFiles = await _recipeIo.deleteExportedFilesForStem(
      safeStem,
    );
    final deleteOutcome = await _systemPhotoLibraryService
        .deleteExportedCaptureDetailed(
          basename: safeStem,
          savedUris: savedUris,
          protectedDirectoryPrefix: rollDir,
        );

    if (deleteOutcome.hadUnresolvedNativeUris &&
        deleteOutcome.deletedCount == 0 &&
        deletedExportFiles == 0) {
      final latest = _currentStateOrNull;
      if (latest != null) {
        _runWithImplicitRedevelopSuppressed(() {
          _setState(
            latest.copyWith(
              captureStatus: const CaptureStatusSucceeded(
                summary: _libraryExportRemovalCancelledMessage,
                processingTimeMs: 0.0,
              ),
            ),
          );
        });
      }
      return false;
    }

    _sessionPhotosLibraryUris.remove(clipId);
    _runWithImplicitRedevelopSuppressed(() {
      _updateVideoClip(
        clipId,
        (c) => c.copyWith(
          clearSavedVideoLibraryUri: true,
          pendingLibraryAutoSave: false,
        ),
      );
      final latest = _currentStateOrNull;
      if (latest != null) {
        _setState(
          latest.copyWith(
            captureStatus: CaptureStatusSucceeded(
              summary: 'Removed exported files for $safeStem',
              processingTimeMs: 0.0,
            ),
          ),
        );
      }
    });
    if (_currentStateOrNull != null) {
      await _rollStore.persistVideoRoll(_currentState.capturedVideoClips);
    }

    return deletedExportFiles > 0 ||
        deleteOutcome.deletedCount > 0 ||
        clip.hasSavedExport;
  }

  /// Removes exported disk and OS library copies for [frameId] while keeping
  /// the photo in Filmic's internal roll.
  Future<bool> removeCaptureExportById(String frameId) async {
    await _awaitInFlightCaptureFlush(frameId);
    final current = _currentStateOrNull;
    if (current == null) {
      return false;
    }
    final idx = current.capturedRoll.indexWhere((f) => f.id == frameId);
    if (idx < 0) {
      return false;
    }
    final frame = current.capturedRoll[idx];
    if (frame.isDeveloping) {
      return false;
    }

    final rollDir = _ref.read(storageLocationsProvider).rollDir;
    final safeStem = AppConstants.safeFileStem(frame.effectiveExportBasename);
    final activeBundle = current.lastExportedBundle;
    final matchingBundle =
        (activeBundle != null &&
            _bundleMatchesFrame(activeBundle, frame, safeStem))
        ? activeBundle
        : null;
    final secondaryPhotosUri = _sessionPhotosLibraryUris[frameId];
    final savedUris = _collectFilteredExportUris(<String?>[
      frame.savedJpegLibraryUri,
      frame.savedDngLibraryUri,
      frame.savedPhotosLibraryUri,
      secondaryPhotosUri,
      if (matchingBundle != null) ..._bundlePaths(matchingBundle),
    ], rollDir: rollDir);

    final deletedExportFiles = await _recipeIo.deleteExportedFilesForStem(
      safeStem,
    );
    final deleteOutcome = await _systemPhotoLibraryService
        .deleteExportedCaptureDetailed(
          basename: safeStem,
          savedUris: savedUris,
          protectedDirectoryPrefix: rollDir,
        );

    if (deleteOutcome.hadUnresolvedNativeUris &&
        deleteOutcome.deletedCount == 0 &&
        deletedExportFiles == 0) {
      final latest = _currentStateOrNull;
      if (latest != null) {
        _runWithImplicitRedevelopSuppressed(() {
          _setState(
            latest.copyWith(
              captureStatus: const CaptureStatusSucceeded(
                summary: _libraryExportRemovalCancelledMessage,
                processingTimeMs: 0.0,
              ),
            ),
          );
        });
      }
      return false;
    }

    final latest = _currentStateOrNull;
    if (latest == null) {
      return false;
    }
    final latestIdx = latest.capturedRoll.indexWhere((f) => f.id == frameId);
    if (latestIdx < 0) {
      return false;
    }
    _sessionPhotosLibraryUris.remove(frameId);
    final clearedRecord = latest.capturedRoll[latestIdx].copyWith(
      clearSavedJpegLibraryUri: true,
      clearSavedDngLibraryUri: true,
      clearSavedPhotosLibraryUri: true,
    );
    final updatedRoll = List<CapturedFrameRecord>.of(latest.capturedRoll)
      ..[latestIdx] = clearedRecord;
    final clearBundle =
        latest.lastExportedBundle != null &&
        _bundleMatchesFrame(
          latest.lastExportedBundle!,
          clearedRecord,
          safeStem,
        );

    _runWithImplicitRedevelopSuppressed(() {
      _setState(
        latest.copyWith(
          capturedRoll: updatedRoll,
          clearLastExportedBundle: clearBundle,
          captureStatus: CaptureStatusSucceeded(
            summary: 'Removed exported files for $safeStem',
            processingTimeMs: 0.0,
          ),
        ),
      );
    });
    await _rollStore.updateFrameSaveMetadata(clearedRecord);

    return deletedExportFiles > 0 ||
        deleteOutcome.deletedCount > 0 ||
        frame.hasSavedExport ||
        matchingBundle != null;
  }

  /// Removes the most recently exported capture bundle (`state.lastExportedBundle`)
  /// from disk / OS media library and clears associated frame save metadata.
  Future<bool> removeLastExportedBundle() async {
    final bundle = _currentState.lastExportedBundle;
    if (bundle == null) {
      return false;
    }
    final stem = _extractStemFromPath(bundle.jpgPath);
    for (final frame in _currentState.capturedRoll) {
      if (_bundleMatchesFrame(
        bundle,
        frame,
        AppConstants.safeFileStem(frame.effectiveExportBasename),
      )) {
        return removeCaptureExportById(frame.id);
      }
    }
    final rollDir = _ref.read(storageLocationsProvider).rollDir;
    var deletedExportFiles = 0;
    if (stem.isNotEmpty) {
      deletedExportFiles = await _recipeIo.deleteExportedFilesForStem(stem);
    }
    final deleteOutcome = await _systemPhotoLibraryService
        .deleteExportedCaptureDetailed(
          basename: stem,
          savedUris: <String>[
            for (final p in _bundlePaths(bundle))
              if (!_isInternalRollOrClipPath(p, rollDir: rollDir)) p,
          ],
          protectedDirectoryPrefix: rollDir,
        );
    if (deleteOutcome.hadUnresolvedNativeUris &&
        deleteOutcome.deletedCount == 0 &&
        deletedExportFiles == 0) {
      return false;
    }
    final latest = _currentStateOrNull;
    if (latest != null) {
      _runWithImplicitRedevelopSuppressed(() {
        _setState(
          latest.copyWith(
            clearLastExportedBundle: true,
            captureStatus: CaptureStatusSucceeded(
              summary: 'Removed exported bundle $stem',
              processingTimeMs: 0.0,
            ),
          ),
        );
      });
    }
    return true;
  }

  static List<String> _collectFilteredExportUris(
    Iterable<String?> candidates, {
    required String rollDir,
    VideoRollItem? clip,
  }) {
    final seen = <String>{};
    final result = <String>[];
    for (final raw in candidates) {
      if (raw == null) {
        continue;
      }
      final trimmed = raw.trim();
      if (trimmed.isEmpty ||
          _isInternalRollOrClipPath(trimmed, rollDir: rollDir, clip: clip)) {
        continue;
      }
      if (seen.add(trimmed)) {
        result.add(trimmed);
      }
    }
    return result;
  }

  static bool _isInternalRollOrClipPath(
    String candidate, {
    required String rollDir,
    VideoRollItem? clip,
  }) {
    final trimmed = candidate.trim();
    if (trimmed.isEmpty) {
      return true;
    }
    if (isPhotoKitUriOrIdentifier(trimmed) ||
        trimmed.startsWith(_contentUriSchemePrefix)) {
      return false;
    }
    String normalizePath(String raw) {
      var p = raw.trim();
      if (p.toLowerCase().startsWith(_fileUriSchemePrefix)) {
        p = Uri.tryParse(p)?.toFilePath() ?? p;
      }
      p = p.replaceAll(r'\', '/');
      while (p.length > 1 && p.endsWith('/')) {
        p = p.substring(0, p.length - 1);
      }
      return p;
    }

    final normCandidate = normalizePath(trimmed);
    if (clip != null) {
      if (clip.videoFilePath.isNotEmpty &&
          normCandidate == normalizePath(clip.videoFilePath)) {
        return true;
      }
      if (clip.developedVideoPath != null &&
          clip.developedVideoPath!.isNotEmpty &&
          normCandidate == normalizePath(clip.developedVideoPath!)) {
        return true;
      }
      if (clip.xmpSidecarPath != null &&
          clip.xmpSidecarPath!.isNotEmpty &&
          normCandidate == normalizePath(clip.xmpSidecarPath!)) {
        return true;
      }
    }
    final normRollDir = normalizePath(rollDir);
    if (normRollDir.isNotEmpty &&
        (normCandidate == normRollDir ||
            normCandidate.startsWith('$normRollDir/'))) {
      return true;
    }
    return false;
  }

  static List<String> _bundlePaths(ExportedPhotoBundle bundle) => <String>[
    bundle.jpgPath,
    bundle.filmicSidecarPath,
    if (bundle.dngPath != null) bundle.dngPath!,
    if (bundle.originalJpgPath != null) bundle.originalJpgPath!,
  ];

  static bool _bundleMatchesFrame(
    ExportedPhotoBundle bundle,
    CapturedFrameRecord frame,
    String safeStem,
  ) {
    if (frame.savedJpegLibraryUri == bundle.jpgPath ||
        (bundle.dngPath != null &&
            frame.savedDngLibraryUri == bundle.dngPath)) {
      return true;
    }
    return _extractStemFromPath(bundle.jpgPath) == safeStem;
  }

  static String _extractStemFromPath(String path) {
    final normalized = path.trim().replaceAll(r'\', '/');
    final fileName = normalized.split('/').last;
    final dotIdx = fileName.lastIndexOf('.');
    return dotIdx > 0 ? fileName.substring(0, dotIdx) : fileName;
  }

  /// Exports only the 16-bit RAW `.dng` negative for the currently selected
  /// Darkroom photo to disk (`exportsDir`) and saves it to the system camera roll.
  Future<String?> exportSelectedRawNegative({String? exportDirOverride}) async {
    final current = _currentState.selectedCapture;
    if (current == null || !current.summary.hasNegative) {
      _setState(
        _currentState.copyWith(
          captureStatus: const CaptureStatusFailed(
            errorMessage: FilmicDarkroomStrings.darkroomShareRawFailed,
          ),
        ),
      );
      return null;
    }
    final safeStem = AppConstants.safeFileStem(current.effectiveExportBasename);
    try {
      await _awaitInFlightCaptureFlush(current.id);
      final dngBytes =
          await _rollStore.readNegative(current.id) ??
          (_fileBackedCapturePaths[current.id]?.dngPath != null
              ? await _recipeIo.tryReadBinaryFileAsync(
                  _fileBackedCapturePaths[current.id]!.dngPath!,
                )
              : null);
      if (dngBytes == null || dngBytes.isEmpty) {
        _setState(
          _currentState.copyWith(
            captureStatus: const CaptureStatusFailed(
              errorMessage: FilmicDarkroomStrings.darkroomShareRawFailed,
            ),
          ),
        );
        return null;
      }
      final exportedDngPath = await _recipeIo.exportRawNegativeAsync(
        frameId: safeStem,
        dngBytes: dngBytes,
        exportDirOverride: exportDirOverride,
      );
      String? cameraRollLocation;
      String? photosLocation;
      try {
        final saveResult = await _systemPhotoLibraryService.saveCapture(
          basename: safeStem,
          stem: safeStem,
          dngPath: exportedDngPath,
        );
        cameraRollLocation =
            saveResult.savedDngLocation ?? saveResult.destinationFolder;
        photosLocation = saveResult.savedPhotosLocation;
        if (photosLocation != null && photosLocation.isNotEmpty) {
          _sessionPhotosLibraryUris[current.id] = photosLocation;
        }
      } on Object catch (saveErr) {
        debugPrint(
          'FilmicStudioController: non-fatal system library RAW save failed for $safeStem: $saveErr',
        );
      }
      _markCaptureSavedInRollState(
        current.id,
        savedDngUri: cameraRollLocation ?? exportedDngPath,
        savedPhotosUri: photosLocation,
      );
      final rollNotice = cameraRollLocation != null
          ? '${FilmicDarkroomStrings.darkroomExportedCameraRollPrefix}$cameraRollLocation${FilmicDarkroomStrings.darkroomExportedCameraRollSuffix}'
          : '';
      _setState(
        _currentState.copyWith(
          captureStatus: CaptureStatusSucceeded(
            summary:
                '${FilmicDarkroomStrings.darkroomExportedRawPrefix}$exportedDngPath$rollNotice',
            processingTimeMs: AppConstants.defaultExportProcessingTimeMs,
          ),
        ),
      );
      return exportedDngPath;
    } on Object catch (err) {
      _reportIoError('exportSelectedRawNegative', err);
      return null;
    }
  }

  /// Alias for [shareSelectedRawNegative] scrubbing privacy metadata when enabled.
  Future<bool> shareRawDng() => shareSelectedRawNegative();

  /// Shares the currently selected photo's 16-bit RAW `.dng` negative directly
  /// from temporary staging cache without creating duplicate library copies,
  /// honoring [ProStudioPreferences.shareMetadataPolicy].
  Future<bool> shareSelectedRawNegative() async {
    final current = _currentState.selectedCapture;
    if (current == null || !current.summary.hasNegative) {
      return false;
    }
    String? stagedDngPath;
    try {
      await _awaitInFlightCaptureFlush(current.id);
      final dngBytes =
          await _rollStore.readNegative(current.id) ??
          (_fileBackedCapturePaths[current.id]?.dngPath != null
              ? await _recipeIo.tryReadBinaryFileAsync(
                  _fileBackedCapturePaths[current.id]!.dngPath!,
                )
              : null);
      if (dngBytes == null || dngBytes.isEmpty) {
        return false;
      }
      final shareBytes =
          switch (_currentState.proStudioPrefs.shareMetadataPolicy) {
            ShareMetadataPolicy.keepAll => dngBytes,
            ShareMetadataPolicy.stripLocationOnly => await runNativeRustOffload(
              _buildStripPhotoLocationOnlyForShareTask(dngBytes),
              interactive: false,
            ),
            ShareMetadataPolicy.stripAll => await runNativeRustOffload(
              _buildScrubDngForShareTask(dngBytes),
              interactive: false,
            ),
          };
      final safeStem = AppConstants.safeFileStem(
        current.effectiveExportBasename,
      );
      final rawFmt = FilmicRecipeIoService.sniffRawNegativeContainer(
        shareBytes,
      );
      stagedDngPath = await _recipeIo.stageShareFileAsync(
        fileName: '$safeStem${rawFmt.ext}',
        mimeType: rawFmt.mimeType,
        bytes: shareBytes,
      );
      final shared = await const NativeShareService().shareFiles(
        paths: <String>[stagedDngPath],
      );
      if (shared) {
        _scheduleDeferredStagedShareCleanup(stagedDngPath);
      } else {
        await _recipeIo.copyTextToClipboard(stagedDngPath);
      }
      return shared;
    } on Object catch (err) {
      MediaMetadataScrubber.deleteStagedShareFileQuietly(stagedDngPath);
      _reportIoError('shareSelectedRawNegative', err);
      return false;
    }
  }

  /// Saves the currently selected Darkroom video clip to the system camera roll:
  /// - On Web (`kIsWeb`): triggers an immediate browser download.
  /// - On Mobile / Desktop: performs an instant `'Saved'` no-op when already
  ///   saved with no unsaved edits (`!saveAsCopy && !clip.needsLibrarySave`),
  ///   or saves/replaces in-place via `replaceVideoUri`.
  Future<String?> exportSelectedVideoClip({bool saveAsCopy = false}) =>
      exportVideoClipById(
        _currentState.selectedVideoClip?.id ?? '',
        saveAsCopy: saveAsCopy,
      );

  /// Test hook exercising the exact fail-closed `_shareSingleVideoFile` path.
  @visibleForTesting
  Future<bool> shareVideoFileAtPathForTest({
    required String sourcePath,
    required String displayFileName,
  }) => _shareSingleVideoFile(
    sourcePath: sourcePath,
    clipId: 'test_clip',
    displayFileName: displayFileName,
  );

  /// Target-ID-bound save/download action for a recorded [VideoRollItem].
  Future<String?> exportVideoClipById(
    String clipId, {
    bool saveAsCopy = false,
  }) async {
    final trimmed = clipId.trim();
    final clip = trimmed.isEmpty
        ? null
        : _currentState.capturedVideoClips
              .where((c) => c.id == trimmed)
              .firstOrNull;
    if (clip == null ||
        clip.fileStatus != VideoClipFileStatus.recorded ||
        clip.playbackPath.trim().isEmpty) {
      _setState(
        _currentState.copyWith(
          captureStatus: const CaptureStatusFailed(
            errorMessage: StringConstants.darkroomShareVideoFailed,
          ),
        ),
      );
      return null;
    }
    if (!kIsWeb && !saveAsCopy && !clip.needsLibrarySave) {
      _setState(
        _currentState.copyWith(
          captureStatus: const CaptureStatusSucceeded(
            summary: FilterStackStrings.mediaAlreadySavedSummary,
            processingTimeMs: 0.0,
          ),
        ),
      );
      return clip.savedVideoLibraryUri;
    }
    final sourcePath = clip.playbackPath;
    final safeStem = AppConstants.safeFileStem(
      saveAsCopy
          ? FmcMediaNaming.nextEditCopyBasename(
              clip.effectiveExportBasename,
              _allExistingExportBasenames(),
            )
          : clip.effectiveExportBasename,
    );
    final defaultMime = mimeTypeForVideoFileName(sourcePath);
    final replaceVideoUri = (!saveAsCopy && clip.isSavedToLibrary)
        ? clip.savedVideoLibraryUri
        : null;
    try {
      final webStorageKey = webVideoStorageKeyForPath(
        clipId: clip.id,
        sourcePath: sourcePath,
        developedVideoPath: clip.developedVideoPath,
      );
      final webBlob = kIsWeb
          ? await _recipeIo.readWebVideoBlob(sourcePath, clipId: webStorageKey)
          : null;
      final result = await _systemPhotoLibraryService.saveVideoWithMetadata(
        basename: safeStem,
        stem: safeStem,
        videoPath: sourcePath,
        videoBytes: webBlob?.bytes,
        mimeType: (webBlob != null && webBlob.mimeType.isNotEmpty)
            ? webBlob.mimeType
            : defaultMime,
        replaceVideoUri: replaceVideoUri,
        capturedAtEpochMs: clip.capturedAt.millisecondsSinceEpoch,
      );
      final savedLocation =
          result.savedVideoLocation ?? result.destinationFolder;
      if (result.savedPhotosLocation != null &&
          result.savedPhotosLocation!.isNotEmpty) {
        _sessionPhotosLibraryUris[clip.id] = result.savedPhotosLocation!;
      }
      if (result.saved && savedLocation.isNotEmpty) {
        _updateVideoClip(
          clip.id,
          (c) => c.copyWith(
            savedVideoLibraryUri: savedLocation,
            pendingLibraryAutoSave: false,
            hasUnsavedEdits: false,
          ),
          persistToDisk: true,
        );
      }
      _setState(
        _currentState.copyWith(
          captureStatus: CaptureStatusSucceeded(
            summary:
                '${FilmicDarkroomStrings.darkroomSavedVideoPrefix}$safeStem${FilmicDarkroomStrings.darkroomSavedVideoToInfix}$savedLocation',
            processingTimeMs: AppConstants.defaultExportProcessingTimeMs,
          ),
        ),
      );
      return savedLocation;
    } on Object catch (err) {
      _reportIoError('exportSelectedVideoClip', err);
      return null;
    }
  }

  /// Alias for [shareSelectedVideoClip] scrubbing privacy metadata when enabled.
  Future<bool> shareVideo() => shareSelectedVideoClip();

  /// Shares a single video file (excluding any `.xmp` sidecar), staging an
  /// in-place scrubbed copy according to [ProStudioPreferences.shareMetadataPolicy].
  Future<bool> _shareSingleVideoFile({
    required String sourcePath,
    required String clipId,
    required String displayFileName,
  }) async {
    final trimmedPath = sourcePath.trim();
    if (trimmedPath.isEmpty) {
      return false;
    }
    final policy = _currentState.proStudioPrefs.shareMetadataPolicy;
    if (!kIsWeb && policy == ShareMetadataPolicy.keepAll) {
      final shared = await const NativeShareService().shareFiles(
        paths: <String>[trimmedPath],
        displayNames: <String>[displayFileName],
      );
      if (!shared) {
        await _recipeIo.copyTextToClipboard(trimmedPath);
      }
      return shared;
    }

    String? stagedVideoPath;
    try {
      if (kIsWeb) {
        final matchedClip = _currentState.capturedVideoClips
            .where((c) => c.id == clipId)
            .firstOrNull;
        final webStorageKey = webVideoStorageKeyForPath(
          clipId: clipId,
          sourcePath: trimmedPath,
          developedVideoPath: matchedClip?.developedVideoPath,
        );
        final webBlob = await _recipeIo.readWebVideoBlob(
          trimmedPath,
          clipId: webStorageKey,
        );
        if (webBlob == null || webBlob.bytes.isEmpty) {
          return false;
        }
        final scrubbed = switch (policy) {
          ShareMetadataPolicy.keepAll => webBlob.bytes,
          ShareMetadataPolicy.stripLocationOnly =>
            PhotoMetadataStripper.scrubVideoLocationOnlyBytesForShare(
              webBlob.bytes,
            ),
          ShareMetadataPolicy.stripAll =>
            MediaMetadataScrubber.scrubMp4OrMovBytesForShare(webBlob.bytes),
        };
        final mime = webBlob.mimeType.isNotEmpty
            ? webBlob.mimeType
            : mimeTypeForVideoFileName(displayFileName);
        final webFileName = normalizeWebVideoShareFileName(
          displayFileName,
          mime,
        );
        stagedVideoPath = await _recipeIo.stageShareFileAsync(
          fileName: webFileName,
          mimeType: mime,
          bytes: scrubbed,
        );
      } else {
        switch (policy) {
          case ShareMetadataPolicy.keepAll:
            stagedVideoPath = trimmedPath;
          case ShareMetadataPolicy.stripLocationOnly:
            final targetPath = _recipeIo.allocateShareStagingPath(
              displayFileName,
            );
            if (targetPath == null || targetPath.isEmpty) {
              throw StateError(
                'Share staging path unavailable for $displayFileName',
              );
            }
            stagedVideoPath = targetPath;
            await runNativeRustOffload(
              _buildScrubVideoLocationOnlyFileTask(trimmedPath, targetPath),
              interactive: false,
            );
          case ShareMetadataPolicy.stripAll:
            stagedVideoPath =
                await MediaMetadataScrubber.stageScrubbedVideoFileForShare(
                  sourcePath: trimmedPath,
                  displayFileName: displayFileName,
                );
        }
      }
      final shared = await const NativeShareService().shareFiles(
        paths: <String>[stagedVideoPath],
        displayNames: <String>[displayFileName],
      );
      if (shared) {
        _scheduleDeferredStagedShareCleanup(stagedVideoPath);
      } else {
        await _recipeIo.copyTextToClipboard(stagedVideoPath);
      }
      return shared;
    } on Object catch (err) {
      MediaMetadataScrubber.deleteStagedShareFileQuietly(stagedVideoPath);
      _reportIoError('shareVideo($clipId)', err);
      return false;
    }
  }

  /// Shares ONLY the single active video clip (`developedVideoPath ?? videoFilePath`)
  /// via temporary share staging / native Share Sheet with ZERO write to DCIM/Photos
  /// and ZERO `.xmp` sidecar attachment.
  Future<bool> shareSelectedVideoClip() async {
    final clip = _currentState.selectedVideoClip;
    if (clip == null || clip.fileStatus != VideoClipFileStatus.recorded) {
      return false;
    }
    final activePath = clip.playbackPath.trim();
    if (activePath.isEmpty) {
      return false;
    }
    final lowerPath = activePath.toLowerCase();
    final String videoExtension;
    if (lowerPath.endsWith(AppConstants.movFileExtension)) {
      videoExtension = AppConstants.movFileExtension;
    } else if (lowerPath.endsWith(AppConstants.webmFileExtension)) {
      videoExtension = AppConstants.webmFileExtension;
    } else if (lowerPath.endsWith(AppConstants.mkvFileExtension)) {
      videoExtension = AppConstants.mkvFileExtension;
    } else {
      videoExtension = AppConstants.mp4FileExtension;
    }
    final cleanVideoFileName =
        '${AppConstants.safeFileStem(clip.effectiveExportBasename)}$videoExtension';
    return _shareSingleVideoFile(
      sourcePath: activePath,
      clipId: clip.id,
      displayFileName: cleanVideoFileName,
    );
  }
}
