part of 'filmic_controller.dart';

const String _memoryRollUriPrefix = 'mem://';
const String _memoryRollFullUriPrefix = 'memory://';
const String _quicktimeMovExtension = '.mov';
const String _quicktimeVideoMimeType = 'video/quicktime';
const String _mp4VideoMimeType = 'video/mp4';

/// Provider for the persistent Darkroom roll in the app's real storage.
final captureRollStoreProvider = Provider<CaptureRollStore>((ref) {
  final worker = ref.watch(filmicCaptureWorkerProvider);
  return CaptureRollStore(
    blobs: openCaptureRollBlobs(ref.watch(storageLocationsProvider)),
    bridge: ref.watch(filmicBridgeServiceProvider),
    developUngradedPreview:
        ({
          required Uint8List bytes,
          required bool isDng,
          required FilmRecipe recipe,
        }) => isDng
        ? worker.developDngFileBytes(
            dngBytes: bytes,
            recipe: recipe,
            stockId: null,
            jpegQuality: AppConstants.livePreviewJpegQuality,
          )
        : worker.developEncodedPhoto(
            encodedBytes: bytes,
            recipe: recipe,
            stockId: null,
            jpegQuality: AppConstants.livePreviewJpegQuality,
          ),
  );
});

/// Frame numbering, capture recording, roll persistence, and system library
/// auto-save for [FilmicStudioController].
extension FilmicStudioControllerRollX on FilmicStudioController {
  int _resolveCaptureFrameNumber(int? preallocatedFrameNumber) {
    if (preallocatedFrameNumber == null) {
      final assigned = _captureCounter;
      _captureCounter += 1;
      if (_rollRestoreGate != null) {
        _unshiftedPreRestoreNumbers.add(assigned);
      }
      return assigned;
    }
    if (_rollRestoreGate != null) {
      _unshiftedPreRestoreNumbers.remove(preallocatedFrameNumber);
      return preallocatedFrameNumber;
    }
    final adjustedNumber =
        (_unshiftedPreRestoreNumbers.remove(preallocatedFrameNumber) &&
            _preRestoreFrameOffset > 0)
        ? preallocatedFrameNumber + _preRestoreFrameOffset
        : preallocatedFrameNumber;
    final adjustedId = formatRollFrameId(adjustedNumber);
    // A developing placeholder owns its id and is replaced in place by the
    // developed record; only a finished or trashed frame forces a fresh number.
    if (_currentState.capturedRoll.any(
          (r) => r.id == adjustedId && !r.isDeveloping,
        ) ||
        _currentState.trashedRoll.any((r) => r.id == adjustedId)) {
      final assigned = _captureCounter;
      _captureCounter += 1;
      return assigned;
    }
    return adjustedNumber;
  }

  static String? _nonEmptyCameraIdentity(String? value) {
    if (value == null) {
      return null;
    }
    final trimmed = value.trim();
    return trimmed.isEmpty ? null : trimmed;
  }

  bool _isNonFilesystemRollPath(String path) =>
      path.startsWith(_memoryRollUriPrefix) ||
      path.startsWith(_memoryRollFullUriPrefix) ||
      path.startsWith(StorageConstants.indexedDbLocationPrefix);

  /// Writes [record] and its [developed] buffers to the roll store. A storage
  /// failure is reported as a failed capture status naming the frame, never
  /// swallowed.
  Future<void> _persistCapture(
    CapturedFrameRecord record,
    DevelopedPhotoResult developed, {
    bool writeNegativeFile = true,
    bool writeDevelopedJpegFile = true,
    bool writeOriginalJpegFile = true,
    bool hasExternalOriginalJpeg = false,
    Uint8List? originalJpegBytes,
    bool autoSaveToLibrary = true,
    String? pendingPhotoJobId,
  }) {
    if (_cancelledOrTrashedFrameIds.contains(record.id)) {
      if (pendingPhotoJobId != null) {
        return _discardPendingPhotoJob(pendingPhotoJobId, frameId: record.id);
      }
      return SynchronousFuture<void>(null);
    }
    final gate = _rollRestoreGate;
    if (gate != null) {
      final deferredFlush = gate.then((_) {
        final shiftedId = _shiftedRecordIds.remove(record);
        final effectiveRecord = shiftedId != null
            ? record.copyWith(id: shiftedId)
            : record;
        if (_cancelledOrTrashedFrameIds.contains(effectiveRecord.id)) {
          if (pendingPhotoJobId != null) {
            return _discardPendingPhotoJob(
              pendingPhotoJobId,
              frameId: effectiveRecord.id,
            );
          }
          return SynchronousFuture<void>(null);
        }
        final persistFuture = _persistCaptureNow(
          effectiveRecord,
          developed,
          writeNegativeFile: writeNegativeFile,
          writeDevelopedJpegFile: writeDevelopedJpegFile,
          writeOriginalJpegFile: writeOriginalJpegFile,
          hasExternalOriginalJpeg: hasExternalOriginalJpeg,
          originalJpegBytes: originalJpegBytes,
          autoSaveToLibrary: autoSaveToLibrary,
          pendingPhotoJobId: pendingPhotoJobId,
        );
        _trackInFlightCaptureFlush(effectiveRecord.id, persistFuture);
        return persistFuture;
      });
      _trackInFlightCaptureFlush(record.id, deferredFlush);
      return SynchronousFuture<void>(null);
    }
    final shiftedId = _shiftedRecordIds.remove(record);
    final effectiveRecord = shiftedId != null
        ? record.copyWith(id: shiftedId)
        : record;
    final persistFuture = _persistCaptureNow(
      effectiveRecord,
      developed,
      writeNegativeFile: writeNegativeFile,
      writeDevelopedJpegFile: writeDevelopedJpegFile,
      writeOriginalJpegFile: writeOriginalJpegFile,
      hasExternalOriginalJpeg: hasExternalOriginalJpeg,
      originalJpegBytes: originalJpegBytes,
      autoSaveToLibrary: autoSaveToLibrary,
      pendingPhotoJobId: pendingPhotoJobId,
    );
    _trackInFlightCaptureFlush(effectiveRecord.id, persistFuture);
    return persistFuture;
  }

  Future<void> _persistCaptureNow(
    CapturedFrameRecord record,
    DevelopedPhotoResult developed, {
    required bool writeNegativeFile,
    bool writeDevelopedJpegFile = true,
    bool writeOriginalJpegFile = true,
    bool hasExternalOriginalJpeg = false,
    required Uint8List? originalJpegBytes,
    required bool autoSaveToLibrary,
    String? pendingPhotoJobId,
  }) {
    if (_cancelledOrTrashedFrameIds.contains(record.id)) {
      if (pendingPhotoJobId != null) {
        return _discardPendingPhotoJob(pendingPhotoJobId, frameId: record.id);
      }
      return SynchronousFuture<void>(null);
    }
    try {
      final Future<void> prepareWal = pendingPhotoJobId != null
          ? _rollStore.markPendingPhotoCaptureCommitting(
              pendingPhotoJobId,
              record.id,
            )
          : SynchronousFuture<void>(null);
      return prepareWal
          .then(
            (_) => _rollStore.persist(
              record,
              developed,
              writeNegativeFile: writeNegativeFile,
              writeDevelopedJpegFile: writeDevelopedJpegFile,
              writeOriginalJpegFile: writeOriginalJpegFile,
              hasExternalOriginalJpeg: hasExternalOriginalJpeg,
              originalJpegBytes: originalJpegBytes,
            ),
          )
          .then<void>(
            (_) {
              final cur = _currentStateOrNull;
              if (cur == null) {
                return null;
              }
              if (_cancelledOrTrashedFrameIds.contains(record.id)) {
                unawaited(_rollStore.deleteFramePermanently(record.id));
                return pendingPhotoJobId != null
                    ? _discardPendingPhotoJob(
                        pendingPhotoJobId,
                        frameId: record.id,
                      )
                    : null;
              }
              unawaited(refreshStorageBreakdown());
              final isActiveInRoll = cur.capturedRoll.any(
                (r) => r.id == record.id && !r.isTrashed,
              );
              final Future<void> autoSaveFuture =
                  (autoSaveToLibrary &&
                      isActiveInRoll &&
                      !record.isImported &&
                      !cur.filmRollSession.arePreviewsHidden)
                  ? _autoSaveRecordToSystemLibrary(
                      record,
                      cleanJpegBytes: developed.jpegBytes,
                      developedDngBytes: developed.dngBytes,
                    )
                  : SynchronousFuture<void>(null);
              if (pendingPhotoJobId == null) {
                return autoSaveFuture;
              }
              return autoSaveFuture.then<void>((_) {
                if (_session == null || _currentStateOrNull == null) {
                  return SynchronousFuture<void>(null);
                }
                return _completePendingPhotoJob(
                  pendingPhotoJobId,
                  frameId: record.id,
                );
              });
            },
            onError: (Object err, StackTrace st) {
              _reportPersistFailure(record.id, err, st);
            },
          );
    } on Object catch (err, st) {
      _reportPersistFailure(record.id, err, st);
      return SynchronousFuture<void>(null);
    }
  }

  void _reportPersistFailure(String frameId, Object err, [StackTrace? st]) {
    debugPrint(
      'FilmicStudioController: saving $frameId failed: $err${st != null ? "\n$st" : ""}',
    );
    final cur = _currentStateOrNull;
    if (cur == null) {
      return;
    }
    _setState(
      cur.copyWith(
        captureStatus: CaptureStatusFailed(
          errorMessage:
              '$frameId ${StringConstants.rollSaveFailed} ${FilmicErrorSanitizer.sanitize(err)}',
        ),
      ),
    );
  }

  Iterable<String?> _allExistingExportBasenames() sync* {
    final current = _currentStateOrNull;
    if (current == null) {
      return;
    }
    for (final frame in current.capturedRoll) {
      yield frame.exportBasename;
    }
    for (final frame in current.trashedRoll) {
      yield frame.exportBasename;
    }
    for (final clip in current.capturedVideoClips) {
      yield clip.exportBasename;
    }
    for (final clip in current.trashedVideoClips) {
      yield clip.exportBasename;
    }
  }

  ({int? rollNumber, int rollFrameNumber, FilmRollSession updatedSession})
  _advanceRollSessionForCapture(
    int frameNumber, {
    FilmRollSession? baseSession,
  }) {
    final session = baseSession ?? _currentState.filmRollSession;
    final isRollActive = session.phase == FilmRollPhase.active;
    final rollNumber = isRollActive
        ? session.rollNumber
        : (session.rollNumber > 0 ? session.rollNumber : null);
    final rollFrameNumber = isRollActive
        ? (session.exposuresTaken + 1)
        : frameNumber;
    final FilmRollSession updatedSession;
    if (!isRollActive) {
      updatedSession = session;
    } else {
      final nextExposures = session.exposuresTaken + 1;
      if (nextExposures >= session.capacity.exposures) {
        updatedSession = session.copyWith(
          exposuresTaken: nextExposures,
          phase: FilmRollPhase.readyToRewind,
        );
      } else {
        updatedSession = session.copyWith(
          exposuresTaken: nextExposures,
          phase: FilmRollPhase.active,
        );
      }
    }
    return (
      rollNumber: rollNumber,
      rollFrameNumber: rollFrameNumber,
      updatedSession: updatedSession,
    );
  }

  Future<void> _recordCapture({
    required CaptureMode mode,
    required FilmStockPreset stockPreset,
    required FilmRecipe recipe,
    required DevelopedPhotoResult developed,
    required String summary,
    _ShutterInstant? shutterInstant,
    double? shutterSpeedOverride,
    PhotoFileFormat? photoFormatOverride,
    FilmRecipe? baseRecipe,
    int? preallocatedFrameNumber,
    RawMetadataInfo? rawMetadata,
    String? cameraMake,
    String? cameraModel,
    GpsCoordinates? gpsOverride,
    HardwareCameraCaptureTier? captureTier,
    String? fallbackReason,
    CaptureOrientation? captureOrientation,
    Uint8List? originalJpegBytes,
    double? cropFactor,
    double? lensFocalMm,
    double? lensApertureF,
    bool isImported = false,
    bool hasUnsavedEdits = false,
    bool autoSaveToLibrary = true,
    String? pendingPhotoJobId,
    PendingPhotoCaptureEntry? pendingMetadata,
  }) {
    if (_session == null) {
      return SynchronousFuture<void>(null);
    }
    final frameNumber = _resolveCaptureFrameNumber(preallocatedFrameNumber);
    final frameId = formatRollFrameId(frameNumber);
    if (_isFrameCancelledOrTrashed(frameId)) {
      _rollbackReservedExposureForFrame(preallocatedFrameNumber);
      _removeProvisionalCaptureOnErrorOrCancel(frameId);
      if (pendingPhotoJobId != null) {
        return _discardPendingPhotoJob(pendingPhotoJobId, frameId: frameId);
      }
      return SynchronousFuture<void>(null);
    }
    final current = _currentState;
    final session = current.filmRollSession;
    final reserved = (!isImported && preallocatedFrameNumber != null)
        ? _reservedRollExposures.remove(preallocatedFrameNumber)
        : null;
    final (:rollNumber, :rollFrameNumber, :updatedSession) = isImported
        ? (
            rollNumber: session.rollNumber > 0 ? session.rollNumber : null,
            rollFrameNumber: frameNumber,
            updatedSession: session,
          )
        : (reserved != null && reserved.trySettle()
              ? (
                  rollNumber: reserved.rollNumber,
                  rollFrameNumber: reserved.rollFrameNumber,
                  updatedSession: session,
                )
              : _advanceRollSessionForCapture(frameNumber));
    final effectiveShutter = _resolveShutterInstantForFrame(
      frameId,
      shutterInstant,
    );
    final capturedAt = effectiveShutter.instant.toUtc();
    final exportBasename = FmcMediaNaming.nextUniqueBasenameFromTimestamp(
      effectiveShutter.timestamp,
      _allExistingExportBasenames(),
    );
    final effectivePhotoFormat =
        photoFormatOverride ??
        pendingMetadata?.photoFormat ??
        current.photoFileFormat;
    final tierPrefix = captureTier != null
        ? '${captureTier.code}${StringConstants.readoutSeparator}'
        : '';
    final resolvedApertureF = isImported
        ? lensApertureF
        : (lensApertureF ?? current.activeLensApertureF);
    final resolvedGps = isImported
        ? gpsOverride
        : (gpsOverride ??
              pendingMetadata?.finishing.gps ??
              (current.gpsTaggingMode == GpsTaggingMode.on &&
                      current.gpsFixStatus == GpsFixStatus.locked
                  ? current.lastGpsCoordinates
                  : null));
    final record = CapturedFrameRecord(
      id: frameId,
      timestampIso:
          '$tierPrefix${mode.code}${StringConstants.readoutSeparator}'
          '${stockPreset.code}${StringConstants.readoutSeparator}'
          '${StringConstants.isoPrefix}${recipe.iso}',
      captureMode: mode,
      stockPreset: stockPreset,
      recipeSnapshot: recipe,
      baseRecipeSnapshot: baseRecipe ?? stockPreset.recipe,
      developed: DevelopedFrameSummary.of(developed),
      shutterSpeedS:
          shutterSpeedOverride ??
          pendingMetadata?.shutterSpeedS ??
          current.shutterSpeedS,
      focusDistanceM: pendingMetadata?.focusDistanceM ?? current.focusDistanceM,
      lensFocalMm: isImported
          ? (lensFocalMm ?? 0.0)
          : (lensFocalMm ?? current.effectiveLensFocalMm),
      hasCalibratedFocalLength: isImported
          ? (lensFocalMm != null && lensFocalMm > 0.0)
          : (pendingMetadata?.hasCalibratedFocalLength ??
                current.hasCalibratedFocalLength),
      lensApertureF: resolvedApertureF,
      cropFactor:
          cropFactor ??
          (isImported
              ? LayoutConstants.unscaledCropFactor
              : current.effectiveViewfinderCropFactor),
      capturedAt: capturedAt,
      utcOffsetMinutes: effectiveShutter.timestamp.utcOffsetMinutes,
      cameraMake:
          _nonEmptyCameraIdentity(cameraMake) ??
          _nonEmptyCameraIdentity(rawMetadata?.make),
      cameraModel:
          _nonEmptyCameraIdentity(cameraModel) ??
          _nonEmptyCameraIdentity(rawMetadata?.model),
      rawMetadata: rawMetadata,
      captureTier: captureTier,
      fallbackReason: fallbackReason,
      captureOrientation:
          captureOrientation ??
          (isImported ? CaptureOrientation.deg0 : current.captureOrientation),
      rollNumber: rollNumber,
      rollFrameNumber: rollFrameNumber,
      pushPullStop: pendingMetadata?.pushPullStop ?? current.activePushPullStop,
      gps: resolvedGps,
      exportBasename: exportBasename,
      hasUnsavedEdits: hasUnsavedEdits || kIsWeb,
      isImported: isImported,
      photoFormat: effectivePhotoFormat,
      savedCubeLutId: isImported
          ? null
          : (pendingMetadata != null
                ? pendingMetadata.savedCubeLutId
                : current.activeSavedCubeLutId),
      customLutMixStrength: isImported
          ? null
          : (pendingMetadata != null
                ? pendingMetadata.customLutMixStrength
                : ((current.activeSavedCubeLutId != null ||
                          current.customLutSummary != null)
                      ? current.proStudioPrefs.customLutMixStrength
                      : null)),
    );
    _commitCapturedRecordToState(
      record: record,
      updatedSession: updatedSession,
      rawMetadata: rawMetadata,
      summary: summary,
      processingTimeMs: developed.processingTimeMs,
    );
    final persistCaptureFuture = _persistCapture(
      record,
      developed,
      originalJpegBytes: originalJpegBytes,
      autoSaveToLibrary: autoSaveToLibrary,
      pendingPhotoJobId: pendingPhotoJobId,
    );
    if (!identical(updatedSession, session) ||
        (reserved?.didAdvanceActiveRoll ?? false)) {
      return persistCaptureFuture.then(
        (_) => _rollStore.persistRollSession(updatedSession),
      );
    }
    return persistCaptureFuture;
  }

  /// Schedules persistence of the camera's active film stock and recipe to
  /// `camera_session.json`, coalescing rapid slider updates over
  /// [AppConstants.cameraSessionPersistDebounceMs] (bypassing the timer in
  /// synchronous test mode so tests stay deterministic).
  void _persistActiveCameraSession() {
    if (_session == null || _currentStateOrNull == null) {
      return;
    }
    _hasDirtyCameraSession = true;
    if (_captureWorker.runsSynchronouslyInTests) {
      unawaited(flushPersistedCameraSession());
      return;
    }
    _cameraSessionPersistDebounceTimer?.cancel();
    _cameraSessionPersistDebounceTimer = Timer(
      const Duration(milliseconds: AppConstants.cameraSessionPersistDebounceMs),
      () => unawaited(flushPersistedCameraSession()),
    );
  }

  /// Cancels any pending camera-session debounce timer and immediately writes
  /// the latest dirty `camera_session.json` snapshot to storage.
  Future<void> flushPersistedCameraSession() {
    _cameraSessionPersistDebounceTimer?.cancel();
    _cameraSessionPersistDebounceTimer = null;
    if (!_hasDirtyCameraSession || _session == null) {
      return SynchronousFuture<void>(null);
    }
    final current = _currentStateOrNull ?? _lastCommittedState;
    if (current == null) {
      return SynchronousFuture<void>(null);
    }
    _hasDirtyCameraSession = false;
    final stockId = _effectivePersistedStockId(current);
    final recipe = _effectivePersistedRecipe(current);
    final pushPullStop = _effectivePersistedPushPullStop(current);
    return _rollStore
        .persistCameraSession(
          PersistedCameraSession(
            activeStockId: stockId,
            activeRecipe: recipe,
            activePushPullStop: pushPullStop,
            showLevelIndicator: current.showLevelIndicator,
            autoExposureGuardrails: current.autoExposureGuardrails,
            photoFrameConfig: current.photoFrameConfig,
          ),
        )
        .then<void>(
          (_) {},
          onError: (Object err, StackTrace st) {
            debugPrint(
              'FilmicStudioController: persistCameraSession failed: $err\n$st',
            );
          },
        );
  }

  void _markCaptureSavedInRollState(
    String frameId, {
    String? savedJpegUri,
    String? savedDngUri,
    String? savedPhotosUri,
    int? savedRecipeHash,
    bool? hasUnsavedEdits,
  }) {
    final current = _currentStateOrNull;
    if (current == null) {
      return;
    }
    final idx = current.capturedRoll.indexWhere((r) => r.id == frameId);
    if (idx < 0) {
      return;
    }
    final updated = current.capturedRoll[idx].copyWith(
      savedJpegLibraryUri: savedJpegUri,
      savedDngLibraryUri: savedDngUri,
      savedPhotosLibraryUri: savedPhotosUri,
      savedRecipeHash: savedRecipeHash,
      hasUnsavedEdits: hasUnsavedEdits,
    );
    final updatedRoll = List<CapturedFrameRecord>.of(current.capturedRoll)
      ..[idx] = updated;
    _setState(current.copyWith(capturedRoll: updatedRoll));
    unawaited(_rollStore.updateFrameSaveMetadata(updated));
  }

  /// Automatically saves a developed photo capture to the system camera roll / disk.
  Future<void> _autoSaveRecordToSystemLibrary(
    CapturedFrameRecord record, {
    Uint8List? cleanJpegBytes,
    Uint8List? developedDngBytes,
  }) async {
    final cur = _currentStateOrNull;
    if (cur == null ||
        _isFrameCancelledOrTrashed(record.id) ||
        !cur.capturedRoll.any((r) => r.id == record.id && !r.isTrashed)) {
      return;
    }
    if (kIsWeb) {
      if (cur.webAutoDownloadCaptures && !record.isRawOnly) {
        await saveCaptureToLibraryById(record.id);
      }
      return;
    }
    final safeStem = AppConstants.safeFileStem(record.effectiveExportBasename);
    final includeRawDng =
        cur.saveRawDngToLibrary &&
        (record.developed.hasNegative ||
            (developedDngBytes != null && developedDngBytes.isNotEmpty));
    final savePaths = await _rollStore.loadSavePaths(
      record.id,
      hasNegative: includeRawDng,
      photoFormat: record.photoFormat,
    );
    final fileBackedPaths = _fileBackedCapturePaths[record.id];
    var effectiveJpegPath = savePaths?.jpegPath ?? fileBackedPaths?.jpegPath;
    Uint8List? framedBytes;
    try {
      if (frameConfigForCapture(record).isEnabled) {
        final rawJpeg = (cleanJpegBytes != null && cleanJpegBytes.isNotEmpty)
            ? cleanJpegBytes
            : await _rollStore.readDevelopedJpeg(record.id);
        framedBytes = await _encodeBorderedExportJpeg(record, rawJpeg);
        effectiveJpegPath = null;
      }
      final effectiveDngPath = includeRawDng
          ? (savePaths?.dngPath ?? fileBackedPaths?.dngPath)
          : null;
      final effectiveDngBytes = (includeRawDng && effectiveDngPath == null)
          ? (developedDngBytes ?? await _rollStore.readNegative(record.id))
          : null;
      final effectiveJpegBytes = effectiveJpegPath == null
          ? (framedBytes ??
                (cleanJpegBytes != null && cleanJpegBytes.isNotEmpty
                    ? cleanJpegBytes
                    : await _rollStore.readDevelopedJpeg(record.id)))
          : null;
      if (_isFrameCancelledOrTrashed(record.id) ||
          !(_currentStateOrNull?.capturedRoll.any(
                (r) => r.id == record.id && !r.isTrashed,
              ) ??
              false)) {
        return;
      }
      final result = await _systemPhotoLibraryService.saveCaptureWithMetadata(
        basename: safeStem,
        stem: safeStem,
        jpegPath: effectiveJpegPath,
        dngPath: effectiveDngPath,
        jpegBytes: effectiveJpegBytes,
        dngBytes: effectiveDngBytes,
        photoFormat: record.photoFormat,
        capturedAtEpochMs: record.capturedAt?.millisecondsSinceEpoch,
      );
      if (result.saved) {
        if (result.savedPhotosLocation != null &&
            result.savedPhotosLocation!.isNotEmpty) {
          _sessionPhotosLibraryUris[record.id] = result.savedPhotosLocation!;
        }
        final savedUri = result.savedJpegLocation ?? result.destinationFolder;
        _markCaptureSavedInRollState(
          record.id,
          savedJpegUri: savedUri,
          savedDngUri: result.savedDngLocation,
          savedPhotosUri: result.savedPhotosLocation,
          savedRecipeHash: _bridge.toJson(record.recipeSnapshot).hashCode,
          hasUnsavedEdits: false,
        );
      }
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: auto-save photo $safeStem to system library failed: $err',
      );
    }
  }

  /// Automatically saves a recorded or developed video clip to the system camera roll / disk.
  Future<String?> _autoSaveVideoClipToSystemLibrary(
    VideoRollItem clip, {
    String? filePathOverride,
  }) {
    final session = _session;
    if (kIsWeb ||
        session == null ||
        clip.fileStatus != VideoClipFileStatus.recorded ||
        !(_currentStateOrNull?.capturedVideoClips.any(
              (c) => c.id == clip.id && !c.isTrashed,
            ) ??
            false)) {
      return SynchronousFuture<String?>(null);
    }
    final targetPath =
        filePathOverride ?? clip.developedVideoPath ?? clip.videoFilePath;
    if (targetPath.trim().isEmpty) {
      return SynchronousFuture<String?>(null);
    }
    final existing = _inFlightVideoLibraryAutoSavesByClipId[clip.id];
    if (existing != null && existing.targetPath == targetPath) {
      return existing.future;
    }
    late final Future<String?> future;
    bool isSuperseded() => !identical(
      _inFlightVideoLibraryAutoSavesByClipId[clip.id]?.future,
      future,
    );
    future =
        (existing != null
                ? existing.future.then((_) {
                    if (!identical(_session, session)) {
                      return null;
                    }
                    final latest = _currentStateOrNull?.capturedVideoClips
                        .where((c) => c.id == clip.id && !c.isTrashed)
                        .firstOrNull;
                    if (latest == null ||
                        !latest.pendingLibraryAutoSave ||
                        _currentState.filmRollSession.arePreviewsHidden) {
                      return null;
                    }
                    return _autoSaveVideoClipToSystemLibraryImpl(
                      latest,
                      targetPath: targetPath,
                      session: session,
                      isSuperseded: isSuperseded,
                    );
                  })
                : _autoSaveVideoClipToSystemLibraryImpl(
                    clip,
                    targetPath: targetPath,
                    session: session,
                    isSuperseded: isSuperseded,
                  ))
            .whenComplete(() {
              if (identical(
                _inFlightVideoLibraryAutoSavesByClipId[clip.id]?.future,
                future,
              )) {
                _inFlightVideoLibraryAutoSavesByClipId.remove(clip.id);
              }
            });
    _inFlightVideoLibraryAutoSavesByClipId[clip.id] = (
      targetPath: targetPath,
      future: future,
    );
    return future;
  }

  static bool _hasVideoClipEditedSinceAutoSaveStart(
    VideoRollItem current,
    VideoRollItem started,
  ) =>
      !identical(current.recipeSnapshot, started.recipeSnapshot) ||
      current.stockId != started.stockId ||
      current.savedCubeLutId != started.savedCubeLutId ||
      current.customLutMixStrength != started.customLutMixStrength ||
      !identical(current.gradeKeyframes, started.gradeKeyframes) ||
      current.trimStartMs != started.trimStartMs ||
      current.trimEndMs != started.trimEndMs ||
      current.playbackSpeed != started.playbackSpeed ||
      current.cropZoom != started.cropZoom ||
      current.panX != started.panX ||
      current.panY != started.panY ||
      current.capturedAt != started.capturedAt ||
      current.utcOffsetMinutes != started.utcOffsetMinutes ||
      current.userCaption != started.userCaption ||
      current.gps != started.gps ||
      current.effectiveExportBasename != started.effectiveExportBasename ||
      (current.hasUnsavedEdits && !started.hasUnsavedEdits);

  Future<String?> _autoSaveVideoClipToSystemLibraryImpl(
    VideoRollItem clip, {
    required String targetPath,
    required Object session,
    required bool Function() isSuperseded,
  }) async {
    final safeStem = AppConstants.safeFileStem(clip.effectiveExportBasename);
    final mimeType = targetPath.toLowerCase().endsWith(_quicktimeMovExtension)
        ? _quicktimeVideoMimeType
        : _mp4VideoMimeType;
    try {
      final result = await _systemPhotoLibraryService.saveVideoWithMetadata(
        basename: safeStem,
        stem: safeStem,
        videoPath: targetPath,
        mimeType: mimeType,
        replaceVideoUri: clip.savedVideoLibraryUri,
        capturedAtEpochMs: clip.capturedAt.millisecondsSinceEpoch,
      );
      if (!identical(_session, session)) {
        return null;
      }
      final liveClip = _currentStateOrNull?.capturedVideoClips
          .where((c) => c.id == clip.id)
          .firstOrNull;
      final exportCancelledOrTrashed =
          liveClip == null ||
          liveClip.isTrashed ||
          (!liveClip.pendingLibraryAutoSave &&
              liveClip.savedVideoLibraryUri == null &&
              clip.pendingLibraryAutoSave);
      if (exportCancelledOrTrashed) {
        return null;
      }
      final savedUri = result.savedVideoLocation ?? result.destinationFolder;
      if (result.savedPhotosLocation != null &&
          result.savedPhotosLocation!.isNotEmpty) {
        _sessionPhotosLibraryUris[clip.id] = result.savedPhotosLocation!;
      }
      if (result.saved && savedUri.isNotEmpty) {
        _updateVideoClip(clip.id, (c) {
          if (c.isTrashed ||
              (!c.pendingLibraryAutoSave &&
                  c.savedVideoLibraryUri == null &&
                  clip.pendingLibraryAutoSave)) {
            return c;
          }
          final hasNewerPendingWork =
              isSuperseded() ||
              c.pendingDevelopJobId != null ||
              (c.developedVideoPath ?? c.videoFilePath) != targetPath;
          final editedWhileSaving = _hasVideoClipEditedSinceAutoSaveStart(
            c,
            clip,
          );
          final keepPendingAutoSave =
              hasNewerPendingWork && c.pendingLibraryAutoSave;
          return c.copyWith(
            savedVideoLibraryUri: savedUri,
            pendingLibraryAutoSave: keepPendingAutoSave,
            hasUnsavedEdits:
                keepPendingAutoSave ||
                (c.hasUnsavedEdits &&
                    (hasNewerPendingWork || editedWhileSaving)),
          );
        });
        if (_currentStateOrNull != null) {
          await _rollStore.persistVideoRoll(_currentState.capturedVideoClips);
        }
      }
      return savedUri;
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: auto-save video $safeStem to system library failed: $err',
      );
      return null;
    }
  }

  Future<Uint8List?> _tryReadOptionalBinaryFile(String? path) => path != null
      ? _recipeIo.tryReadBinaryFileAsync(path)
      : SynchronousFuture<Uint8List?>(null);

  void _replaceRollRecordIfPresent(CapturedFrameRecord updatedRecord) {
    final current = _currentStateOrNull;
    if (current == null) {
      return;
    }
    final idx = current.capturedRoll.indexWhere(
      (r) => r.id == updatedRecord.id,
    );
    if (idx < 0) {
      return;
    }
    final updatedRoll = List<CapturedFrameRecord>.of(current.capturedRoll)
      ..[idx] = updatedRecord;
    _runWithImplicitRedevelopSuppressed(() {
      _setState(current.copyWith(capturedRoll: updatedRoll));
    });
  }

  /// Resolves the shutter-release [_ShutterInstant] for [frameId], preferring
  /// an explicit [shutterInstant], falling back to a provisional developing
  /// record's release instant when present, and otherwise snapshotting `_clockNow()`.
  _ShutterInstant _resolveShutterInstantForFrame(
    String frameId,
    _ShutterInstant? shutterInstant,
  ) {
    if (shutterInstant != null) {
      return shutterInstant;
    }
    for (final r in _currentState.capturedRoll) {
      if (r.id == frameId && r.isDeveloping && r.capturedAt != null) {
        final instant = r.capturedAt!.toUtc();
        return (
          instant: instant,
          timestamp: FmcMediaNaming.captureTimestampFrom(
            instant,
            utcOffsetMinutes: r.utcOffsetMinutes,
          ),
        );
      }
    }
    return _snapshotShutterInstant();
  }

  /// Records a file-developed capture into the Darkroom roll without reading
  /// full-resolution JPEG or DNG buffers into Dart memory.
  void _recordDevelopedFileCapture({
    required CaptureMode mode,
    required FilmStockPreset stockPreset,
    required FilmRecipe recipe,
    required DevelopedCaptureFile developedFile,
    required String? negativePath,
    required HardwareCameraCaptureTier captureTier,
    required CaptureOrientation captureOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required String summary,
    _ShutterInstant? shutterInstant,
    PhotoFileFormat? photoFormatOverride,
    FilmRecipe? baseRecipe,
    int? preallocatedFrameNumber,
    String? fallbackReason,
    String? originalJpegPath,
    String? cameraMake,
    String? cameraModel,
    String? pendingPhotoJobId,
    PendingPhotoCaptureEntry? pendingMetadata,
  }) {
    final manifest = developedFile.manifest;
    if (_session == null) {
      return;
    }
    final frameNumber = _resolveCaptureFrameNumber(preallocatedFrameNumber);
    final frameId = formatRollFrameId(frameNumber);
    if (_isFrameCancelledOrTrashed(frameId)) {
      _rollbackReservedExposureForFrame(preallocatedFrameNumber);
      if (pendingPhotoJobId != null) {
        unawaited(_discardPendingPhotoJob(pendingPhotoJobId, frameId: frameId));
      }
      _deleteTempCaptureFiles(<String?>[
        developedFile.outputJpegPath,
        negativePath,
        originalJpegPath,
      ]);
      _removeProvisionalCaptureOnErrorOrCancel(frameId);
      return;
    }
    final session = _currentState.filmRollSession;
    final reserved = preallocatedFrameNumber != null
        ? _reservedRollExposures.remove(preallocatedFrameNumber)
        : null;
    final (
      :rollNumber,
      :rollFrameNumber,
      :updatedSession,
    ) = (reserved != null && reserved.trySettle())
        ? (
            rollNumber: reserved.rollNumber,
            rollFrameNumber: reserved.rollFrameNumber,
            updatedSession: session,
          )
        : _advanceRollSessionForCapture(frameNumber);
    final record = _buildDevelopedFrameRecord(
      frameId: frameId,
      mode: mode,
      stockPreset: stockPreset,
      recipe: recipe,
      baseRecipe: baseRecipe ?? stockPreset.recipe,
      developedFile: developedFile,
      negativePath: negativePath,
      captureTier: captureTier,
      captureOrientation: captureOrientation,
      snapshottedOptics: snapshottedOptics,
      shutterInstant: shutterInstant,
      photoFormatOverride: photoFormatOverride ?? pendingMetadata?.photoFormat,
      fallbackReason: fallbackReason,
      cameraMake: cameraMake,
      cameraModel: cameraModel,
      rollNumber: rollNumber,
      rollFrameNumber: rollFrameNumber,
      pendingMetadata: pendingMetadata,
    );
    _commitCapturedRecordToState(
      record: record,
      updatedSession: updatedSession,
      rawMetadata: manifest.rawMetadata,
      summary: summary,
      processingTimeMs: manifest.processingTimeMs,
    );
    _fileBackedCapturePaths[frameId] = (
      jpegPath: developedFile.outputJpegPath,
      dngPath: negativePath,
      originalJpegPath: originalJpegPath,
    );

    _persistDevelopedFileRoll(
      frameId: frameId,
      record: record,
      manifest: manifest,
      developedFile: developedFile,
      negativePath: negativePath,
      originalJpegPath: originalJpegPath,
      persistRollSession:
          !identical(updatedSession, session) ||
          (reserved?.didAdvanceActiveRoll ?? false),
      updatedSession: updatedSession,
      pendingPhotoJobId: pendingPhotoJobId,
    );
  }
}
