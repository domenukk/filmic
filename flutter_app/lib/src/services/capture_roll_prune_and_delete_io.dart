part of 'capture_roll_payload_io.dart';

/// Zero-RAM stack-aware RAW negative soft-prune, undo restore, orphan sweep,
/// and reference-counted permanent frame/video payload deletion operations for
/// [CaptureRollPayloadIo].
extension CaptureRollPruneAndDeleteIoX on CaptureRollPayloadIo {
  static const String _callerSoftPrune = 'softPruneFrameNegatives';
  static const String _callerRestorePruned = 'restorePrunedFrameNegatives';

  static RollFrameFiles _withNegativeFileKey(
    RollFrameFiles existing,
    String? negativeKey,
  ) => RollFrameFiles(
    negative: negativeKey,
    originalJpeg: existing.originalJpeg,
    developed: existing.developed,
    preview: existing.preview,
    ungraded: existing.ungraded,
    recipe: existing.recipe,
    manifest: existing.manifest,
  );

  static (int, Map<String, Object?>, RollIndexEntry)? _lookupValidEntry(
    List<Map<String, Object?>> entries,
    String frameId,
    String caller,
  ) {
    final idx = entries.indexWhere((raw) => rawRollEntryId(raw) == frameId);
    if (idx < 0) {
      return null;
    }
    final rawEntry = entries[idx];
    try {
      return (idx, rawEntry, RollIndexEntry.fromJson(rawEntry));
    } on FormatException catch (err) {
      debugPrint('CaptureRollPayloadIo.$caller invalid entry $frameId: $err');
      return null;
    }
  }

  static List<(int, Map<String, Object?>, RollIndexEntry)>
  _collectSiblingsForRawOwner(
    List<Map<String, Object?>> entries,
    String rawOwnerId,
    String caller,
  ) {
    final siblings = <(int, Map<String, Object?>, RollIndexEntry)>[];
    for (var i = 0; i < entries.length; i++) {
      final raw = entries[i];
      if (rawRollEntryRawOwnerId(raw) != rawOwnerId &&
          rawRollEntryId(raw) != rawOwnerId) {
        continue;
      }
      try {
        final parsed = RollIndexEntry.fromJson(raw);
        if (parsed.effectiveRawOwnerId == rawOwnerId) {
          siblings.add((i, raw, parsed));
        }
      } on FormatException catch (err) {
        debugPrint(
          'CaptureRollPayloadIo.$caller invalid sibling in $rawOwnerId: $err',
        );
      }
    }
    return siblings;
  }

  Future<void> _deleteKeysSequentially(List<String> keys) {
    Future<void> deleteAt(int index) {
      if (index >= keys.length) {
        return SynchronousFuture<void>(null);
      }
      return _blobs.delete(keys[index]).then((_) => deleteAt(index + 1));
    }

    return deleteAt(0);
  }

  Future<void> _ensureEntriesLoaded(List<Map<String, Object?>> entries) {
    if (entries.isNotEmpty) {
      return SynchronousFuture<void>(null);
    }
    return _blobs.read(StorageConstants.rollIndexFileName).then((indexBytes) {
      if (indexBytes == null || indexBytes.isEmpty) {
        return;
      }
      try {
        entries.addAll(rollIndexFrames(jsonDecode(utf8.decode(indexBytes))));
      } on Object catch (err, stack) {
        debugPrint(
          'CaptureRollPayloadIo._ensureEntriesLoaded index load error: $err\n$stack',
        );
      }
    });
  }

  Future<void> _writeManifestUpdatesSequentially(
    List<({String key, Uint8List bytes})> updates,
  ) {
    Future<void> writeAt(int index) {
      if (index >= updates.length) {
        return SynchronousFuture<void>(null);
      }
      final item = updates[index];
      return _blobs.write(item.key, item.bytes).then((_) => writeAt(index + 1));
    }

    return writeAt(0);
  }

  CapturedFrameRecord _synthesizeRecordFromIndexEntry(
    RollIndexEntry entry,
    Map<String, Object?> rawEntry,
  ) {
    final captureMode = CaptureMode.values.byName(entry.captureMode);
    final stockId = parseFilmStockId(entry.stockId);
    final captureTier = entry.captureTier == null
        ? null
        : HardwareCameraCaptureTier.values.byName(entry.captureTier!);
    final preset = _bridge.presetForStock(stockId);
    final recipe = entry.recipeJson != null
        ? _bridge.resolveRecipeOrDefault(entry.recipeJson)
        : (entry.iso != null && entry.iso != preset.recipe.iso
              ? preset.recipe.copyWith(iso: entry.iso)
              : preset.recipe);
    final manifest = _manifestFromIndexSummary(entry);
    return _buildRestoredRecord(
      entry: entry,
      enums: (captureMode, stockId, captureTier),
      preset: preset,
      recipe: recipe,
      manifest: manifest,
      previewBytes: Uint8List(0),
      raw: rawEntry,
      degradedToPrunedJpeg: false,
    );
  }

  /// Stack-aware zero-RAM crash-safe batch soft-prune (`S38.2` / `S61.1`):
  /// 1. Deduplicates target stacks by `effectiveRawOwnerId`.
  /// 2. Hard safety guard: skips any `rawOwnerId` group that contains an
  ///    `isRawOnly` record or has zero non-developing `hasRenderedOutput` entries.
  /// 3. Atomically renames `<rawOwnerId>/negative.dng` -> `<rawOwnerId>/negative.pruned.dng` once per owner.
  /// 4. Clears `files.negative = null` and `negativeSizeBytes = null` across ALL
  ///    sibling `RollIndexEntry` records sharing that `rawOwnerId`, commits
  ///    `roll_index.json` once, and updates all sibling `manifest.json` files.
  Future<({List<CapturedFrameRecord> prunedRecords, int reclaimedBytes})>
  softPruneFrameNegatives({
    required List<CapturedFrameRecord> records,
    required List<Map<String, Object?>> entries,
  }) {
    if (records.isEmpty) {
      return SynchronousFuture<
        ({List<CapturedFrameRecord> prunedRecords, int reclaimedBytes})
      >((prunedRecords: const <CapturedFrameRecord>[], reclaimedBytes: 0));
    }
    return _ensureEntriesLoaded(entries).then((_) {
      final recordsById = <String, CapturedFrameRecord>{};
      final orderedOwnerIds = <String>[];
      final seenOwnerIds = <String>{};
      for (final record in records) {
        recordsById.putIfAbsent(record.id, () => record);
        if (record.isDeveloping || record.isRawOnly) {
          continue;
        }
        final found = _lookupValidEntry(entries, record.id, _callerSoftPrune);
        final ownerId =
            found?.$3.effectiveRawOwnerId ?? record.effectiveRawOwnerId;
        if (seenOwnerIds.add(ownerId)) {
          orderedOwnerIds.add(ownerId);
        }
      }
      return _softPruneByOwnerIds(
        orderedOwnerIds: orderedOwnerIds,
        recordsById: recordsById,
        entries: entries,
      );
    });
  }

  Future<({List<CapturedFrameRecord> prunedRecords, int reclaimedBytes})>
  _softPruneByOwnerIds({
    required List<String> orderedOwnerIds,
    required Map<String, CapturedFrameRecord> recordsById,
    required List<Map<String, Object?>> entries,
  }) {
    if (orderedOwnerIds.isEmpty) {
      return SynchronousFuture<
        ({List<CapturedFrameRecord> prunedRecords, int reclaimedBytes})
      >((prunedRecords: const <CapturedFrameRecord>[], reclaimedBytes: 0));
    }
    final prunedRecords = <CapturedFrameRecord>[];
    final pendingManifestWrites = <({String key, Uint8List bytes})>[];
    var reclaimedBytes = 0;

    Future<void> processOwnerAt(int cursor) {
      if (cursor >= orderedOwnerIds.length) {
        if (prunedRecords.isEmpty) {
          return SynchronousFuture<void>(null);
        }
        return writeRollIndex(
          entries,
        ).then((_) => _writeManifestUpdatesSequentially(pendingManifestWrites));
      }
      final ownerId = orderedOwnerIds[cursor];
      final siblings = _collectSiblingsForRawOwner(
        entries,
        ownerId,
        _callerSoftPrune,
      );
      if (siblings.isEmpty) {
        return processOwnerAt(cursor + 1);
      }

      // Hard safety invariant: NEVER prune if any sibling is RAW-only or if
      // zero non-developing siblings retain a rendered output.
      final hasAnyRawOnlySibling = siblings.any((s) {
        final inMem = recordsById[s.$3.id];
        return s.$3.isRawOnly || (inMem?.isRawOnly ?? false);
      });
      final hasRenderedSurvivor = siblings.any((s) {
        final entry = s.$3;
        final inMem = recordsById[entry.id];
        final entryHasRender =
            !entry.isRawOnly &&
            entry.files.developed != null &&
            entry.developedSizeBytes > 0;
        if (!entryHasRender) {
          return false;
        }
        return inMem == null ||
            (!inMem.isDeveloping && inMem.hasRenderedOutput);
      });
      if (hasAnyRawOnlySibling || !hasRenderedSurvivor) {
        return processOwnerAt(cursor + 1);
      }

      final fromKey =
          siblings.map((s) => s.$3.files.negative).nonNulls.firstOrNull ??
          CaptureRollPayloadIo.negativeBlobKey(ownerId);
      final toKey = CaptureRollPayloadIo.prunedNegativeBlobKey(ownerId);

      return _blobs.exists(fromKey).then((fromExists) {
        if (!fromExists && !siblings.any((s) => s.$3.hasNegative)) {
          return processOwnerAt(cursor + 1);
        }
        var ownerBytes = 0;
        for (final (_, _, entry) in siblings) {
          final inMemBytes = recordsById[entry.id]?.dngSizeBytes ?? 0;
          final indexedBytes = entry.negativeSizeBytes ?? 0;
          if (inMemBytes > ownerBytes) {
            ownerBytes = inMemBytes;
          }
          if (indexedBytes > ownerBytes) {
            ownerBytes = indexedBytes;
          }
        }
        final Future<void> moveStep = fromExists
            ? _moveBlobReplacing(fromKey, toKey)
            : SynchronousFuture<void>(null);

        Future<void> updateSiblingAt(int sibIdx) {
          if (sibIdx >= siblings.length) {
            reclaimedBytes += ownerBytes;
            return processOwnerAt(cursor + 1);
          }
          final (entryIdx, rawEntry, existingEntry) = siblings[sibIdx];
          final baseRecord =
              recordsById[existingEntry.id] ??
              _synthesizeRecordFromIndexEntry(existingEntry, rawEntry);
          final prunedRecord = baseRecord.copyWith(
            developed: baseRecord.developed.withoutNegative(),
            clearRawMetadata: true,
            cropFactor: LayoutConstants.unscaledCropFactor,
            showFullNegative: false,
          );
          final updatedFiles = _withNegativeFileKey(existingEntry.files, null);
          entries[entryIdx] = _buildPrunedOrRestoredIndexEntryJson(
            existingEntry: existingEntry,
            rawEntry: rawEntry,
            record: prunedRecord,
            updatedFiles: updatedFiles,
            negativeSizeBytes: null,
          );
          return encodeRecordManifestPreservingScopes(
            prunedRecord,
            preferredManifestKey: updatedFiles.manifest,
          ).then((manifestBytes) {
            pendingManifestWrites.add((
              key: updatedFiles.manifest,
              bytes: manifestBytes,
            ));
            prunedRecords.add(prunedRecord);
            return updateSiblingAt(sibIdx + 1);
          });
        }

        return moveStep.then((_) => updateSiblingAt(0));
      });
    }

    return processOwnerAt(0).then(
      (_) => (
        prunedRecords: List<CapturedFrameRecord>.unmodifiable(prunedRecords),
        reclaimedBytes: reclaimedBytes,
      ),
    );
  }

  /// Restores soft-pruned `<rawOwnerId>/negative.pruned.dng` -> `<rawOwnerId>/negative.dng`
  /// across ALL surviving siblings of each `effectiveRawOwnerId` in [prePruneSnapshots]
  /// in crash-safe index-first order (`0` bytes read into RAM when `negativeSizeBytes` is known).
  Future<List<CapturedFrameRecord>> restorePrunedFrameNegatives({
    required List<CapturedFrameRecord> prePruneSnapshots,
    required List<Map<String, Object?>> entries,
  }) {
    if (prePruneSnapshots.isEmpty) {
      return SynchronousFuture<List<CapturedFrameRecord>>(
        const <CapturedFrameRecord>[],
      );
    }
    return _ensureEntriesLoaded(entries).then((_) {
      final snapshotsByOwner = <String, List<CapturedFrameRecord>>{};
      final orderedOwners = <String>[];
      for (final snapshot in prePruneSnapshots) {
        final found = _lookupValidEntry(
          entries,
          snapshot.id,
          _callerRestorePruned,
        );
        final ownerId =
            found?.$3.effectiveRawOwnerId ?? snapshot.effectiveRawOwnerId;
        final bucket = snapshotsByOwner.putIfAbsent(ownerId, () {
          orderedOwners.add(ownerId);
          return <CapturedFrameRecord>[];
        });
        if (!bucket.any((s) => s.id == snapshot.id)) {
          bucket.add(snapshot);
        }
      }

      final stagedMoves = <({String prunedKey, String negativeKey})>[];
      final stagedManifests =
          <({String manifestKey, Uint8List manifestBytes})>[];
      final restoredRecords = <CapturedFrameRecord>[];

      Future<void> applyMovesAt(int index) {
        if (index >= stagedMoves.length) {
          return _writeManifestUpdatesSequentially(
            <({String key, Uint8List bytes})>[
              for (final m in stagedManifests)
                (key: m.manifestKey, bytes: m.manifestBytes),
            ],
          );
        }
        final move = stagedMoves[index];
        return _moveBlobReplacing(
          move.prunedKey,
          move.negativeKey,
        ).then((_) => applyMovesAt(index + 1));
      }

      Future<void> stageOwnerAt(int cursor) {
        if (cursor >= orderedOwners.length) {
          if (stagedMoves.isEmpty) {
            return SynchronousFuture<void>(null);
          }
          return writeRollIndex(entries).then((_) => applyMovesAt(0));
        }
        final ownerId = orderedOwners[cursor];
        final ownerSnapshots = snapshotsByOwner[ownerId]!;
        final siblings = _collectSiblingsForRawOwner(
          entries,
          ownerId,
          _callerRestorePruned,
        );
        if (siblings.isEmpty) {
          return stageOwnerAt(cursor + 1);
        }
        final prunedKey = CaptureRollPayloadIo.prunedNegativeBlobKey(ownerId);
        final negativeKey = CaptureRollPayloadIo.negativeBlobKey(ownerId);

        return _blobs.exists(prunedKey).then((prunedExists) {
          if (!prunedExists) {
            return stageOwnerAt(cursor + 1);
          }
          final knownSize = ownerSnapshots
              .map((s) => s.developed.negativeSizeBytes)
              .nonNulls
              .where((v) => v > 0)
              .firstOrNull;
          final Future<int?> resolveSize = knownSize != null
              ? SynchronousFuture<int?>(knownSize)
              : _blobs.read(prunedKey).then((bytes) => bytes?.length);

          return resolveSize.then((resolvedNegSize) {
            if (resolvedNegSize == null || resolvedNegSize <= 0) {
              return stageOwnerAt(cursor + 1);
            }
            stagedMoves.add((prunedKey: prunedKey, negativeKey: negativeKey));
            final sharedRawMeta = ownerSnapshots
                .map((s) => s.rawMetadata)
                .nonNulls
                .firstOrNull;

            Future<void> stageSiblingAt(int sibIdx) {
              if (sibIdx >= siblings.length) {
                return stageOwnerAt(cursor + 1);
              }
              final (entryIdx, rawEntry, existingEntry) = siblings[sibIdx];
              final matchingSnapshot = ownerSnapshots
                  .where((s) => s.id == existingEntry.id)
                  .firstOrNull;
              final baseSnapshot =
                  matchingSnapshot ??
                  _synthesizeRecordFromIndexEntry(
                    existingEntry,
                    rawEntry,
                  ).copyWith(rawMetadata: sharedRawMeta);
              final restoredRecord = _rebuildRestoredRecord(
                snapshot: baseSnapshot,
                existingEntry: existingEntry,
                resolvedNegSize: resolvedNegSize,
              );
              final updatedFiles = _withNegativeFileKey(
                existingEntry.files,
                negativeKey,
              );
              entries[entryIdx] = _buildPrunedOrRestoredIndexEntryJson(
                existingEntry: existingEntry,
                rawEntry: rawEntry,
                record: restoredRecord,
                updatedFiles: updatedFiles,
                negativeSizeBytes: resolvedNegSize,
              );
              return encodeRecordManifestPreservingScopes(
                restoredRecord,
                preferredManifestKey: updatedFiles.manifest,
              ).then((manifestBytes) {
                stagedManifests.add((
                  manifestKey: updatedFiles.manifest,
                  manifestBytes: manifestBytes,
                ));
                restoredRecords.add(restoredRecord);
                return stageSiblingAt(sibIdx + 1);
              });
            }

            return stageSiblingAt(0);
          });
        });
      }

      return stageOwnerAt(
        0,
      ).then((_) => List<CapturedFrameRecord>.unmodifiable(restoredRecords));
    });
  }

  static CapturedFrameRecord _rebuildRestoredRecord({
    required CapturedFrameRecord snapshot,
    required RollIndexEntry existingEntry,
    required int resolvedNegSize,
  }) {
    final s = snapshot.developed;
    final restoredSummary = s.hasNegative
        ? s
        : DevelopedFrameSummary(
            width: s.width,
            height: s.height,
            previewBmpBytes: s.previewBmpBytes,
            ungradedBmpBytes: s.hasInMemoryUngradedPreview
                ? s.ungradedBmpBytes
                : null,
            scopes: s.scopes,
            executionBackend: s.executionBackend,
            processingTimeMs: s.processingTimeMs,
            developedSizeBytes: existingEntry.isRawOnly
                ? 0
                : s.developedSizeBytes,
            negativeSizeBytes: resolvedNegSize,
          );
    return snapshot.copyWith(
      developed: restoredSummary,
      rawMetadata: snapshot.rawMetadata,
      cropFactor: snapshot.cropFactor,
      showFullNegative: snapshot.showFullNegative,
      exportBasename: existingEntry.exportBasename ?? snapshot.exportBasename,
      savedJpegLibraryUri: existingEntry.savedLibraryUri,
      clearSavedJpegLibraryUri: existingEntry.savedLibraryUri == null,
      savedDngLibraryUri: existingEntry.savedDngLibraryUri,
      clearSavedDngLibraryUri: existingEntry.savedDngLibraryUri == null,
      savedPhotosLibraryUri: existingEntry.savedPhotosLibraryUri,
      clearSavedPhotosLibraryUri: existingEntry.savedPhotosLibraryUri == null,
      savedRecipeHash: existingEntry.savedRecipeHash,
      hasUnsavedEdits: existingEntry.hasUnsavedEdits,
      isImported: existingEntry.isImported,
      photoFormat: PhotoFileFormat.fromNameOrJpeg(existingEntry.photoFormat),
      trashedAt: existingEntry.trashedAt,
      clearTrashedAt: existingEntry.trashedAt == null,
      stackId: existingEntry.stackId ?? snapshot.stackId,
      rawOwnerId: existingEntry.rawOwnerId ?? snapshot.rawOwnerId,
      renderOrdinal: existingEntry.renderOrdinal,
      isRawOnly: existingEntry.isRawOnly,
    );
  }

  /// Permanently deletes soft-pruned `<rawOwnerId>/negative.pruned.dng` blobs for [frameIds].
  Future<void> purgePrunedFrameNegatives(
    Iterable<String> frameIds, {
    List<Map<String, Object?>>? entries,
  }) {
    final resolvedOwners = <String>{};
    for (final id in frameIds) {
      if (id.isEmpty) {
        continue;
      }
      resolvedOwners.add(id);
      resolvedOwners.add(stripRollRenderVariantSuffix(id));
      if (entries != null) {
        for (final raw in entries) {
          if (rawRollEntryId(raw) == id) {
            final owner = rawRollEntryRawOwnerId(raw);
            if (owner != null && owner.isNotEmpty) {
              resolvedOwners.add(owner);
            }
          }
        }
      }
    }
    return _deletePrunedKeys(resolvedOwners, onlyIfPresent: false);
  }

  /// Sweeps and deletes any orphaned `<id>/negative.pruned.dng` blobs on non-negative
  /// frames during cold-boot restore (`S38.2` / `S39.3`).
  Future<void> sweepOrphanedPrunedNegatives(Iterable<String> frameIds) =>
      _deletePrunedKeys(frameIds, onlyIfPresent: true);

  Future<void> _deletePrunedKeys(
    Iterable<String> frameIds, {
    required bool onlyIfPresent,
  }) {
    final keys = frameIds
        .where((id) => id.isNotEmpty)
        .toSet()
        .map(CaptureRollPayloadIo.prunedNegativeBlobKey)
        .toList(growable: false);
    if (!onlyIfPresent) {
      return _deleteKeysSequentially(keys);
    }
    Future<void> sweepAt(int index) {
      if (index >= keys.length) {
        return SynchronousFuture<void>(null);
      }
      final key = keys[index];
      return _blobs
          .exists(key)
          .then(
            (present) => present
                ? _blobs.delete(key).then((_) => sweepAt(index + 1))
                : sweepAt(index + 1),
          );
    }

    return sweepAt(0);
  }

  static Map<String, Object?> _buildPrunedOrRestoredIndexEntryJson({
    required RollIndexEntry existingEntry,
    required Map<String, Object?> rawEntry,
    required CapturedFrameRecord record,
    required RollFrameFiles updatedFiles,
    required int? negativeSizeBytes,
  }) {
    final entry = CaptureRollPayloadIo._serializeIndexEntryFromRecord(
      record: record,
      files: updatedFiles,
      developedSizeBytes: existingEntry.isRawOnly
          ? 0
          : existingEntry.developedSizeBytes,
      negativeSizeBytes: negativeSizeBytes,
      width: existingEntry.width,
      height: existingEntry.height,
      executionBackend: existingEntry.executionBackend,
      processingTimeMs: existingEntry.processingTimeMs,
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
      if (!entry.containsKey(key) && rawEntry[key] != null) {
        entry[key] = rawEntry[key];
      }
    }
    return entry;
  }

  static List<String> _ownRenderDeletionKeys(String frameId) {
    String key(String name) =>
        '$frameId${StorageConstants.rollKeySeparator}$name';
    return <String>[
      key(StorageConstants.rollDevelopedFileName),
      key(StorageConstants.rollDevelopedWebpFileName),
      key(StorageConstants.rollDevelopedJxlFileName),
      key(StorageConstants.rollPreviewJpegFileName),
      key(StorageConstants.rollPreviewFileName),
      key(StorageConstants.rollUngradedJpegFileName),
      key(StorageConstants.rollUngradedFileName),
      key(StorageConstants.rollRecipeFileName),
      key(StorageConstants.rollManifestFileName),
      key(StorageConstants.rollFramedCameraRollFileName),
    ];
  }

  static List<String> _fullFrameDeletionKeys(String frameId) {
    String key(String name) =>
        '$frameId${StorageConstants.rollKeySeparator}$name';
    return <String>[
      key(StorageConstants.rollNegativeFileName),
      CaptureRollPayloadIo.prunedNegativeBlobKey(frameId),
      key(StorageConstants.rollOriginalJpegFileName),
      ..._ownRenderDeletionKeys(frameId),
      frameId,
    ];
  }

  /// Reference-counted permanent deletion across [deletedIds] (`S61.1`):
  /// - Commits `roll_index.json` with [deletedIds] removed first.
  /// - Preserves `<rawOwnerId>/negative.dng` (and `original.jpg` / `.pruned.dng`)
  ///   whenever ANY surviving active or trashed entry in [entries] still references
  ///   `effectiveRawOwnerId == rawOwnerId`.
  /// - Deletes the entire `<rawOwnerId>/` directory and negative payloads as soon
  ///   as the LAST referencing sibling is permanently deleted (zero orphan DNGs).
  Future<void> deleteFramesRefCounted({
    required Set<String> deletedIds,
    required List<Map<String, Object?>> entries,
  }) {
    if (deletedIds.isEmpty) {
      return SynchronousFuture<void>(null);
    }
    return _ensureEntriesLoaded(entries).then((_) {
      final affectedRawOwnerIds = <String>{};
      for (final deletedId in deletedIds) {
        affectedRawOwnerIds.add(deletedId);
        affectedRawOwnerIds.add(stripRollRenderVariantSuffix(deletedId));
      }
      for (final raw in entries) {
        final id = rawRollEntryId(raw);
        if (id != null && deletedIds.contains(id)) {
          final owner = rawRollEntryRawOwnerId(raw);
          if (owner != null && owner.isNotEmpty) {
            affectedRawOwnerIds.add(owner);
          }
        }
      }

      entries.removeWhere((raw) => deletedIds.contains(rawRollEntryId(raw)));

      final survivingEntryIds = <String>{
        for (final raw in entries)
          if (rawRollEntryId(raw) != null) rawRollEntryId(raw)!,
      };
      final survivingRawOwnerIds = <String>{
        for (final raw in entries)
          if (rawRollEntryRawOwnerId(raw) != null) rawRollEntryRawOwnerId(raw)!,
      };

      final keysToDelete = <String>[];
      for (final deletedId in deletedIds) {
        if (survivingRawOwnerIds.contains(deletedId)) {
          keysToDelete.addAll(_ownRenderDeletionKeys(deletedId));
        } else {
          keysToDelete.addAll(_fullFrameDeletionKeys(deletedId));
        }
      }
      for (final ownerId in affectedRawOwnerIds) {
        if (!deletedIds.contains(ownerId) &&
            !survivingEntryIds.contains(ownerId) &&
            !survivingRawOwnerIds.contains(ownerId)) {
          keysToDelete.addAll(_fullFrameDeletionKeys(ownerId));
        }
      }

      return writeRollIndex(
        entries,
      ).then((_) => _deleteKeysSequentially(keysToDelete));
    });
  }

  /// Permanently deletes a video clip's poster blob, clip directory, and any
  /// unshared negative video, developed positive video, and XMP sidecar files.
  Future<void> deleteVideoClipPayloads(
    VideoRollItem clip, {
    bool keepSharedSourceVideo = false,
    bool keepSharedSidecar = false,
    bool keepSharedLogPoster = false,
  }) {
    final posterJpgKey =
        '${clip.id}${StorageConstants.rollKeySeparator}${StorageConstants.rollVideoPosterJpegFileName}';
    final posterBmpKey =
        '${clip.id}${StorageConstants.rollKeySeparator}${StorageConstants.rollVideoPosterFileName}';
    final rawLogPosterKey =
        '${clip.effectiveStackId}${StorageConstants.rollKeySeparator}${StorageConstants.rollVideoRawLogPosterFileName}';
    final rollRoot = _blobs.describe('');
    String normalizeClipKey(String rawPath) {
      if (rollRoot.isNotEmpty && rawPath.startsWith(rollRoot)) {
        var rel = rawPath.substring(rollRoot.length);
        while (rel.startsWith('/') || rel.startsWith(r'\')) {
          rel = rel.substring(1);
        }
        if (rel.isNotEmpty) {
          return rel.replaceAll(r'\', StorageConstants.rollKeySeparator);
        }
      }
      return rawPath;
    }

    return _deleteKeysSequentially(
      <String>{
        posterJpgKey,
        posterBmpKey,
        if (!keepSharedLogPoster) rawLogPosterKey,
        if (!keepSharedLogPoster || clip.id != clip.effectiveStackId) clip.id,
        if (!keepSharedSourceVideo && clip.videoFilePath.isNotEmpty)
          normalizeClipKey(clip.videoFilePath),
        if (clip.developedVideoPath != null &&
            clip.developedVideoPath!.isNotEmpty &&
            (!keepSharedSourceVideo ||
                clip.developedVideoPath != clip.videoFilePath))
          normalizeClipKey(clip.developedVideoPath!),
        if (!keepSharedSidecar &&
            clip.xmpSidecarPath != null &&
            clip.xmpSidecarPath!.isNotEmpty)
          normalizeClipKey(clip.xmpSidecarPath!),
      }.toList(growable: false),
    );
  }
}
