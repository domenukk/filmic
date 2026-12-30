part of 'capture_roll_payload_io.dart';

/// Frame manifest synthesis, lazy scope hydration, and legacy roll-frame
/// restoration helpers for [CaptureRollPayloadIo].
extension CaptureRollRestoreIoX on CaptureRollPayloadIo {
  static const String _manifestScopesLogPrefix =
      'CaptureRollStore.loadFrameScopesFromManifest: ';
  static const String _manifestMissingSuffix = ' is missing or empty';

  /// Restores a single frame entry at [position]:
  /// - v2 entries (`entry.hasSummaryMetadata`): reconstructed directly from
  ///   `roll_index.json` without reading `manifest.json` or `recipe.filmic`!
  /// - Legacy v1 entries: falls back to reading `manifest.json` and `recipe.filmic`.
  Future<RollFrameRestoreOutcome> restoreFramePayloads(
    Map<String, Object?> raw,
    int position, {
    required bool eagerPreview,
  }) {
    final RollIndexEntry entry;
    try {
      entry = RollIndexEntry.fromJson(raw);
    } on FormatException catch (err) {
      return SynchronousFuture<RollFrameRestoreOutcome>(
        _damaged(
          rawRollEntryId(raw) ??
              '${CaptureRollPayloadIo._fallbackEntryIdPrefix}$position',
          RollDamageKind.indexEntryInvalid,
          err.toString(),
          StorageConstants.rollIndexFileName,
        ),
      );
    }
    if (entry.hasSummaryMetadata) {
      return _restoreFromIndexSummary(
        entry: entry,
        raw: raw,
        eagerPreview: eagerPreview,
      );
    }
    return _restoreLegacyFramePayloads(
      entry: entry,
      raw: raw,
      eagerPreview: eagerPreview,
    );
  }

  Future<RollFrameRestoreOutcome> _restoreFromIndexSummary({
    required RollIndexEntry entry,
    required Map<String, Object?> raw,
    required bool eagerPreview,
  }) {
    final files = entry.files;
    final negativeKey = files.negative;
    final developedKey = files.developed;
    return CaptureRollPayloadIo.parallelSyncAware<Object?>(<Future<Object?>>[
      negativeKey != null
          ? _blobs.exists(negativeKey)
          : SynchronousFuture<bool>(true),
      (!entry.isRawOnly && developedKey != null)
          ? _blobs.exists(developedKey)
          : SynchronousFuture<bool>(false),
      eagerPreview
          ? readPreview(entry.id, preferredKey: files.preview)
          : SynchronousFuture<Uint8List?>(Uint8List(0)),
    ]).then((ioResults) {
      final hasNeg = ioResults[0]! as bool;
      final hasDev = ioResults[1]! as bool;
      final previewBytes = ioResults[2] as Uint8List?;

      final Future<({bool hasNeg, bool degradedToPrunedJpeg})> negResolution =
          (negativeKey != null && !hasNeg)
          ? _recoverMissingNegativeOnRestore(
              rawOwnerId: entry.effectiveRawOwnerId,
              negativeKey: negativeKey,
              hasDevelopedJpeg: !entry.isRawOnly && hasDev,
            )
          : SynchronousFuture<({bool hasNeg, bool degradedToPrunedJpeg})>((
              hasNeg: hasNeg,
              degradedToPrunedJpeg: false,
            ));
      return negResolution.then((resolvedNeg) {
        final missing = <String>[
          if (negativeKey != null &&
              !resolvedNeg.hasNeg &&
              !resolvedNeg.degradedToPrunedJpeg)
            negativeKey,
          if (!entry.isRawOnly && (developedKey == null || !hasDev))
            developedKey ??
                '${entry.id}${StorageConstants.rollKeySeparator}${StorageConstants.rollDevelopedFileName}',
          if (eagerPreview && previewBytes == null) files.preview,
        ];
        if (missing.isNotEmpty) {
          return _damaged(
            entry.id,
            RollDamageKind.missingFile,
            missing.join(CaptureRollPayloadIo._missingFilesSeparator),
            missing.first,
          );
        }
        final (
          enums,
          enumErr,
        ) = _decodeOrDamaged<
          (CaptureMode, FilmStockId, HardwareCameraCaptureTier?)
        >(
          () => (
            CaptureMode.values.byName(entry.captureMode),
            parseFilmStockId(entry.stockId),
            entry.captureTier == null
                ? null
                : HardwareCameraCaptureTier.values.byName(entry.captureTier!),
          ),
          entry.id,
          RollDamageKind.indexEntryInvalid,
          StorageConstants.rollIndexFileName,
        );
        if (enumErr != null) {
          return RollFrameDamaged(enumErr);
        }
        final (_, stockId, _) = enums!;
        final preset = _bridge.presetForStock(stockId);
        final recipe = entry.recipeJson != null
            ? _bridge.resolveRecipeOrDefault(entry.recipeJson)
            : (entry.iso != null && entry.iso != preset.recipe.iso
                  ? preset.recipe.copyWith(iso: entry.iso)
                  : preset.recipe);
        final manifest = _manifestFromIndexSummary(entry);
        return RollFrameRestored(
          _buildRestoredRecord(
            entry: entry,
            enums: enums,
            preset: preset,
            recipe: recipe,
            manifest: manifest,
            previewBytes: previewBytes ?? Uint8List(0),
            raw: raw,
            degradedToPrunedJpeg: resolvedNeg.degradedToPrunedJpeg,
          ),
        );
      });
    });
  }

  /// Moves an unreadable index aside (bytes untouched) so the next capture
  /// starts a fresh index without overwriting it.
  Future<DamagedRollEntry> moveAsideUnreadableIndex(FormatException err) {
    final damagedKey =
        '${StorageConstants.rollIndexFileName}'
        '${StorageConstants.damagedFileSuffix}'
        '${CaptureRollPayloadIo._damagedSeparator}'
        '${DateTime.now().millisecondsSinceEpoch}';
    return _blobs.move(StorageConstants.rollIndexFileName, damagedKey).then((
      _,
    ) {
      final entry = _damagedEntry(
        StorageConstants.rollIndexFileName,
        RollDamageKind.indexUnreadable,
        err.toString(),
        damagedKey,
      );
      CaptureRollPayloadIo.reportDamagedEntry(entry);
      return entry;
    });
  }

  /// Lazily reads `<frameId>/manifest.json` on IO and returns its persisted
  /// [FrameScopes] (256-bin RGB/Luma histograms, 64-column waveform, 4,096-bin
  /// 2D `OKab` vectorscope, 12,288-bin 2D RGB parade, clipping ratios, and AWB
  /// telemetry), logging and returning `null` if missing or unreadable.
  Future<FrameScopes?> loadFrameScopesFromManifest(
    String frameId, {
    String? preferredKey,
  }) {
    final manifestKey =
        preferredKey ??
        '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollManifestFileName}';
    return _blobs.read(manifestKey).then((bytes) {
      if (bytes == null || bytes.isEmpty) {
        debugPrint(
          '$_manifestScopesLogPrefix$manifestKey$_manifestMissingSuffix',
        );
        return null;
      }
      try {
        final manifest = decodeDevelopedFrameManifest(json: utf8.decode(bytes));
        return manifest.scopes;
      } on ManifestCodecError catch (err) {
        debugPrint(
          '$_manifestScopesLogPrefix$manifestKey'
          '${CaptureRollPayloadIo._codecDetailSeparator}'
          '${err.kind.name}${CaptureRollPayloadIo._codecDetailSeparator}${err.detail}',
        );
        return null;
      } on Object catch (err, stack) {
        debugPrint(
          '$_manifestScopesLogPrefix$manifestKey'
          '${CaptureRollPayloadIo._codecDetailSeparator}$err\n$stack',
        );
        return null;
      }
    });
  }

  /// Encodes `<frameId>/manifest.json` for [record], preserving any persisted
  /// on-disk [FrameScopes] when [record] holds an unhydrated cold-boot summary.
  Future<Uint8List> encodeRecordManifestPreservingScopes(
    CapturedFrameRecord record, {
    String? preferredManifestKey,
  }) {
    if (CaptureRollPayloadIo.hasHydratedScopes(record.developed.scopes)) {
      return SynchronousFuture<Uint8List>(
        CaptureRollPayloadIo._encodeRecordManifestBytes(record),
      );
    }
    return loadFrameScopesFromManifest(
      record.id,
      preferredKey: preferredManifestKey,
    ).then(
      (diskScopes) => CaptureRollPayloadIo._encodeManifestBytes(
        width: record.developed.width,
        height: record.developed.height,
        executionBackend: record.developed.executionBackend,
        processingTimeMs: record.developed.processingTimeMs,
        scopes: diskScopes ?? record.developed.scopes,
        rawMetadata: record.rawMetadata,
        gps: record.gps,
        stackId: record.stackId,
        rawOwnerId: record.rawOwnerId,
        renderOrdinal: record.renderOrdinal,
        isRawOnly: record.isRawOnly,
      ),
    );
  }

  DevelopedFrameManifest _manifestFromIndexSummary(RollIndexEntry entry) {
    final scopes = FrameScopes(
      lumaHistogram: Uint32List(_emptyHistogramBins),
      redHistogram: Uint32List(_emptyHistogramBins),
      greenHistogram: Uint32List(_emptyHistogramBins),
      blueHistogram: Uint32List(_emptyHistogramBins),
      waveformColumns: const <WaveformColumn>[],
      shadowClippingRatio: 0.0,
      highlightClippingRatio: 0.0,
      meanLumaIre: entry.meanLumaIre ?? 0.0,
      dynamicRangeStops: entry.dynamicRangeStops ?? 0.0,
      focusSharpnessScore: entry.focusSharpnessScore ?? 0.0,
      estimatedTemperatureK: entry.awbTempK ?? 0.0,
      estimatedTint: entry.awbTint ?? 0.0,
      vectorscopeBins: Float32List(0),
      rgbParadeBins: Float32List(0),
    );
    final persistedCfa = entry.cfaPattern?.trim() ?? '';
    final rawMeta = (entry.hasNegative && persistedCfa.isNotEmpty)
        ? RawMetadataInfo(
            make: entry.rawMake ?? '',
            model: entry.rawModel ?? '',
            width: entry.rawWidth ?? entry.width ?? 0,
            height: entry.rawHeight ?? entry.height ?? 0,
            cfaPattern: persistedCfa,
            wbCoeffs: Float32List(0),
            blackLevels: Uint16List(0),
            whiteLevels: Uint16List(0),
          )
        : null;
    final gps = (entry.gpsLat != null && entry.gpsLon != null)
        ? GpsCoordinates(
            latitudeDeg: entry.gpsLat!,
            longitudeDeg: entry.gpsLon!,
            altitudeM: entry.gpsAlt,
            timestampUtcUnixS: entry.gpsTimeUtcS != null
                ? BigInt.from(entry.gpsTimeUtcS!)
                : null,
          )
        : null;
    final base = buildDevelopedFrameManifest(
      width: entry.width ?? 0,
      height: entry.height ?? 0,
      executionBackend: entry.executionBackend ?? '',
      processingTimeMs: entry.processingTimeMs ?? 0.0,
      scopes: scopes,
      rawMetadata: rawMeta,
      gps: gps,
    );
    return DevelopedFrameManifest(
      formatVersion: base.formatVersion,
      width: base.width,
      height: base.height,
      executionBackend: base.executionBackend,
      processingTimeMs: base.processingTimeMs,
      scopes: base.scopes,
      rawMetadata: base.rawMetadata,
      gps: base.gps,
      stackId: entry.stackId,
      rawOwnerId: entry.rawOwnerId,
      renderOrdinal: entry.renderOrdinal,
      isRawOnly: entry.isRawOnly,
    );
  }

  Future<RollFrameRestoreOutcome> _restoreLegacyFramePayloads({
    required RollIndexEntry entry,
    required Map<String, Object?> raw,
    required bool eagerPreview,
  }) {
    final files = entry.files;
    final negativeKey = files.negative;
    final originalJpegKey = files.originalJpeg;
    final developedKey = files.developed;
    final ungradedKey = files.ungraded;
    return CaptureRollPayloadIo.parallelSyncAware<Object?>(<Future<Object?>>[
      negativeKey != null
          ? _blobs.exists(negativeKey)
          : SynchronousFuture<bool>(true),
      originalJpegKey != null
          ? _blobs.exists(originalJpegKey)
          : SynchronousFuture<bool>(true),
      (!entry.isRawOnly && developedKey != null)
          ? _blobs.exists(developedKey)
          : SynchronousFuture<bool>(false),
      ungradedKey != null
          ? _blobs.exists(ungradedKey)
          : SynchronousFuture<bool>(true),
      !eagerPreview
          ? _blobs.exists(files.preview)
          : SynchronousFuture<bool>(true),
      _blobs.read(files.manifest),
      _blobs.read(files.recipe),
      eagerPreview
          ? readPreview(entry.id, preferredKey: files.preview)
          : SynchronousFuture<Uint8List?>(Uint8List(0)),
    ]).then((ioResults) {
      final hasNeg = ioResults[0]! as bool;
      final hasOrig = ioResults[1]! as bool;
      final hasDev = ioResults[2]! as bool;
      final hasUngraded = ioResults[3]! as bool;
      final hasLazyPreview = ioResults[4]! as bool;
      final manifestBytes = ioResults[5] as Uint8List?;
      final recipeBytes = ioResults[6] as Uint8List?;
      final previewBytes = ioResults[7] as Uint8List?;

      final Future<({bool hasNeg, bool degradedToPrunedJpeg})> negResolution =
          (negativeKey != null && !hasNeg)
          ? _recoverMissingNegativeOnRestore(
              rawOwnerId: entry.effectiveRawOwnerId,
              negativeKey: negativeKey,
              hasDevelopedJpeg: !entry.isRawOnly && hasDev,
            )
          : SynchronousFuture<({bool hasNeg, bool degradedToPrunedJpeg})>((
              hasNeg: hasNeg,
              degradedToPrunedJpeg: false,
            ));
      return negResolution.then((resolvedNeg) {
        final missing = <String>[
          if (negativeKey != null &&
              !resolvedNeg.hasNeg &&
              !resolvedNeg.degradedToPrunedJpeg)
            negativeKey,
          if (originalJpegKey != null && !hasOrig) originalJpegKey,
          if (!entry.isRawOnly && (developedKey == null || !hasDev))
            developedKey ??
                '${entry.id}${StorageConstants.rollKeySeparator}${StorageConstants.rollDevelopedFileName}',
          if ((eagerPreview && previewBytes == null) ||
              (!eagerPreview && !hasLazyPreview))
            files.preview,
          if (ungradedKey != null && !hasUngraded) ungradedKey,
          if (recipeBytes == null) files.recipe,
          if (manifestBytes == null) files.manifest,
        ];
        if (missing.isNotEmpty) {
          return _damaged(
            entry.id,
            RollDamageKind.missingFile,
            missing.join(CaptureRollPayloadIo._missingFilesSeparator),
            missing.first,
          );
        }

        final (
          manifest,
          manifestErr,
        ) = _decodeOrDamaged<DevelopedFrameManifest>(
          () => decodeDevelopedFrameManifest(json: utf8.decode(manifestBytes!)),
          entry.id,
          RollDamageKind.manifestUnreadable,
          files.manifest,
        );
        if (manifestErr != null) {
          return RollFrameDamaged(manifestErr);
        }
        final (recipe, recipeErr) = _decodeOrDamaged<FilmRecipe>(
          () => _bridge.fromJson(utf8.decode(recipeBytes!)),
          entry.id,
          RollDamageKind.recipeUnreadable,
          files.recipe,
        );
        if (recipeErr != null) {
          return RollFrameDamaged(recipeErr);
        }
        final (
          enums,
          enumErr,
        ) = _decodeOrDamaged<
          (CaptureMode, FilmStockId, HardwareCameraCaptureTier?)
        >(
          () => (
            CaptureMode.values.byName(entry.captureMode),
            parseFilmStockId(entry.stockId),
            entry.captureTier == null
                ? null
                : HardwareCameraCaptureTier.values.byName(entry.captureTier!),
          ),
          entry.id,
          RollDamageKind.indexEntryInvalid,
          StorageConstants.rollIndexFileName,
        );
        if (enumErr != null) {
          return RollFrameDamaged(enumErr);
        }
        final preset = _bridge.presetForStock(enums!.$2);
        return RollFrameRestored(
          _buildRestoredRecord(
            entry: entry,
            enums: enums,
            preset: preset,
            recipe: recipe!,
            manifest: manifest!,
            previewBytes: previewBytes ?? Uint8List(0),
            raw: raw,
            degradedToPrunedJpeg: resolvedNeg.degradedToPrunedJpeg,
          ),
        );
      });
    });
  }

  Future<({bool hasNeg, bool degradedToPrunedJpeg})>
  _recoverMissingNegativeOnRestore({
    required String rawOwnerId,
    required String negativeKey,
    required bool hasDevelopedJpeg,
  }) {
    final prunedKey = CaptureRollPayloadIo.prunedNegativeBlobKey(rawOwnerId);
    return _blobs.exists(prunedKey).then((prunedExists) {
      if (prunedExists) {
        return _moveBlobReplacing(prunedKey, negativeKey)
            .then((_) => _blobs.exists(negativeKey))
            .then(
              (restoredHasNeg) => (
                hasNeg: restoredHasNeg,
                degradedToPrunedJpeg: !restoredHasNeg && hasDevelopedJpeg,
              ),
            );
      }
      return SynchronousFuture<({bool hasNeg, bool degradedToPrunedJpeg})>((
        hasNeg: false,
        degradedToPrunedJpeg: hasDevelopedJpeg,
      ));
    });
  }

  (T?, DamagedRollEntry?) _decodeOrDamaged<T>(
    T Function() decode,
    String entryId,
    RollDamageKind kind,
    String key,
  ) {
    try {
      return (decode(), null);
    } on ManifestCodecError catch (err) {
      return (
        null,
        _damagedEntry(
          entryId,
          kind,
          '${err.kind.name}${CaptureRollPayloadIo._codecDetailSeparator}${err.detail}',
          key,
        ),
      );
    } on Object catch (err) {
      return (null, _damagedEntry(entryId, kind, err.toString(), key));
    }
  }

  CapturedFrameRecord _buildRestoredRecord({
    required RollIndexEntry entry,
    required (CaptureMode, FilmStockId, HardwareCameraCaptureTier?) enums,
    required FilmStockPreset preset,
    required FilmRecipe recipe,
    required DevelopedFrameManifest manifest,
    required Uint8List previewBytes,
    required Map<String, Object?> raw,
    required bool degradedToPrunedJpeg,
  }) {
    final (captureMode, _, captureTier) = enums;
    final hasIntactNegative = entry.hasNegative && !degradedToPrunedJpeg;
    final rawRollNumber = raw[FilmRollSessionJsonKeys.rollNumber];
    final rawRollFrameNumber = raw[FilmRollSessionJsonKeys.rollFrameNumber];
    final rawRollBypassed = raw[FilmRollSessionJsonKeys.rollCharacterBypassed];
    final restoredOrientation = entry.captureOrientation != null
        ? (CaptureOrientation.values
                  .where((o) => o.name == entry.captureOrientation)
                  .firstOrNull ??
              CaptureOrientation.deg0)
        : CaptureOrientation.deg0;
    final isRawOnly = entry.isRawOnly || manifest.isRawOnly;
    final resolvedOrdinal = entry.renderOrdinal > defaultRollRenderOrdinal
        ? entry.renderOrdinal
        : (manifest.renderOrdinal >= defaultRollRenderOrdinal
              ? manifest.renderOrdinal
              : entry.renderOrdinal);
    return CapturedFrameRecord(
      id: entry.id,
      timestampIso: entry.label,
      captureMode: captureMode,
      stockPreset: preset,
      recipeSnapshot: recipe,
      baseRecipeSnapshot: preset.recipe,
      developed: DevelopedFrameSummary(
        width: manifest.width,
        height: manifest.height,
        previewBmpBytes: previewBytes,
        scopes: manifest.scopes,
        executionBackend: manifest.executionBackend,
        processingTimeMs: manifest.processingTimeMs,
        developedSizeBytes: isRawOnly ? 0 : entry.developedSizeBytes,
        negativeSizeBytes: hasIntactNegative ? entry.negativeSizeBytes : null,
      ),
      shutterSpeedS: entry.shutterSpeedS,
      focusDistanceM: entry.focusDistanceM,
      lensFocalMm: entry.lensFocalMm,
      hasCalibratedFocalLength: entry.hasCalibratedFocalLength,
      lensApertureF: entry.lensApertureF,
      cropFactor: degradedToPrunedJpeg
          ? LayoutConstants.unscaledCropFactor
          : entry.cropFactor,
      capturedAt: entry.capturedAt,
      utcOffsetMinutes: entry.utcOffsetMinutes,
      userCaption: entry.userCaption,
      cameraMake: entry.rawMake,
      cameraModel: entry.rawModel,
      rawMetadata: hasIntactNegative ? manifest.rawMetadata : null,
      captureTier: captureTier,
      fallbackReason: entry.fallbackReason,
      captureOrientation: restoredOrientation,
      showFullNegative:
          !degradedToPrunedJpeg &&
          raw[_RollSaveMetadataKeys.showFullNegative] == true,
      rollNumber: rawRollNumber is int ? rawRollNumber : null,
      rollFrameNumber: rawRollFrameNumber is int
          ? rawRollFrameNumber
          : parseRollFrameNumber(entry.id),
      rollCharacterBypassed: rawRollBypassed == true,
      pushPullStop: FilmPushPullStop.fromNameOrBox(
        raw[FilmRollSessionJsonKeys.framePushPullStop],
      ),
      gps: manifest.gps,
      exportBasename: entry.exportBasename,
      savedJpegLibraryUri: entry.savedLibraryUri,
      savedDngLibraryUri: entry.savedDngLibraryUri,
      savedPhotosLibraryUri: entry.savedPhotosLibraryUri,
      savedRecipeHash: entry.savedRecipeHash,
      hasUnsavedEdits: entry.hasUnsavedEdits,
      isImported: entry.isImported,
      photoFormat: PhotoFileFormat.fromNameOrJpeg(entry.photoFormat),
      trashedAt: entry.trashedAt,
      stackId: entry.stackId ?? manifest.stackId,
      rawOwnerId: entry.rawOwnerId ?? manifest.rawOwnerId,
      renderOrdinal: resolvedOrdinal,
      isRawOnly: isRawOnly,
    );
  }

  DamagedRollEntry _damagedEntry(
    String id,
    RollDamageKind kind,
    String detail,
    String key,
  ) => DamagedRollEntry(
    id: id,
    kind: kind,
    detail: detail,
    location: _blobs.describe(key),
  );

  RollFrameDamaged _damaged(
    String id,
    RollDamageKind kind,
    String detail,
    String key,
  ) => RollFrameDamaged(_damagedEntry(id, kind, detail, key));
}
