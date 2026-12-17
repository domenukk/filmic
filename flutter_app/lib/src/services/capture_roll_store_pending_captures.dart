part of 'capture_roll_store.dart';

/// Durable crash-safe pending photo capture WAL persistence helpers for
/// [CaptureRollStore].
extension CaptureRollStorePendingCapturesX on CaptureRollStore {
  /// Loads all journaled pending photo captures from `pending_captures_index.json`
  /// in deterministic oldest-first FIFO order.
  ///
  /// Merges disk entries into [_pendingPhotoCaptures] without discarding entries
  /// already upserted during the current session (e.g. a pre-restore shutter
  /// capture racing cold-boot restore).
  Future<List<PendingPhotoCaptureEntry>> loadPendingPhotoCaptures() =>
      _blobs.read(StorageConstants.pendingCapturesIndexFileName).then((bytes) {
        if (bytes == null || bytes.isEmpty) {
          return const <PendingPhotoCaptureEntry>[];
        }
        final decoded = PendingPhotoCaptureIndexCodec.decode(bytes);
        final existingIds = <String>{
          for (final entry in _pendingPhotoCaptures) entry.jobId,
        };
        for (final entry in decoded) {
          if (existingIds.add(entry.jobId)) {
            _pendingPhotoCaptures.add(entry);
          }
        }
        _pendingPhotoCaptures
            .sort(PendingPhotoCaptureIndexCodec.compareOldestFirst);
        return List<PendingPhotoCaptureEntry>.unmodifiable(decoded);
      });

  Future<void> _writePendingCapturesIndexLocked() {
    if (_pendingPhotoCaptures.isEmpty) {
      return _blobs.delete(StorageConstants.pendingCapturesIndexFileName);
    }
    _pendingPhotoCaptures
        .sort(PendingPhotoCaptureIndexCodec.compareOldestFirst);
    return _blobs.write(
      StorageConstants.pendingCapturesIndexFileName,
      PendingPhotoCaptureIndexCodec.encode(_pendingPhotoCaptures),
    );
  }

  /// Inserts or replaces [entry] in `pending_captures_index.json` atomically.
  Future<void> upsertPendingPhotoCapture(PendingPhotoCaptureEntry entry) =>
      _enqueueWrite(() {
        final idx =
            _pendingPhotoCaptures.indexWhere((e) => e.jobId == entry.jobId);
        if (idx >= 0) {
          _pendingPhotoCaptures[idx] = entry;
        } else {
          _pendingPhotoCaptures.add(entry);
        }
        return _writePendingCapturesIndexLocked();
      });

  /// Records `committingFrameId = targetFrameId` atomically in
  /// `pending_captures_index.json` BEFORE files move into `roll/<targetFrameId>/`.
  Future<void> markPendingPhotoCaptureCommitting(
    String jobId,
    String targetFrameId,
  ) =>
      _enqueueWrite(() {
        final idx = _pendingPhotoCaptures.indexWhere((e) => e.jobId == jobId);
        if (idx < 0) {
          return SynchronousFuture<void>(null);
        }
        final current = _pendingPhotoCaptures[idx];
        if (current.committingFrameId == targetFrameId) {
          return SynchronousFuture<void>(null);
        }
        _pendingPhotoCaptures[idx] =
            current.copyWith(committingFrameId: targetFrameId);
        return _writePendingCapturesIndexLocked();
      });

  /// Atomically increments `recoveryAttempts` for [jobId] before executing
  /// resumed development, returning the updated count.
  Future<int> incrementPendingPhotoCaptureAttempts(String jobId) =>
      _enqueueWrite(() {
        final idx = _pendingPhotoCaptures.indexWhere((e) => e.jobId == jobId);
        if (idx < 0) {
          return SynchronousFuture<int>(0);
        }
        final nextAttempts = _pendingPhotoCaptures[idx].recoveryAttempts + 1;
        _pendingPhotoCaptures[idx] = _pendingPhotoCaptures[idx].copyWith(
          recoveryAttempts: nextAttempts,
        );
        return _writePendingCapturesIndexLocked().then((_) => nextAttempts);
      });

  /// Removes [jobId] from `pending_captures_index.json` (deleting the index
  /// file when idle) and optionally deletes all staged blobs and folder for [jobId].
  Future<void> removePendingPhotoCapture(
    String jobId, {
    bool deleteFiles = true,
  }) =>
      _enqueueWrite(() {
        final idx = _pendingPhotoCaptures.indexWhere((e) => e.jobId == jobId);
        final removed = idx >= 0 ? _pendingPhotoCaptures.removeAt(idx) : null;
        final Future<void> indexWrite = removed != null
            ? _writePendingCapturesIndexLocked()
            : SynchronousFuture<void>(null);
        if (!deleteFiles) {
          return indexWrite;
        }
        final keysToDelete = <String>{
          if (removed != null) ...removed.inputBlobKeys,
          PendingPhotoCaptureIndexCodec.mergedDngBlobKey(jobId),
          for (final format in PhotoFileFormat.values)
            PendingPhotoCaptureIndexCodec.developedOutputBlobKey(jobId, format),
          PendingPhotoCaptureIndexCodec.dirKey(jobId),
        }.toList(growable: false);

        Future<void> deleteKeyAt(int pos) {
          if (pos >= keysToDelete.length) {
            return SynchronousFuture<void>(null);
          }
          return _blobs.delete(keysToDelete[pos]).then<void>(
            (_) => deleteKeyAt(pos + 1),
            onError: (Object err, StackTrace st) {
              debugPrint(
                'CaptureRollStore.removePendingPhotoCapture($jobId) delete '
                '${keysToDelete[pos]} failed: $err\n$st',
              );
              return deleteKeyAt(pos + 1);
            },
          );
        }

        return indexWrite.then((_) => deleteKeyAt(0));
      });

  /// Writes raw bytes for an in-memory / Web pending capture blob atomically.
  Future<void> writePendingCaptureBlob(String key, Uint8List bytes) =>
      _enqueueWrite(() => _blobs.write(key, bytes));

  /// Deletes a single staged pending capture blob at [key] if present.
  Future<void> deletePendingCaptureBlob(String key) =>
      _enqueueWrite(() => _blobs.delete(key));

  /// Reads raw bytes for an in-memory / Web pending capture blob, or `null` if absent.
  Future<Uint8List?> readPendingCaptureBlob(String key) => _blobs.read(key);

  /// Returns whether a pending capture blob exists at [key].
  Future<bool> pendingCaptureBlobExists(String key) => _blobs.exists(key);

  /// Returns `true` when `roll/<frameId>/` already exists on storage (either as
  /// a top-level folder/key prefix or via any canonical frame payload file),
  /// even if unindexed in `roll_index.json`.
  Future<bool> hasFrameFolder(String frameId) async {
    if (frameId.isEmpty) {
      return false;
    }
    final topLevel = await _blobs.topLevelNames();
    if (topLevel.contains(frameId)) {
      return true;
    }
    for (final fileName in const <String>[
      StorageConstants.rollManifestFileName,
      StorageConstants.rollNegativeFileName,
      StorageConstants.rollDevelopedFileName,
      StorageConstants.rollDevelopedWebpFileName,
      StorageConstants.rollDevelopedJxlFileName,
      StorageConstants.rollOriginalJpegFileName,
    ]) {
      if (await _blobs.exists(
        '$frameId${StorageConstants.rollKeySeparator}$fileName',
      )) {
        return true;
      }
    }
    return false;
  }

  /// Returns the platform location for [key] (absolute path on IO, IndexedDB key on Web).
  String describePendingCaptureKey(String key) => _blobs.describe(key);

  /// Loads the active mid-recording video WAL (`pending_video_recording.json`),
  /// rebasing any iOS container-absolute paths onto the current container, or
  /// returns `null` when absent or corrupt.
  Future<PendingVideoRecordingEntry?> loadPendingVideoRecording() =>
      _blobs.read(StorageConstants.pendingVideoRecordingFileName).then((bytes) {
        if (bytes == null || bytes.isEmpty) {
          return null;
        }
        final parsed = PendingVideoRecordingCodec.decode(bytes);
        if (parsed == null) {
          return null;
        }
        final referencePath =
            _blobs.describe(StorageConstants.pendingVideoRecordingFileName);
        final rebasedVideoPath = CaptureRollPayloadIo.rebaseIosContainerPath(
              parsed.videoFilePath,
              currentReferencePath: referencePath,
            ) ??
            parsed.videoFilePath;
        final rebasedXmpPath = CaptureRollPayloadIo.rebaseIosContainerPath(
          parsed.xmpSidecarPath,
          currentReferencePath: referencePath,
        );
        if (rebasedVideoPath == parsed.videoFilePath &&
            rebasedXmpPath == parsed.xmpSidecarPath) {
          return parsed;
        }
        return parsed.copyWith(
          videoFilePath: rebasedVideoPath,
          xmpSidecarPath: rebasedXmpPath,
        );
      });

  /// Atomically writes `pending_video_recording.json` serialized via [_enqueueWrite].
  Future<void> persistPendingVideoRecording(
    PendingVideoRecordingEntry entry,
  ) =>
      _enqueueWrite(
        () => _blobs.write(
          StorageConstants.pendingVideoRecordingFileName,
          PendingVideoRecordingCodec.encode(entry),
        ),
      );

  /// Removes `pending_video_recording.json` serialized via [_enqueueWrite].
  Future<void> clearPendingVideoRecording() => _enqueueWrite(
        () => _blobs.delete(StorageConstants.pendingVideoRecordingFileName),
      );
}
