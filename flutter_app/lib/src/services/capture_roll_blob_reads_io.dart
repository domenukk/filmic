part of 'capture_roll_payload_io.dart';

/// On-demand preview, JPEG, negative, and save-path readers for
/// [CaptureRollPayloadIo].
extension CaptureRollPayloadReadsIoX on CaptureRollPayloadIo {
  /// Loads the compact graded `preview.jpg` (falling back to legacy `preview.bmp`) of [frameId].
  Future<Uint8List?> readPreview(String frameId, {String? preferredKey}) {
    final primaryKey =
        preferredKey ??
        '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollPreviewJpegFileName}';
    return _blobs.read(primaryKey).then((bytes) {
      if (bytes != null && bytes.isNotEmpty) {
        return bytes;
      }
      final legacyKey =
          '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollPreviewFileName}';
      if (legacyKey == primaryKey) {
        return bytes;
      }
      return _blobs.read(legacyKey);
    });
  }

  /// Loads the full-resolution developed photo (`developed.jpg`, `developed.webp`, or `developed.jxl`) of [frameId].
  Future<Uint8List> readDevelopedJpeg(String frameId, {String? preferredKey}) {
    final jpgKey =
        '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollDevelopedFileName}';
    final webpKey =
        '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollDevelopedWebpFileName}';
    final jxlKey =
        '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollDevelopedJxlFileName}';
    final firstKey = preferredKey ?? jpgKey;
    final candidates = <String>{
      firstKey,
      jpgKey,
      webpKey,
      jxlKey,
    }.toList(growable: false);
    Future<Uint8List> probeAt(int index) {
      if (index >= candidates.length) {
        throw StateError(
          '${CaptureRollPayloadIo._disappearedPrefix}$firstKey${CaptureRollPayloadIo._disappearedSuffix}',
        );
      }
      return _blobs
          .read(candidates[index])
          .then((bytes) => bytes ?? probeAt(index + 1));
    }

    return probeAt(0);
  }

  static final Expando<_UngradedPreviewCacheState> _ungradedCacheByInstance =
      Expando<_UngradedPreviewCacheState>('ungradedPreviewCache');

  _UngradedPreviewCacheState get _ungradedCache =>
      _ungradedCacheByInstance[this] ??= _UngradedPreviewCacheState();

  /// Evicts any cached on-demand ungraded preview for [frameId] (e.g. after a
  /// frame re-develop or deletion) and prevents already in-flight reads from
  /// re-populating stale bytes into the LRU.
  void invalidateUngradedPreviewCache(String frameId) {
    final cache = _ungradedCacheByInstance[this];
    if (cache == null) {
      return;
    }
    final prefix = '$frameId|';
    cache.frameGenerations[frameId] =
        (cache.frameGenerations[frameId] ?? 0) + 1;
    cache.lru.removeWhere((key, _) => key.startsWith(prefix));
    cache.inFlight.removeWhere((key, _) => key.startsWith(prefix));
  }

  /// Loads (or generates on demand from `original.jpg` / `negative.dng`) the
  /// ungraded comparison preview of [frameId], with legacy `ungraded.bmp` fallback.
  ///
  /// Concurrent calls for the same frame coalesce onto a single in-flight read,
  /// and successful previews are kept in a bounded LRU so toggling A/B compare
  /// never re-develops the same `negative.dng` repeatedly.
  Future<Uint8List> readUngradedPreview(
    String frameId, {
    String? negativeKey,
    String? originalJpegKey,
    String? rawOwnerId,
    bool isRawOnly = false,
  }) {
    final cacheKey =
        '$frameId|${negativeKey ?? ''}|${originalJpegKey ?? ''}|${rawOwnerId ?? ''}|$isRawOnly';
    final cache = _ungradedCache;
    final cached = cache.lru.remove(cacheKey);
    if (cached != null) {
      cache.lru[cacheKey] = cached;
      return SynchronousFuture<Uint8List>(cached);
    }
    final existing = cache.inFlight[cacheKey];
    if (existing != null) {
      return existing;
    }
    final readGeneration = cache.frameGenerations[frameId] ?? 0;
    final jpgKey =
        '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollUngradedJpegFileName}';
    final legacyBmpKey =
        '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollUngradedFileName}';
    var settled = false;
    var registered = false;
    late final Future<Uint8List> future;
    future = _blobs
        .read(jpgKey)
        .then<Uint8List>((jpgBytes) {
          if (jpgBytes != null && jpgBytes.isNotEmpty) {
            return jpgBytes;
          }
          return _blobs.read(legacyBmpKey).then<Uint8List>((bmpBytes) {
            if (bmpBytes != null && bmpBytes.isNotEmpty) {
              return bmpBytes;
            }
            return _generateUngradedPreviewOnDemand(
              frameId,
              negativeKey: negativeKey,
              originalJpegKey: originalJpegKey,
              rawOwnerId: rawOwnerId,
              isRawOnly: isRawOnly,
            );
          });
        })
        .then<Uint8List>((bytes) {
          if (bytes.isNotEmpty &&
              (cache.frameGenerations[frameId] ?? 0) == readGeneration) {
            cache.lru
              ..remove(cacheKey)
              ..[cacheKey] = bytes;
            while (cache.lru.length >
                LayoutConstants.ungradedPreviewLruCapacity) {
              cache.lru.remove(cache.lru.keys.first);
            }
          }
          return bytes;
        })
        .whenComplete(() {
          settled = true;
          if (registered && identical(cache.inFlight[cacheKey], future)) {
            cache.inFlight.remove(cacheKey);
          }
        });
    if (!settled) {
      cache.inFlight[cacheKey] = future;
      registered = true;
    }
    return future;
  }

  Future<Uint8List> _generateUngradedPreviewOnDemand(
    String frameId, {
    String? negativeKey,
    String? originalJpegKey,
    String? rawOwnerId,
    bool isRawOnly = false,
  }) {
    return readOriginalJpeg(
      frameId,
      preferredKey: originalJpegKey,
      rawOwnerId: rawOwnerId,
    ).then<Uint8List>((origJpeg) {
      if (origJpeg != null && origJpeg.isNotEmpty) {
        final recipe = _bridge.defaultRecipe();
        final workerFn = _developUngradedPreview;
        final Future<DevelopedPhotoResult> developedFuture = workerFn != null
            ? workerFn(bytes: origJpeg, isDng: false, recipe: recipe)
            : SynchronousFuture<DevelopedPhotoResult>(
                _bridge.developEncodedPhoto(
                  encodedBytes: origJpeg,
                  recipe: recipe,
                  stockId: null,
                  jpegQuality: AppConstants.livePreviewJpegQuality,
                ),
              );
        return developedFuture.then<Uint8List>(
          (neutral) => neutral.ungradedBmpBytes.isNotEmpty
              ? neutral.ungradedBmpBytes
              : origJpeg,
        );
      }
      return readNegative(
        frameId,
        preferredKey: negativeKey,
        rawOwnerId: rawOwnerId,
      ).then<Uint8List>((dngBytes) {
        if (dngBytes != null && dngBytes.isNotEmpty) {
          final recipe = _bridge.defaultRecipe();
          final workerFn = _developUngradedPreview;
          final Future<DevelopedPhotoResult> developedFuture = workerFn != null
              ? workerFn(bytes: dngBytes, isDng: true, recipe: recipe)
              : SynchronousFuture<DevelopedPhotoResult>(
                  _bridge.developDngFileBytes(
                    dngBytes: dngBytes,
                    recipe: recipe,
                    stockId: null,
                    jpegQuality: AppConstants.livePreviewJpegQuality,
                  ),
                );
          return developedFuture.then<Uint8List>((neutral) {
            if (neutral.ungradedBmpBytes.isNotEmpty) {
              return neutral.ungradedBmpBytes;
            }
            if (isRawOnly) {
              return readPreview(
                frameId,
              ).then((bytes) => bytes ?? Uint8List(0));
            }
            return readDevelopedJpeg(frameId);
          });
        }
        if (isRawOnly) {
          return readPreview(frameId).then((bytes) => bytes ?? Uint8List(0));
        }
        return readDevelopedJpeg(frameId);
      });
    });
  }

  /// Loads the 16-bit DNG negative of [frameId] (resolving shared `<rawOwnerId>/negative.dng`
  /// when stacked) on demand, or `null` when absent.
  Future<Uint8List?> readNegative(
    String frameId, {
    String? preferredKey,
    String? rawOwnerId,
  }) {
    final primaryOwner = (rawOwnerId != null && rawOwnerId.isNotEmpty)
        ? rawOwnerId
        : frameId;
    final primaryKey =
        preferredKey ?? CaptureRollPayloadIo.negativeBlobKey(primaryOwner);
    return _blobs.read(primaryKey).then((bytes) {
      if (bytes != null) {
        return bytes;
      }
      if (preferredKey == null && rawOwnerId == null) {
        final baseId = stripRollRenderVariantSuffix(frameId);
        if (baseId != frameId) {
          return _blobs.read(CaptureRollPayloadIo.negativeBlobKey(baseId));
        }
      }
      return null;
    });
  }

  /// Loads the original ungraded camera JPEG of [frameId] (resolving shared
  /// `<rawOwnerId>/original.jpg` when stacked) on demand, or `null` when absent.
  Future<Uint8List?> readOriginalJpeg(
    String frameId, {
    String? preferredKey,
    String? rawOwnerId,
  }) {
    final primaryOwner = (rawOwnerId != null && rawOwnerId.isNotEmpty)
        ? rawOwnerId
        : frameId;
    final primaryKey =
        preferredKey ?? CaptureRollStackIoX.originalJpegBlobKey(primaryOwner);
    return _blobs.read(primaryKey).then((bytes) {
      if (bytes != null) {
        return bytes;
      }
      if (preferredKey == null && rawOwnerId == null) {
        final baseId = stripRollRenderVariantSuffix(frameId);
        if (baseId != frameId) {
          return _blobs.read(CaptureRollStackIoX.originalJpegBlobKey(baseId));
        }
      }
      return null;
    });
  }

  /// Resolves the storage paths for [frameId]'s developed photo, DNG negative,
  /// and original JPEG when backed by filesystem storage.
  ({String jpegPath, String? dngPath, String? originalJpegPath})
  describeFramePaths(
    String frameId, {
    required bool hasNegative,
    bool hasOriginalJpeg = false,
    PhotoFileFormat photoFormat = PhotoFileFormat.jpeg,
    String? indexedDevelopedKey,
    String? indexedNegativeKey,
    String? indexedOriginalJpegKey,
    String? rawOwnerId,
  }) {
    final files = RollFrameFiles.forFrame(
      frameId,
      hasNegative: hasNegative,
      hasOriginalJpeg: hasOriginalJpeg,
      photoFormat: photoFormat,
      rawOwnerId: rawOwnerId,
    );
    final effectiveDevKey =
        indexedDevelopedKey ??
        files.developed ??
        '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollDevelopedFileName}';
    final effectiveNegKey = hasNegative
        ? (indexedNegativeKey ?? files.negative)
        : null;
    final effectiveOrigKey = indexedOriginalJpegKey ?? files.originalJpeg;
    return (
      jpegPath: _blobs.describe(effectiveDevKey),
      dngPath: effectiveNegKey != null
          ? _blobs.describe(effectiveNegKey)
          : null,
      originalJpegPath: effectiveOrigKey != null
          ? _blobs.describe(effectiveOrigKey)
          : null,
    );
  }
}
