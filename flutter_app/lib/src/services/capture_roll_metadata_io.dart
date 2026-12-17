part of 'capture_roll_payload_io.dart';

/// Lossless roll metadata updates and EXIF/XMP disk re-stamping (`S52.2a`) for
/// [CaptureRollPayloadIo].
extension CaptureRollMetadataIoX on CaptureRollPayloadIo {
  static const String _callerUpdateMetadata = 'updateFrameEditableMetadata';
  static const String _negativeSizeBytesField = 'negativeSizeBytes';
  static const int _utcZeroOffsetMinutes = 0;
  static const double _preserveExistingShutterSpeedS = 0.0;
  static const int _preserveExistingIso = 0;

  static String _firstNonEmpty(
    String? a,
    String? b,
    String? c, {
    required bool deferGenericFallbackToExistingBytes,
  }) {
    String? fallback;
    for (final candidate in <String?>[a, b, c]) {
      if (candidate != null) {
        final trimmed = candidate.trim();
        if (trimmed.isNotEmpty) {
          if (trimmed != AppConstants.appTitle) {
            return trimmed;
          }
          fallback ??= trimmed;
        }
      }
    }
    if (deferGenericFallbackToExistingBytes) {
      return '';
    }
    return fallback ?? '';
  }

  /// Builds the lossless EXIF/XMP re-stamp request for [record].
  ///
  /// When [existingEncodedBytes] is present, passes `shutterSpeedS: 0.0` and
  /// `iso: 0` so Rust `re_stamp_encoded_photo_metadata` preserves the shot's
  /// original EXIF `ExposureTime` and `ISOSpeedRatings` instead of overwriting
  /// them with preview values.
  @visibleForTesting
  static rust_meta.PhotoMetadataRestampRequest buildRestampRequest(
    CapturedFrameRecord record,
    RollIndexEntry existingEntry, {
    Uint8List? existingEncodedBytes,
  }) {
    final hasExistingBytes =
        existingEncodedBytes != null && existingEncodedBytes.isNotEmpty;
    final safeFocalMm = record.lensFocalMm.isFinite && record.lensFocalMm > 0.0
        ? record.lensFocalMm
        : 0.0;
    final captureTimestamp = record.capturedAt != null
        ? CaptureTimestamp(
            unixEpochMs: PlatformInt64Util.from(
              record.capturedAt!.toUtc().millisecondsSinceEpoch,
            ),
            utcOffsetMinutes: record.utcOffsetMinutes ?? _utcZeroOffsetMinutes,
          )
        : null;
    return rust_meta.PhotoMetadataRestampRequest(
      make: _firstNonEmpty(
        record.cameraMake,
        record.rawMetadata?.make,
        existingEntry.rawMake,
        deferGenericFallbackToExistingBytes: hasExistingBytes,
      ),
      model: _firstNonEmpty(
        record.cameraModel,
        record.rawMetadata?.model,
        existingEntry.rawModel,
        deferGenericFallbackToExistingBytes: hasExistingBytes,
      ),
      lensModel: record.lensLabel,
      shutterSpeedS: hasExistingBytes
          ? _preserveExistingShutterSpeedS
          : record.shutterSpeedS,
      iso: hasExistingBytes ? _preserveExistingIso : record.recipeSnapshot.iso,
      focalLengthMm: safeFocalMm,
      focalLength35MmEquiv: safeFocalMm > 0.0 ? safeFocalMm.round() : 0,
      apertureFNumber: record.lensApertureF,
      captureTimestamp: captureTimestamp,
      gps: record.gps,
      userCaption: record.userCaption,
      recipe: record.recipeSnapshot,
      stockId: record.stockPreset.id,
    );
  }

  Future<({String key, Uint8List bytes})?> _readDevelopedBlobForRestamp(
    String frameId,
    String indexedDevelopedKey,
  ) {
    final jpgKey =
        '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollDevelopedFileName}';
    final webpKey =
        '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollDevelopedWebpFileName}';
    final jxlKey =
        '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollDevelopedJxlFileName}';
    final candidates = <String>{indexedDevelopedKey, jpgKey, webpKey, jxlKey}
        .toList(growable: false);
    Future<({String key, Uint8List bytes})?> probeAt(int index) {
      if (index >= candidates.length) {
        return SynchronousFuture<({String key, Uint8List bytes})?>(null);
      }
      final key = candidates[index];
      return _blobs.read(key).then((bytes) {
        if (bytes != null && bytes.isNotEmpty) {
          return (key: key, bytes: bytes);
        }
        return probeAt(index + 1);
      });
    }

    return probeAt(0);
  }

  Future<int?> _restampDevelopedBlobIfPresent(
    CapturedFrameRecord record,
    RollIndexEntry existingEntry,
  ) {
    final developedKey = existingEntry.files.developed;
    if (existingEntry.isRawOnly || developedKey == null) {
      return SynchronousFuture<int?>(0);
    }
    return _readDevelopedBlobForRestamp(record.id, developedKey)
        .then((foundBlob) {
      if (foundBlob == null) {
        return SynchronousFuture<int?>(null);
      }
      if (!FilmicBridgeService.isInitialized) {
        return SynchronousFuture<int?>(foundBlob.bytes.length);
      }
      final bytes = foundBlob.bytes;
      final request = buildRestampRequest(
        record,
        existingEntry,
        existingEncodedBytes: bytes,
      );
      final restampFuture = isNativeRustOffloadSynchronous
          ? SynchronousFuture<Uint8List>(
              _bridge.reStampEncodedPhotoMetadata(
                encodedBytes: bytes,
                request: request,
              ),
            )
          : runNativeRustOffload(
              _buildRestampEncodedPhotoTask(bytes, request),
            );
      return restampFuture.then(
        (restamped) => _blobs
            .write(foundBlob.key, restamped)
            .then((_) => restamped.length),
      );
    });
  }

  static Uint8List Function() _buildRestampEncodedPhotoTask(
    Uint8List encodedBytes,
    rust_meta.PhotoMetadataRestampRequest request,
  ) =>
      () => const FilmicBridgeService().reStampEncodedPhotoMetadata(
            encodedBytes: encodedBytes,
            request: request,
          );

  static Uint8List Function() _buildRestampDngTask({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required GpsCoordinates? gps,
    required String? userCaption,
    required CaptureTimestamp? captureTimestamp,
  }) =>
      () => const FilmicBridgeService().reStampDngMetadata(
            dngBytes: dngBytes,
            recipe: recipe,
            stockId: stockId,
            gps: gps,
            userCaption: userCaption,
            captureTimestamp: captureTimestamp,
          );

  Future<int?> _restampNegativeBlobIfPresent(
    CapturedFrameRecord record,
    RollIndexEntry existingEntry,
  ) {
    final negativeKey = existingEntry.files.negative;
    if (negativeKey == null) {
      return SynchronousFuture<int?>(null);
    }
    return _blobs.read(negativeKey).then((dngBytes) {
      if (dngBytes == null || dngBytes.isEmpty) {
        return SynchronousFuture<int?>(existingEntry.negativeSizeBytes);
      }
      if (!FilmicBridgeService.isInitialized) {
        return SynchronousFuture<int?>(dngBytes.length);
      }
      final recipe = record.recipeSnapshot;
      final stockId = record.stockPreset.id;
      final gps = record.gps;
      final userCaption = record.userCaption;
      final captureTimestamp = record.capturedAt != null
          ? CaptureTimestamp(
              unixEpochMs: PlatformInt64Util.from(
                record.capturedAt!.toUtc().millisecondsSinceEpoch,
              ),
              utcOffsetMinutes:
                  record.utcOffsetMinutes ?? _utcZeroOffsetMinutes,
            )
          : null;
      final restampFuture = isNativeRustOffloadSynchronous
          ? SynchronousFuture<Uint8List>(
              _bridge.reStampDngMetadata(
                dngBytes: dngBytes,
                recipe: recipe,
                stockId: stockId,
                gps: gps,
                userCaption: userCaption,
                captureTimestamp: captureTimestamp,
              ),
            )
          : runNativeRustOffload(
              _buildRestampDngTask(
                dngBytes: dngBytes,
                recipe: recipe,
                stockId: stockId,
                gps: gps,
                userCaption: userCaption,
                captureTimestamp: captureTimestamp,
              ),
            );
      return restampFuture.then(
        (restampedDng) => _blobs
            .write(negativeKey, restampedDng)
            .then((_) => restampedDng.length),
      );
    });
  }

  /// Updates `roll_index.json` and `<frameId>/manifest.json` for [record], and
  /// losslessly re-stamps EXIF/XMP on `<frameId>/developed.{jpg,webp}` and
  /// `TAG_XMP` / EXIF timestamp on `<frameId>/negative.dng` when present.
  Future<
      ({
        int? developedSizeBytes,
        int? negativeSizeBytes
      })?> updateFrameEditableMetadata({
    required CapturedFrameRecord record,
    required List<Map<String, Object?>> entries,
  }) =>
      _ensureEntriesLoaded(entries).then((_) {
        final found = CaptureRollPruneAndDeleteIoX._lookupValidEntry(
          entries,
          record.id,
          _callerUpdateMetadata,
        );
        if (found == null) {
          return SynchronousFuture<
              ({int? developedSizeBytes, int? negativeSizeBytes})?>(null);
        }
        final (idx, rawEntry, existingEntry) = found;
        return _restampDevelopedBlobIfPresent(record, existingEntry)
            .then((newDevelopedSize) {
          return _restampNegativeBlobIfPresent(record, existingEntry)
              .then((newNegativeSize) {
            final serializedRecipe = _bridge.toJson(record.recipeSnapshot);
            final defaultStockRecipe =
                _bridge.toJson(record.stockPreset.recipe);
            final customMinifiedRecipeJson =
                serializedRecipe == defaultStockRecipe
                    ? null
                    : jsonEncode(jsonDecode(serializedRecipe));
            final recipeBytes =
                CaptureRollPayloadIo.encodeUtf8(serializedRecipe);
            return encodeRecordManifestPreservingScopes(
              record,
              preferredManifestKey: existingEntry.files.manifest,
            ).then((manifestBytes) {
              final updatedEntry =
                  CaptureRollPayloadIo._serializeIndexEntryFromRecord(
                record: record,
                files: existingEntry.files,
                developedSizeBytes:
                    newDevelopedSize ?? existingEntry.developedSizeBytes,
                negativeSizeBytes: existingEntry.files.negative != null
                    ? (newNegativeSize ?? existingEntry.negativeSizeBytes)
                    : null,
                width: existingEntry.width ?? record.developed.width,
                height: existingEntry.height ?? record.developed.height,
                executionBackend: existingEntry.executionBackend ??
                    record.developed.executionBackend,
                processingTimeMs: existingEntry.processingTimeMs ??
                    record.developed.processingTimeMs,
                customRecipeJson: customMinifiedRecipeJson,
                captureModeOverride: existingEntry.captureMode,
                captureOrientationOverride: existingEntry.captureOrientation,
                captureTierOverride: existingEntry.captureTier,
              );
              for (final key in const <String>[
                FilmRollSessionJsonKeys.rollNumber,
                FilmRollSessionJsonKeys.rollFrameNumber,
                FilmRollSessionJsonKeys.rollCharacterBypassed,
                FilmRollSessionJsonKeys.framePushPullStop,
              ]) {
                if (!updatedEntry.containsKey(key) && rawEntry[key] != null) {
                  updatedEntry[key] = rawEntry[key];
                }
              }
              entries[idx] = updatedEntry;
              final sharedNegKey = existingEntry.files.negative;
              if (sharedNegKey != null && newNegativeSize != null) {
                for (var s = 0; s < entries.length; s++) {
                  if (s != idx &&
                      rawRollEntryNegativeKey(entries[s]) == sharedNegKey) {
                    entries[s] = <String, Object?>{
                      ...entries[s],
                      _negativeSizeBytesField: newNegativeSize,
                    };
                  }
                }
              }
              return _blobs
                  .write(existingEntry.files.recipe, recipeBytes)
                  .then((_) =>
                      _blobs.write(existingEntry.files.manifest, manifestBytes))
                  .then((_) => writeRollIndex(entries))
                  .then(
                    (_) => (
                      developedSizeBytes: newDevelopedSize,
                      negativeSizeBytes: newNegativeSize,
                    ),
                  );
            });
          });
        });
      });
}
