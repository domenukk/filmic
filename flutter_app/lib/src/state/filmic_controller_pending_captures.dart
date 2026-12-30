part of 'filmic_controller.dart';

const String _pendingPhotoRecoveryBatchFlushKey = '__pending_photo_recovery__';
const String _pendingDngDefaultExtension = 'dng';
const String _pendingJpegDefaultExtension = 'jpg';
const String _pendingBlobDefaultExtension = 'bin';

final class _StagedFilePendingCapture {
  const _StagedFilePendingCapture({
    required this.jobId,
    required this.stagedInputPaths,
    required this.outputPhotoPath,
    required this.outputDngPath,
    required this.negativePath,
    required this.originalJpegPath,
  });

  final String jobId;
  final List<String> stagedInputPaths;
  final String outputPhotoPath;
  final String? outputDngPath;
  final String? negativePath;
  final String? originalJpegPath;
}

/// Crash-safe durable pending photo capture WAL staging, cancellation cleanup,
/// and damaged-entry surfacing for [FilmicStudioController].
extension FilmicStudioControllerPendingCapturesX on FilmicStudioController {
  String _nextPendingPhotoJobId() {
    final nowMs = _clockNow().toUtc().millisecondsSinceEpoch;
    _pendingPhotoJobSequence += 1;
    return '${StorageConstants.pendingCaptureJobIdPrefix}'
        '${nowMs}_$_pendingPhotoJobSequence';
  }

  static String _resolveStagedFileExtension(
    String sourcePath, {
    required HardwareCameraCaptureTier captureTier,
  }) {
    final normalized = normalizeStoragePathSeparators(sourcePath);
    final lastSlash = normalized.lastIndexOf(StorageConstants.rollKeySeparator);
    final fileName = lastSlash >= 0
        ? normalized.substring(lastSlash + 1)
        : normalized;
    final lastDot = fileName.lastIndexOf('.');
    if (lastDot > 0 && lastDot + 1 < fileName.length) {
      final candidate = fileName.substring(lastDot + 1).toLowerCase();
      if (candidate.isNotEmpty &&
          candidate.length <= 6 &&
          RegExp(r'^[a-z0-9]+$').hasMatch(candidate)) {
        return candidate;
      }
    }
    return captureTier == HardwareCameraCaptureTier.hardwareJpegFallback
        ? _pendingJpegDefaultExtension
        : _pendingDngDefaultExtension;
  }

  bool _isPendingCapturePath(String? filePath) {
    if (filePath == null || filePath.isEmpty) {
      return false;
    }
    final pendingRoot = _rollStore.describePendingCaptureKey(
      StorageConstants.pendingCapturesSubdir,
    );
    if (pendingRoot.isEmpty || _isNonFilesystemRollPath(pendingRoot)) {
      return false;
    }
    final normFile = normalizeStoragePathSeparators(filePath);
    final normRoot = normalizeStoragePathSeparators(pendingRoot);
    return normFile == normRoot ||
        normFile.startsWith('$normRoot${StorageConstants.rollKeySeparator}');
  }

  PendingPhotoCaptureEntry _buildPendingPhotoCaptureEntry({
    required String jobId,
    required String frameId,
    required int frameNumber,
    required PendingCaptureStorageKind storageKind,
    required List<String> inputBlobKeys,
    required bool mergeInputs,
    required CaptureMode mode,
    required CaptureMode recordedMode,
    required HardwareCameraCaptureTier captureTier,
    required FilmStockId stockId,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required CaptureFinishing finishing,
    required CaptureOrientation captureOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required _ShutterInstant shutterInstant,
    required PhotoFileFormat photoFormat,
    required int photoQuality,
    required String cameraMake,
    required String cameraModel,
    String? fallbackReason,
    int? autoLoadedRollNumber,
    bool isInMemoryTiff = false,
    int sensorWidth = 0,
    int sensorHeight = 0,
    MultiExposureBlendMode? multiExposureBlendMode,
    bool multiExposureAutoEv = false,
  }) {
    final cur = _currentState;
    final reserved = _reservedRollExposures[frameNumber];
    final rollNumber =
        reserved?.rollNumber ??
        (cur.filmRollSession.rollNumber > 0
            ? cur.filmRollSession.rollNumber
            : null);
    final rollFrameNumber = reserved?.rollFrameNumber ?? frameNumber;
    final rollExposureAlreadyReserved = reserved?.didAdvanceActiveRoll ?? false;
    final activeLutId = cur.activeSavedCubeLutId;
    final lutMix = (activeLutId != null || cur.customLutSummary != null)
        ? cur.proStudioPrefs.customLutMixStrength
        : null;
    return PendingPhotoCaptureEntry(
      jobId: jobId,
      frameId: frameId,
      storageKind: storageKind,
      inputBlobKeys: List<String>.unmodifiable(inputBlobKeys),
      mergeInputs: mergeInputs,
      mode: mode,
      recordedMode: recordedMode,
      captureTier: captureTier,
      stockId: stockId,
      effectiveRecipeJson: _bridge.toJson(effectiveRecipe),
      baseRecipeJson: _bridge.toJson(baseRecipe),
      finishing: finishing,
      captureOrientation: captureOrientation,
      lensFocalMm: snapshottedOptics.focalMm,
      lensApertureF: snapshottedOptics.apertureF,
      cropFactor: snapshottedOptics.cropFactor,
      shutterSpeedS: cur.shutterSpeedS,
      focusDistanceM: cur.focusDistanceM,
      hasCalibratedFocalLength: cur.hasCalibratedFocalLength,
      pushPullStop: cur.activePushPullStop,
      capturedAtEpochMs: shutterInstant.instant.toUtc().millisecondsSinceEpoch,
      utcOffsetMinutes: shutterInstant.timestamp.utcOffsetMinutes,
      photoFormat: photoFormat,
      photoQuality: photoQuality,
      cameraMake: cameraMake,
      cameraModel: cameraModel,
      fallbackReason: fallbackReason,
      rollNumber: rollNumber,
      rollFrameNumber: rollFrameNumber,
      rollExposureAlreadyReserved: rollExposureAlreadyReserved,
      autoLoadedRollNumber: autoLoadedRollNumber,
      savedCubeLutId: activeLutId,
      customLutMixStrength: lutMix,
      isInMemoryTiff: isInMemoryTiff,
      sensorWidth: sensorWidth,
      sensorHeight: sensorHeight,
      multiExposureBlendMode: multiExposureBlendMode,
      multiExposureAutoEv: multiExposureAutoEv,
      createdAtEpochMs: _clockNow().toUtc().millisecondsSinceEpoch,
    );
  }

  /// Promotes file-backed capture inputs into durable `roll/pending_captures/<jobId>/`
  /// and writes `pending_captures_index.json` BEFORE enqueuing onto `_captureQueue`.
  ///
  /// Returns `null` when roll storage is non-filesystem (e.g. in-memory test blobs).
  Future<_StagedFilePendingCapture?> _stageFileCaptureIntoPendingJournal({
    required int frameNumber,
    required List<String> orderedInputPaths,
    required bool mergeInputs,
    required CaptureMode mode,
    required CaptureMode recordedMode,
    required HardwareCameraCaptureTier captureTier,
    required FilmStockId stockId,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required CaptureFinishing finishing,
    required CaptureOrientation captureOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required _ShutterInstant shutterInstant,
    required PhotoFileFormat photoFormat,
    required int photoQuality,
    required String cameraMake,
    required String cameraModel,
    String? fallbackReason,
    int? autoLoadedRollNumber,
  }) async {
    if (orderedInputPaths.isEmpty) {
      return null;
    }
    final worker = _captureWorker;
    final NativeRollFileCopier fileCopier;
    if (worker case final NativeRollFileCopier copier) {
      fileCopier = copier;
    } else {
      return null;
    }
    final probePath = _rollStore.describePendingCaptureKey(
      StorageConstants.pendingCapturesIndexFileName,
    );
    if (_isNonFilesystemRollPath(probePath)) {
      return null;
    }
    final jobId = _nextPendingPhotoJobId();
    final inputBlobKeys = <String>[];
    final stagedInputPaths = <String>[];
    try {
      for (var i = 0; i < orderedInputPaths.length; i++) {
        final srcPath = orderedInputPaths[i];
        final ext = _resolveStagedFileExtension(
          srcPath,
          captureTier: captureTier,
        );
        final key = PendingPhotoCaptureIndexCodec.inputBlobKey(jobId, i, ext);
        final dstPath = _rollStore.describePendingCaptureKey(key);
        final transferred = _isTemporaryCaptureCachePath(srcPath)
            ? await fileCopier.moveFileAtomically(
                sourcePath: srcPath,
                destinationPath: dstPath,
              )
            : await fileCopier.copyFileAtomically(
                sourcePath: srcPath,
                destinationPath: dstPath,
              );
        if (!transferred) {
          throw StateError('Failed staging pending capture input: $srcPath');
        }
        inputBlobKeys.add(key);
        stagedInputPaths.add(dstPath);
      }
      final prePersistFrameId = _peekProvisionalFrameId(frameNumber);
      final entry = _buildPendingPhotoCaptureEntry(
        jobId: jobId,
        frameId: prePersistFrameId,
        frameNumber: frameNumber,
        storageKind: PendingCaptureStorageKind.rollFile,
        inputBlobKeys: inputBlobKeys,
        mergeInputs: mergeInputs,
        mode: mode,
        recordedMode: recordedMode,
        captureTier: captureTier,
        stockId: stockId,
        effectiveRecipe: effectiveRecipe,
        baseRecipe: baseRecipe,
        finishing: finishing,
        captureOrientation: captureOrientation,
        snapshottedOptics: snapshottedOptics,
        shutterInstant: shutterInstant,
        photoFormat: photoFormat,
        photoQuality: photoQuality,
        cameraMake: cameraMake,
        cameraModel: cameraModel,
        fallbackReason: fallbackReason,
        autoLoadedRollNumber: autoLoadedRollNumber,
      );
      _activePendingPhotoJobIds.add(jobId);
      await _rollStore.upsertPendingPhotoCapture(entry);
      if (entry.rollExposureAlreadyReserved && _currentStateOrNull != null) {
        await _rollStore.persistRollSession(_currentState.filmRollSession);
      }
      final liveFrameId = _peekProvisionalFrameId(frameNumber);
      _pendingPhotoJobIdByFrameId[liveFrameId] = jobId;

      final outputPhotoPath = _rollStore.describePendingCaptureKey(
        PendingPhotoCaptureIndexCodec.developedOutputBlobKey(
          jobId,
          photoFormat,
        ),
      );
      final outputDngPath = mergeInputs
          ? _rollStore.describePendingCaptureKey(
              PendingPhotoCaptureIndexCodec.mergedDngBlobKey(jobId),
            )
          : null;
      final isJpegTier =
          captureTier == HardwareCameraCaptureTier.hardwareJpegFallback;
      return _StagedFilePendingCapture(
        jobId: jobId,
        stagedInputPaths: List<String>.unmodifiable(stagedInputPaths),
        outputPhotoPath: outputPhotoPath,
        outputDngPath: outputDngPath,
        negativePath: isJpegTier
            ? null
            : (outputDngPath ?? stagedInputPaths.first),
        originalJpegPath: isJpegTier ? stagedInputPaths.first : null,
      );
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: pending file capture staging failed ($jobId): $err',
      );
      try {
        try {
          await _rollStore.removePendingPhotoCapture(jobId, deleteFiles: true);
        } on Object catch (cleanupErr) {
          debugPrint(
            'FilmicStudioController: cleanup after failed file staging '
            '($jobId) failed: $cleanupErr',
          );
        }
      } finally {
        _untrackPendingPhotoJob(jobId);
      }
      rethrow;
    }
  }

  /// Persists raw in-memory / Web capture byte buffer(s) into `CaptureRollBlobs`
  /// under `pending_captures/<jobId>/input_<i>.bin` and writes the WAL index entry
  /// BEFORE enqueuing onto `_captureQueue`.
  Future<String> _stageInMemoryCaptureIntoPendingJournal({
    required int frameNumber,
    required List<Uint8List> orderedBlobs,
    required bool mergeInputs,
    required CaptureMode mode,
    required CaptureMode recordedMode,
    required HardwareCameraCaptureTier captureTier,
    required FilmStockId stockId,
    required FilmRecipe effectiveRecipe,
    required FilmRecipe baseRecipe,
    required CaptureFinishing finishing,
    required CaptureOrientation captureOrientation,
    required _SnapshottedOptics snapshottedOptics,
    required _ShutterInstant shutterInstant,
    required PhotoFileFormat photoFormat,
    required int photoQuality,
    required String cameraMake,
    required String cameraModel,
    String? fallbackReason,
    int? autoLoadedRollNumber,
    bool isInMemoryTiff = false,
    int sensorWidth = 0,
    int sensorHeight = 0,
    MultiExposureBlendMode? multiExposureBlendMode,
    bool multiExposureAutoEv = false,
  }) async {
    final jobId = _nextPendingPhotoJobId();
    final inputBlobKeys = <String>[];
    final writtenBlobKeys = <String>[];
    try {
      for (var i = 0; i < orderedBlobs.length; i++) {
        final key = PendingPhotoCaptureIndexCodec.inputBlobKey(
          jobId,
          i,
          _pendingBlobDefaultExtension,
        );
        await _rollStore.writePendingCaptureBlob(key, orderedBlobs[i]);
        writtenBlobKeys.add(key);
        inputBlobKeys.add(key);
      }
      final prePersistFrameId = _peekProvisionalFrameId(frameNumber);
      final entry = _buildPendingPhotoCaptureEntry(
        jobId: jobId,
        frameId: prePersistFrameId,
        frameNumber: frameNumber,
        storageKind: PendingCaptureStorageKind.rollBlob,
        inputBlobKeys: inputBlobKeys,
        mergeInputs: mergeInputs,
        mode: mode,
        recordedMode: recordedMode,
        captureTier: captureTier,
        stockId: stockId,
        effectiveRecipe: effectiveRecipe,
        baseRecipe: baseRecipe,
        finishing: finishing,
        captureOrientation: captureOrientation,
        snapshottedOptics: snapshottedOptics,
        shutterInstant: shutterInstant,
        photoFormat: photoFormat,
        photoQuality: photoQuality,
        cameraMake: cameraMake,
        cameraModel: cameraModel,
        fallbackReason: fallbackReason,
        autoLoadedRollNumber: autoLoadedRollNumber,
        isInMemoryTiff: isInMemoryTiff,
        sensorWidth: sensorWidth,
        sensorHeight: sensorHeight,
        multiExposureBlendMode: multiExposureBlendMode,
        multiExposureAutoEv: multiExposureAutoEv,
      );
      _activePendingPhotoJobIds.add(jobId);
      await _rollStore.upsertPendingPhotoCapture(entry);
      if (entry.rollExposureAlreadyReserved && _currentStateOrNull != null) {
        await _rollStore.persistRollSession(_currentState.filmRollSession);
      }
      final liveFrameId = _peekProvisionalFrameId(frameNumber);
      _pendingPhotoJobIdByFrameId[liveFrameId] = jobId;
      return jobId;
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: pending blob capture staging failed ($jobId): $err',
      );
      try {
        for (final key in writtenBlobKeys) {
          try {
            await _rollStore.deletePendingCaptureBlob(key);
          } on Object catch (deleteErr) {
            debugPrint(
              'FilmicStudioController: cleanup partial pending blob '
              '$key ($jobId) failed: $deleteErr',
            );
          }
        }
        try {
          await _rollStore.removePendingPhotoCapture(jobId, deleteFiles: true);
        } on Object catch (cleanupErr) {
          debugPrint(
            'FilmicStudioController: cleanup after failed blob staging '
            '($jobId) failed: $cleanupErr',
          );
        }
      } finally {
        _untrackPendingPhotoJob(jobId);
      }
      rethrow;
    }
  }

  void _untrackPendingPhotoJob(String jobId, {String? frameId}) {
    _activePendingPhotoJobIds.remove(jobId);
    if (frameId != null && _pendingPhotoJobIdByFrameId[frameId] == jobId) {
      _pendingPhotoJobIdByFrameId.remove(frameId);
    }
    _pendingPhotoJobIdByFrameId.removeWhere((_, id) => id == jobId);
  }

  /// Registers a test mapping in `_pendingPhotoJobIdByFrameId` for symmetry tests.
  @visibleForTesting
  void registerPendingPhotoJobForTest(String frameId, String jobId) {
    _activePendingPhotoJobIds.add(jobId);
    _pendingPhotoJobIdByFrameId[frameId] = jobId;
  }

  /// Invokes `_untrackPendingPhotoJob` directly for symmetry tests.
  @visibleForTesting
  void untrackPendingPhotoJobForTest(String jobId, {String? frameId}) =>
      _untrackPendingPhotoJob(jobId, frameId: frameId);

  /// Read-only view of tracked frame-to-pending-job mappings for tests.
  @visibleForTesting
  Map<String, String> get pendingPhotoJobMappingsForTest =>
      Map<String, String>.unmodifiable(_pendingPhotoJobIdByFrameId);

  Future<void> _completePendingPhotoJob(String jobId, {String? frameId}) async {
    _untrackPendingPhotoJob(jobId, frameId: frameId);
    try {
      await _rollStore.removePendingPhotoCapture(jobId, deleteFiles: true);
    } on Object catch (err, st) {
      debugPrint(
        'FilmicStudioController: cleanup pending job $jobId failed: $err\n$st',
      );
    }
  }

  Future<void> _discardPendingPhotoJob(String jobId, {String? frameId}) =>
      _completePendingPhotoJob(jobId, frameId: frameId);

  Future<void> _discardPendingCaptureForFrame(String frameId) {
    final jobId = _pendingPhotoJobIdByFrameId.remove(frameId);
    if (jobId == null) {
      return SynchronousFuture<void>(null);
    }
    _activePendingPhotoJobIds.remove(jobId);
    return _rollStore
        .removePendingPhotoCapture(jobId, deleteFiles: true)
        .then(
          (_) {},
          onError: (Object err, StackTrace st) {
            debugPrint(
              'FilmicStudioController: discard pending capture $jobId for $frameId '
              'failed: $err\n$st',
            );
          },
        );
  }

  void _surfacePendingCaptureDamagedEntry(PendingPhotoCaptureEntry entry) {
    final cur = _currentStateOrNull;
    if (cur == null) {
      return;
    }
    final targetId = entry.committingFrameId ?? entry.frameId;
    final location = _rollStore.describePendingCaptureKey(
      entry.inputBlobKeys.isNotEmpty
          ? entry.inputBlobKeys.first
          : PendingPhotoCaptureIndexCodec.dirKey(entry.jobId),
    );
    final alreadyListed = cur.damagedRollEntries.any(
      (d) => d.id == targetId && d.location == location,
    );
    if (alreadyListed) {
      return;
    }
    final damaged = DamagedRollEntry(
      id: targetId,
      kind: RollDamageKind.pendingCaptureFailed,
      detail:
          'Pending photo capture ${entry.jobId} ($targetId) exceeded '
          '${StorageConstants.maxPendingCaptureRecoveryAttempts} recovery '
          'attempts; raw negative preserved intact.',
      location: location,
    );
    FlutterError.reportError(
      FlutterErrorDetails(
        exception: StateError(
          '${damaged.kind.label} for ${damaged.id}: ${damaged.detail}',
        ),
        library: StorageConstants.rollLocationName,
        context: ErrorDescription('while recovering ${damaged.location}'),
      ),
    );
    _setState(
      cur.copyWith(
        damagedRollEntries: <DamagedRollEntry>[
          ...cur.damagedRollEntries,
          damaged,
        ],
      ),
    );
  }
}
