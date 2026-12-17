part of 'capture_roll_store.dart';

/// Progressive roll restoration, index hydration, and batch load helpers
/// for [CaptureRollStore].
extension CaptureRollStoreRestoreX on CaptureRollStore {
  Future<void> _drainActiveWrites() {
    final pending = _activeWriteTail;
    if (pending == null) {
      return SynchronousFuture<void>(null);
    }
    return pending.then<void>(
      (_) => _drainActiveWrites(),
      onError: (Object _, StackTrace __) => _drainActiveWrites(),
    );
  }

  Future<RestoredRoll> _loadAfterWritesDrained({
    void Function(
      PersistedStudioSettings? studioSettings,
      PersistedCameraSession? cameraSession,
      FilmRollSession filmRollSession,
    )? onSettingsRestored,
    void Function(CapturedFrameRecord firstFrame)? onInitialFrameRestored,
  }) {
    _entries.clear();
    final damaged = <DamagedRollEntry>[];
    final frames = <CapturedFrameRecord>[];

    return CaptureRollPayloadIo.parallelSyncAware<Object?>(<Future<Object?>>[
      loadStudioSettings(),
      loadCameraSession(),
      loadRollSession(),
    ]).then((settingsResults) {
      final studioSettings = settingsResults[0] as PersistedStudioSettings?;
      final cameraSession = settingsResults[1] as PersistedCameraSession?;
      final filmRollSession = settingsResults[2]! as FilmRollSession;

      onSettingsRestored?.call(
        studioSettings,
        cameraSession,
        filmRollSession,
      );

      return CaptureRollPayloadIo.parallelSyncAware<Object?>(<Future<Object?>>[
        _blobs.read(StorageConstants.rollIndexFileName),
        loadVideoRoll(),
        loadPendingPhotoCaptures(),
        loadPendingVideoRecording(),
      ]).then((rollResults) {
        final indexBytes = rollResults[0] as Uint8List?;
        final videoClips = rollResults[1]! as List<VideoRollItem>;
        final pendingPhotoCaptures =
            rollResults[2]! as List<PendingPhotoCaptureEntry>;
        final pendingVideoRecording =
            rollResults[3] as PendingVideoRecordingEntry?;

        Future<RestoredRoll> finish() =>
            _nextFrameNumber(videoClips, pendingPhotoCaptures)
                .then((nextFrameNumber) {
              final ownersWithIntactNegative = <String>{
                for (final frame in frames)
                  if (frame.developed.hasNegative) frame.effectiveRawOwnerId,
              };
              final nonNegativeOwnerIds = <String>{
                for (final frame in frames)
                  if (!ownersWithIntactNegative
                      .contains(frame.effectiveRawOwnerId))
                    frame.effectiveRawOwnerId,
              };
              if (nonNegativeOwnerIds.isNotEmpty) {
                unawaited(
                  _enqueueWrite(
                    () => _payloadIo
                        .sweepOrphanedPrunedNegatives(nonNegativeOwnerIds)
                        .then<void>(
                      (_) {},
                      onError: (Object err, StackTrace st) {
                        debugPrint(
                          'CaptureRollStore.load pruned negative sweep error: $err\n$st',
                        );
                      },
                    ),
                  ),
                );
              }
              return RestoredRoll(
                frames: frames,
                damaged: damaged,
                nextFrameNumber: nextFrameNumber,
                filmRollSession: filmRollSession,
                videoClips: videoClips,
                pendingPhotoCaptures: pendingPhotoCaptures,
                pendingVideoRecording: pendingVideoRecording,
                studioSettings: studioSettings,
                cameraSession: cameraSession,
              );
            });

        if (indexBytes == null) {
          return finish();
        }
        try {
          _entries.addAll(rollIndexFrames(jsonDecode(utf8.decode(indexBytes))));
        } on FormatException catch (err) {
          return _payloadIo.moveAsideUnreadableIndex(err).then((entry) {
            damaged.add(entry);
            return finish();
          });
        }
        if (_entries.isEmpty) {
          return finish();
        }

        void recordOutcome(RollFrameRestoreOutcome outcome) {
          switch (outcome) {
            case RollFrameRestored(:final record):
              frames.add(record);
            case RollFrameDamaged(:final entry):
              CaptureRollPayloadIo.reportDamagedEntry(entry);
              damaged.add(entry);
          }
        }

        Future<RestoredRoll> restoreBatchesFrom(int start) {
          if (start >= _entries.length) {
            return finish();
          }
          final end =
              (start + CaptureRollStore._restoreBatchSize) < _entries.length
                  ? (start + CaptureRollStore._restoreBatchSize)
                  : _entries.length;
          final batchFutures = <Future<RollFrameRestoreOutcome>>[
            for (var pos = start; pos < end; pos++)
              _payloadIo.restoreFramePayloads(
                _entries[pos],
                pos,
                eagerPreview: pos < CaptureRollStore.eagerPreviewLimit,
              ),
          ];
          return CaptureRollPayloadIo.parallelSyncAware<
              RollFrameRestoreOutcome>(
            batchFutures,
          ).then((outcomes) {
            for (final outcome in outcomes) {
              recordOutcome(outcome);
            }
            return restoreBatchesFrom(end);
          });
        }

        return _payloadIo
            .restoreFramePayloads(_entries[0], 0, eagerPreview: true)
            .then((firstOutcome) {
          recordOutcome(firstOutcome);
          if (firstOutcome case RollFrameRestored(:final record)) {
            onInitialFrameRestored?.call(record);
          }
          return restoreBatchesFrom(1);
        });
      });
    });
  }

  Future<int> _nextFrameNumber([
    List<VideoRollItem> videoClips = const <VideoRollItem>[],
    List<PendingPhotoCaptureEntry> pendingPhotoCaptures =
        const <PendingPhotoCaptureEntry>[],
  ]) =>
      _blobs.topLevelNames().then((topLevel) {
        var highest = 0;
        for (final name in <String?>{
          ...topLevel,
          ..._entries.map(rawRollEntryId),
          ...videoClips.map((clip) => clip.id),
          ...pendingPhotoCaptures.map((entry) => entry.frameId),
          ...pendingPhotoCaptures.map((entry) => entry.committingFrameId),
        }.nonNulls) {
          final number = parseRollFrameNumber(name);
          if (number != null && number > highest) {
            highest = number;
          }
        }
        return highest + 1;
      });

  /// Writes [record]'s files from [developed] and adds (or, for a re-developed
  /// frame, replaces) its index entry. Throws on any storage or encoding failure.
  Future<void> _persistImpl(
    CapturedFrameRecord record,
    DevelopedPhotoResult developed, {
    bool writeNegativeFile = true,
    bool writeDevelopedJpegFile = true,
    bool writeOriginalJpegFile = true,
    bool hasExternalOriginalJpeg = false,
    Uint8List? originalJpegBytes,
  }) =>
      _enqueueWrite(() {
        final existingIdx =
            _entries.indexWhere((raw) => rawRollEntryId(raw) == record.id);
        final hadOriginalJpeg = existingIdx >= 0 &&
            rawRollEntryHasOriginalJpeg(_entries[existingIdx]);
        final previousDevelopedKey = existingIdx >= 0
            ? rawRollEntryDevelopedKey(_entries[existingIdx])
            : null;
        final ownerNegSizeBytes =
            CaptureRollStackIoX.lookupOwnerNegativeSizeBytes(
          _entries,
          record.effectiveRawOwnerId,
        );
        return _payloadIo
            .writeFramePayloads(
          record: record,
          developed: developed,
          writeNegativeFile: writeNegativeFile,
          writeDevelopedJpegFile: writeDevelopedJpegFile,
          writeOriginalJpegFile: writeOriginalJpegFile,
          hasExternalOriginalJpeg: hasExternalOriginalJpeg,
          hadOriginalJpeg: hadOriginalJpeg,
          originalJpegBytes: originalJpegBytes,
          previousDevelopedKey: previousDevelopedKey,
          sharedOwnerNegativeSizeBytes: ownerNegSizeBytes,
        )
            .then((entry) {
          final existing =
              _entries.indexWhere((raw) => rawRollEntryId(raw) == record.id);
          if (existing >= 0) {
            _entries[existing] = entry;
          } else {
            final newNumber = parseRollFrameNumber(record.id);
            final newOrdinal = record.renderOrdinal;
            final insertIdx = newNumber == null
                ? 0
                : _entries.indexWhere((raw) {
                    final existingId = rawRollEntryId(raw);
                    final existingNum = existingId != null
                        ? parseRollFrameNumber(existingId)
                        : null;
                    if (existingNum == null || existingNum < newNumber) {
                      return true;
                    }
                    if (existingNum == newNumber) {
                      return rawRollEntryRenderOrdinal(raw) < newOrdinal;
                    }
                    return false;
                  });
            _entries.insert(insertIdx < 0 ? _entries.length : insertIdx, entry);
          }
          return _payloadIo.writeRollIndex(_entries);
        });
      });
}
