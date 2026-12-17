part of 'capture_roll_payload_io.dart';

/// Shared-RAW stack helpers, `RAW-only` state transitions (`convertCaptureToRawOnly`),
/// and 1-tap physical `.pruned.dng` disk reclamation (`reclaimPrunedNegatives`)
/// for [CaptureRollPayloadIo].
extension CaptureRollStackIoX on CaptureRollPayloadIo {
  static const String _callerConvertRawOnly = 'convertCaptureToRawOnly';
  static const String _memoryShortScheme = 'mem://';
  static const String _memoryLongScheme = 'memory://';

  static bool _isFilesystemRootPath(String path) =>
      path.isNotEmpty &&
      !path.startsWith(_memoryShortScheme) &&
      !path.startsWith(_memoryLongScheme) &&
      !path.startsWith(StorageConstants.indexedDbLocationPrefix);

  static String originalJpegBlobKey(String ownerId) =>
      '$ownerId${StorageConstants.rollKeySeparator}${StorageConstants.rollOriginalJpegFileName}';

  /// Looks up the persisted `negativeSizeBytes` across any entry in [entries]
  /// owning or referencing [rawOwnerId].
  static int? lookupOwnerNegativeSizeBytes(
    List<Map<String, Object?>> entries,
    String rawOwnerId,
  ) {
    for (final raw in entries) {
      if (rawRollEntryId(raw) == rawOwnerId ||
          rawRollEntryRawOwnerId(raw) == rawOwnerId) {
        try {
          final parsed = RollIndexEntry.fromJson(raw);
          if (parsed.negativeSizeBytes != null &&
              parsed.negativeSizeBytes! > 0) {
            return parsed.negativeSizeBytes;
          }
        } on FormatException {
          // Ignore unreadable raw entry while probing sibling negative size.
        }
      }
    }
    return null;
  }

  /// Transitions [frameId] into an undeveloped `isRawOnly: true` state:
  /// 1. Verifies `<effectiveRawOwnerId>/negative.dng` exists (refusing to delete
  ///    the rendered output if no RAW negative is retained).
  /// 2. Writes [ungradedPreviewBmpOrJpeg] into `<frameId>/preview.jpg` when provided
  ///    (or synthesizes `<frameId>/preview.jpg` if missing on disk).
  /// 3. Commits `<frameId>/manifest.json` and `roll_index.json` (`isRawOnly: true`,
  ///    `files.developed: null`, `developedSizeBytes: 0`) **before** deleting
  ///    `<frameId>/developed.{jpg,webp}`, so cold-boot `_restoreFromIndexSummary`
  ///    restores the record in `< 1 ms` with zero `DamagedRollEntry` reports.
  Future<CapturedFrameRecord?> convertCaptureToRawOnly({
    required String frameId,
    required List<Map<String, Object?>> entries,
    Uint8List? ungradedPreviewBmpOrJpeg,
    CapturedFrameRecord? currentRecord,
  }) =>
      _ensureEntriesLoaded(entries).then((_) {
        final found = CaptureRollPruneAndDeleteIoX._lookupValidEntry(
          entries,
          frameId,
          _callerConvertRawOnly,
        );
        if (found == null) {
          return SynchronousFuture<CapturedFrameRecord?>(null);
        }
        final (idx, rawEntry, existingEntry) = found;
        final ownerId = existingEntry.effectiveRawOwnerId;
        final negativeKey = existingEntry.files.negative ??
            CaptureRollPayloadIo.negativeBlobKey(ownerId);

        return _blobs.exists(negativeKey).then((negExists) {
          final Future<bool> resolvedNegExists = negExists
              ? SynchronousFuture<bool>(true)
              : _recoverMissingNegativeOnRestore(
                  rawOwnerId: ownerId,
                  negativeKey: negativeKey,
                  hasDevelopedJpeg: false,
                ).then((res) => res.hasNeg);

          return resolvedNegExists.then((hasIntactNeg) {
            if (!hasIntactNeg) {
              return SynchronousFuture<CapturedFrameRecord?>(null);
            }

            final Future<int> resolveNegSize =
                (existingEntry.negativeSizeBytes != null &&
                        existingEntry.negativeSizeBytes! > 0)
                    ? SynchronousFuture<int>(existingEntry.negativeSizeBytes!)
                    : _blobs
                        .read(negativeKey)
                        .then((bytes) => bytes?.length ?? 0);

            return resolveNegSize.then((negSizeBytes) {
              if (negSizeBytes <= 0) {
                return SynchronousFuture<CapturedFrameRecord?>(null);
              }
              return _ensureRawOnlyPreviewOnDisk(
                frameId: frameId,
                existingEntry: existingEntry,
                negativeKey: negativeKey,
                ungradedPreviewBmpOrJpeg: ungradedPreviewBmpOrJpeg,
              ).then((resolvedPreviewBytes) {
                return _finalizeRawOnlyTransition(
                  idx: idx,
                  rawEntry: rawEntry,
                  existingEntry: existingEntry,
                  entries: entries,
                  negativeKey: negativeKey,
                  negSizeBytes: negSizeBytes,
                  previewBytes: resolvedPreviewBytes,
                  currentRecord: currentRecord,
                );
              });
            });
          });
        });
      });

  Future<Uint8List> _ensureRawOnlyPreviewOnDisk({
    required String frameId,
    required RollIndexEntry existingEntry,
    required String negativeKey,
    required Uint8List? ungradedPreviewBmpOrJpeg,
  }) {
    final previewKey = existingEntry.files.preview;
    if (ungradedPreviewBmpOrJpeg != null &&
        ungradedPreviewBmpOrJpeg.isNotEmpty) {
      return _blobs
          .write(previewKey, ungradedPreviewBmpOrJpeg)
          .then((_) => ungradedPreviewBmpOrJpeg);
    }
    return readPreview(frameId, preferredKey: previewKey).then((existingBytes) {
      if (existingBytes != null && existingBytes.isNotEmpty) {
        return existingBytes;
      }
      return readUngradedPreview(
        frameId,
        negativeKey: negativeKey,
        originalJpegKey: existingEntry.files.originalJpeg,
        rawOwnerId: existingEntry.effectiveRawOwnerId,
        isRawOnly: true,
      ).then((generated) {
        if (generated.isNotEmpty) {
          return _blobs.write(previewKey, generated).then((_) => generated);
        }
        return Uint8List(0);
      });
    });
  }

  Future<CapturedFrameRecord?> _finalizeRawOnlyTransition({
    required int idx,
    required Map<String, Object?> rawEntry,
    required RollIndexEntry existingEntry,
    required List<Map<String, Object?>> entries,
    required String negativeKey,
    required int negSizeBytes,
    required Uint8List previewBytes,
    required CapturedFrameRecord? currentRecord,
  }) {
    final updatedFiles = RollFrameFiles(
      negative: negativeKey,
      originalJpeg: existingEntry.files.originalJpeg,
      developed: null,
      preview: existingEntry.files.preview,
      ungraded: existingEntry.files.ungraded,
      recipe: existingEntry.files.recipe,
      manifest: existingEntry.files.manifest,
    );
    final safeWidth = existingEntry.width ??
        existingEntry.rawWidth ??
        currentRecord?.developed.width ??
        AppConstants.darkroomRenderWidth;
    final safeHeight = existingEntry.height ??
        existingEntry.rawHeight ??
        currentRecord?.developed.height ??
        AppConstants.darkroomRenderHeight;
    final preset = _bridge.presetForStock(
      parseFilmStockId(existingEntry.stockId),
    );
    final safeIso = existingEntry.iso ??
        currentRecord?.recipeSnapshot.iso ??
        preset.recipe.iso;

    final Future<CapturedFrameRecord?> baseRecordFuture = currentRecord != null
        ? SynchronousFuture<CapturedFrameRecord?>(currentRecord)
        : restoreFramePayloads(rawEntry, idx, eagerPreview: false).then(
            (outcome) => switch (outcome) {
              RollFrameRestored(:final record) => record,
              RollFrameDamaged() => null,
            },
          );

    return baseRecordFuture.then((baseRecord) {
      final template = baseRecord ??
          _buildMinimalRawOnlyRecord(
            existingEntry: existingEntry,
            preset: preset,
            safeIso: safeIso,
            safeWidth: safeWidth,
            safeHeight: safeHeight,
            negSizeBytes: negSizeBytes,
            previewBytes: previewBytes,
          );
      final rawOnlySummary = DevelopedFrameSummary(
        width: safeWidth,
        height: safeHeight,
        previewBmpBytes: previewBytes.isNotEmpty
            ? previewBytes
            : template.developed.previewBmpBytes,
        ungradedBmpBytes: template.developed.hasInMemoryUngradedPreview
            ? template.developed.ungradedBmpBytes
            : null,
        scopes: template.developed.scopes,
        executionBackend: template.developed.executionBackend,
        processingTimeMs: template.developed.processingTimeMs,
        developedSizeBytes: 0,
        negativeSizeBytes: negSizeBytes,
      );
      final rawOnlyRecord = template.copyWith(
        developed: rawOnlySummary,
        recipeSnapshot: template.recipeSnapshot.copyWith(iso: safeIso),
        isRawOnly: true,
        stackId: existingEntry.stackId ?? template.stackId,
        rawOwnerId: existingEntry.rawOwnerId ?? template.rawOwnerId,
        renderOrdinal: existingEntry.renderOrdinal,
      );

      return encodeRecordManifestPreservingScopes(
        rawOnlyRecord,
        preferredManifestKey: updatedFiles.manifest,
      ).then((manifestBytes) {
        final updatedEntryJson =
            CaptureRollPayloadIo._serializeIndexEntryFromRecord(
          record: rawOnlyRecord,
          files: updatedFiles,
          developedSizeBytes: 0,
          negativeSizeBytes: negSizeBytes,
          width: safeWidth,
          height: safeHeight,
          executionBackend: existingEntry.executionBackend ??
              rawOnlyRecord.developed.executionBackend,
          processingTimeMs: existingEntry.processingTimeMs ??
              rawOnlyRecord.developed.processingTimeMs,
          customRecipeJson: existingEntry.recipeJson,
          captureModeOverride: existingEntry.captureMode,
          stockIdOverride: existingEntry.stockId,
          captureOrientationOverride: existingEntry.captureOrientation,
          captureTierOverride: existingEntry.captureTier,
        );
        for (final key in const <String>[
          FilmRollSessionJsonKeys.rollNumber,
          FilmRollSessionJsonKeys.rollFrameNumber,
          FilmRollSessionJsonKeys.rollCharacterBypassed,
          FilmRollSessionJsonKeys.framePushPullStop,
        ]) {
          if (!updatedEntryJson.containsKey(key) && rawEntry[key] != null) {
            updatedEntryJson[key] = rawEntry[key];
          }
        }
        entries[idx] = updatedEntryJson;
        final frameId = existingEntry.id;
        final deleteRenderedKeys = <String>{
          if (existingEntry.files.developed != null)
            existingEntry.files.developed!,
          '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollDevelopedFileName}',
          '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollDevelopedWebpFileName}',
          '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollDevelopedJxlFileName}',
          '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollFramedCameraRollFileName}',
        }.toList(growable: false);

        return _blobs
            .write(updatedFiles.manifest, manifestBytes)
            .then((_) => writeRollIndex(entries))
            .then((_) => _deleteKeysSequentially(deleteRenderedKeys))
            .then((_) => rawOnlyRecord);
      });
    });
  }

  CapturedFrameRecord _buildMinimalRawOnlyRecord({
    required RollIndexEntry existingEntry,
    required FilmStockPreset preset,
    required int safeIso,
    required int safeWidth,
    required int safeHeight,
    required int negSizeBytes,
    required Uint8List previewBytes,
  }) {
    final manifest = _manifestFromIndexSummary(existingEntry);
    final recipe = existingEntry.recipeJson != null
        ? _bridge.resolveRecipeOrDefault(existingEntry.recipeJson)
        : preset.recipe.copyWith(iso: safeIso);
    return CapturedFrameRecord(
      id: existingEntry.id,
      timestampIso: existingEntry.label,
      captureMode: CaptureMode.values.byName(existingEntry.captureMode),
      stockPreset: preset,
      recipeSnapshot: recipe,
      baseRecipeSnapshot: preset.recipe,
      developed: DevelopedFrameSummary(
        width: safeWidth,
        height: safeHeight,
        previewBmpBytes: previewBytes,
        scopes: manifest.scopes,
        executionBackend: manifest.executionBackend,
        processingTimeMs: manifest.processingTimeMs,
        developedSizeBytes: 0,
        negativeSizeBytes: negSizeBytes,
      ),
      shutterSpeedS: existingEntry.shutterSpeedS,
      focusDistanceM: existingEntry.focusDistanceM,
      lensFocalMm: existingEntry.lensFocalMm,
      hasCalibratedFocalLength: existingEntry.hasCalibratedFocalLength,
      lensApertureF: existingEntry.lensApertureF,
      cropFactor: existingEntry.cropFactor,
      capturedAt: existingEntry.capturedAt,
      utcOffsetMinutes: existingEntry.utcOffsetMinutes,
      userCaption: existingEntry.userCaption,
      cameraMake: existingEntry.rawMake,
      cameraModel: existingEntry.rawModel,
      rawMetadata: manifest.rawMetadata,
      gps: manifest.gps,
      exportBasename: existingEntry.exportBasename,
      savedJpegLibraryUri: existingEntry.savedLibraryUri,
      savedDngLibraryUri: existingEntry.savedDngLibraryUri,
      savedPhotosLibraryUri: existingEntry.savedPhotosLibraryUri,
      savedRecipeHash: existingEntry.savedRecipeHash,
      hasUnsavedEdits: existingEntry.hasUnsavedEdits,
      isImported: existingEntry.isImported,
      photoFormat: PhotoFileFormat.fromNameOrJpeg(existingEntry.photoFormat),
      trashedAt: existingEntry.trashedAt,
      stackId: existingEntry.stackId,
      rawOwnerId: existingEntry.rawOwnerId,
      renderOrdinal: existingEntry.renderOrdinal,
      isRawOnly: true,
    );
  }

  /// Scans all `rollDir` subdirectories (or non-filesystem [CaptureRollBlobs]
  /// folders) for `*.pruned.dng` staging files, permanently deletes them, and
  /// returns the exact reclaimed byte count (`int reclaimedBytes`).
  Future<int> reclaimPrunedNegatives({
    required List<Map<String, Object?>> entries,
  }) {
    final rootPath = _blobs.describe('');
    if (_isFilesystemRootPath(rootPath)) {
      return StorageMaintenanceService.reclaimPrunedNegatives(
        rollDirPath: rootPath,
      );
    }
    return _blobs.topLevelNames().then((topLevel) {
      final candidateFolders = <String>{
        ...topLevel,
        ...entries.map(rawRollEntryId).nonNulls,
        ...entries.map(rawRollEntryRawOwnerId).nonNulls,
      }.where((name) => name.isNotEmpty).toList(growable: false);

      var reclaimedBytes = 0;
      Future<int> reclaimAt(int index) {
        if (index >= candidateFolders.length) {
          return SynchronousFuture<int>(reclaimedBytes);
        }
        final prunedKey =
            CaptureRollPayloadIo.prunedNegativeBlobKey(candidateFolders[index]);
        return _blobs.exists(prunedKey).then((exists) {
          if (!exists) {
            return reclaimAt(index + 1);
          }
          return _blobs.read(prunedKey).then((bytes) {
            reclaimedBytes += bytes?.length ?? 0;
            return _blobs.delete(prunedKey).then((_) => reclaimAt(index + 1));
          });
        });
      }

      return reclaimAt(0);
    });
  }
}
