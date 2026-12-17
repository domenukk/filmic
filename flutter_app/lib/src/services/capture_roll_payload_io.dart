import 'dart:async';
import 'dart:collection';
import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter/foundation.dart'
    show
        ErrorDescription,
        FlutterError,
        FlutterErrorDetails,
        SynchronousFuture,
        debugPrint,
        visibleForTesting;
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart'
    show PlatformInt64Util;

import '../core/constants/app_constants.dart';
import '../core/constants/layout_constants.dart';
import '../core/constants/storage_constants.dart';
import '../core/models/camera_enums.dart';
import '../core/models/camera_state.dart';
import '../core/models/recipe_extensions.dart';
import '../rust/api.dart';
import '../rust/api/capture/metadata_edit.dart' as rust_meta;
import '../rust/capture/exif_xmp/timestamp.dart';
import '../rust/presets.dart';
import 'native_rust_offload.dart';
import '../rust/recipe.dart';
import '../rust/scopes.dart';
import 'capture_roll_blobs.dart';
import 'capture_roll_index.dart';
import 'filmic_bridge_service.dart';
import 'hardware_camera_models.dart';
import 'storage_maintenance.dart';

part 'capture_roll_metadata_io.dart';
part 'capture_roll_prune_and_delete_io.dart';
part 'capture_roll_restore_io.dart';
part 'capture_roll_stack_io.dart';
part 'capture_roll_blob_reads_io.dart';

/// Optional off-thread preview developer hooked by `CaptureRollStore` so
/// on-demand `original.jpg` / `negative.dng` ungraded preview generation runs
/// on `FilmicCaptureWorker` instead of blocking the UI isolate.
typedef UngradedPreviewDevelopFn = Future<DevelopedPhotoResult> Function({
  required Uint8List bytes,
  required bool isDng,
  required FilmRecipe recipe,
});

const int _emptyHistogramBins = 256;

/// JSON field keys mutated in place when updating per-frame library save metadata.
abstract final class _RollSaveMetadataKeys {
  static const String exportBasename = 'exportBasename';
  static const String savedLibraryUri = 'savedLibraryUri';
  static const String savedDngLibraryUri = 'savedDngLibraryUri';
  static const String savedPhotosLibraryUri = 'savedPhotosLibraryUri';
  static const String savedRecipeHash = 'savedRecipeHash';
  static const String hasUnsavedEdits = 'hasUnsavedEdits';
  static const String isImported = 'isImported';
  static const String photoFormat = 'photoFormat';
  static const String trashedAt = 'trashedAt';
  static const String showFullNegative = 'showFullNegative';
  static const String stackId = 'stackId';
  static const String rawOwnerId = 'rawOwnerId';
  static const String renderOrdinal = 'renderOrdinal';
  static const String isRawOnly = 'isRawOnly';
}

/// Native filesystem file-to-file staging contract implemented on `dart:io`
/// so large DNG negatives and developed JPEGs/WebPs are moved or copied into
/// `roll/<frameId>/` without reading 25–50 MB payloads into the Dart UI heap.
abstract interface class NativeRollFileCopier {
  Future<bool> moveFileAtomically({
    required String sourcePath,
    required String destinationPath,
  });

  Future<bool> copyFileAtomically({
    required String sourcePath,
    required String destinationPath,
  });
}

/// Outcome of restoring a single frame entry from `roll_index.json` and its blobs.
sealed class RollFrameRestoreOutcome {
  const RollFrameRestoreOutcome();
}

/// Successfully restored [CapturedFrameRecord] from storage.
final class RollFrameRestored extends RollFrameRestoreOutcome {
  const RollFrameRestored(this.record);

  final CapturedFrameRecord record;
}

/// Unreadable or incomplete roll entry surfaced as a [DamagedRollEntry].
final class RollFrameDamaged extends RollFrameRestoreOutcome {
  const RollFrameDamaged(this.entry);

  final DamagedRollEntry entry;
}

final class _UngradedPreviewCacheState {
  final LinkedHashMap<String, Uint8List> lru =
      LinkedHashMap<String, Uint8List>();
  final Map<String, Future<Uint8List>> inFlight = <String, Future<Uint8List>>{};
  final Map<String, int> frameGenerations = <String, int>{};
}

/// Low-level blob I/O, manifest/recipe codecs, index entry serialization, and
/// legacy container path migration helpers for `CaptureRollStore`.
final class CaptureRollPayloadIo {
  const CaptureRollPayloadIo({
    required CaptureRollBlobs blobs,
    required FilmicBridgeService bridge,
    UngradedPreviewDevelopFn? developUngradedPreview,
  })  : _blobs = blobs,
        _bridge = bridge,
        _developUngradedPreview = developUngradedPreview;

  final CaptureRollBlobs _blobs;
  final FilmicBridgeService _bridge;
  final UngradedPreviewDevelopFn? _developUngradedPreview;

  static const String _iosContainerMarker = '/Containers/Data/Application/';
  static const String _iosLibrarySegment = '/Library/';
  static const String _fallbackEntryIdPrefix = '#';
  static const String _damagedSeparator = '.';
  static const String _codecDetailSeparator = ': ';
  static const String _missingFilesSeparator = ', ';
  static const String _damageReportInfix = ' for ';
  static const String _restoreContextPrefix = 'while restoring ';
  static const String _disappearedPrefix = 'Roll file ';
  static const String _disappearedSuffix = ' disappeared while loading';

  /// Rebases a persisted iOS sandbox path onto the current app container when
  /// iOS assigns a new `/Containers/Data/Application/<UUID>/` directory across
  /// app updates or Xcode reinstalls. Non-iOS paths are returned unchanged.
  static String? rebaseIosContainerPath(
    String? persistedPath, {
    required String currentReferencePath,
  }) {
    if (persistedPath == null || persistedPath.isEmpty) {
      return persistedPath;
    }
    final currentMarkerIdx = currentReferencePath.indexOf(_iosContainerMarker);
    final currentLibIdx = currentReferencePath.indexOf(_iosLibrarySegment);
    if (currentMarkerIdx < 0 || currentLibIdx <= currentMarkerIdx) {
      return persistedPath;
    }
    final persistedMarkerIdx = persistedPath.indexOf(_iosContainerMarker);
    final persistedLibIdx = persistedPath.indexOf(_iosLibrarySegment);
    if (persistedMarkerIdx < 0 || persistedLibIdx <= persistedMarkerIdx) {
      return persistedPath;
    }
    final currentContainerRoot =
        currentReferencePath.substring(0, currentLibIdx);
    final persistedContainerRoot = persistedPath.substring(0, persistedLibIdx);
    if (currentContainerRoot == persistedContainerRoot) {
      return persistedPath;
    }
    return '$currentContainerRoot${persistedPath.substring(persistedLibIdx)}';
  }

  /// Runs [futures] concurrently in parallel on async platforms while preserving
  /// synchronous [SynchronousFuture] completion in unit tests.
  static Future<List<T>> parallelSyncAware<T>(List<Future<T>> futures) {
    if (futures.isEmpty) {
      return SynchronousFuture<List<T>>(const <Never>[]);
    }
    final results = List<T?>.filled(futures.length, null);
    List<T> materialize() =>
        List<T>.generate(results.length, (j) => results[j] as T,
            growable: false);
    var remaining = futures.length;
    var finishedSync = false;
    Completer<List<T>>? completer;
    Object? firstError;
    StackTrace? firstStack;

    for (var i = 0; i < futures.length; i++) {
      futures[i].then(
        (value) {
          if (firstError != null) {
            return;
          }
          results[i] = value;
          if (--remaining == 0) {
            if (completer != null) {
              completer.complete(materialize());
            } else {
              finishedSync = true;
            }
          }
        },
        onError: (Object err, StackTrace st) {
          if (firstError != null) {
            return;
          }
          firstError = err;
          firstStack = st;
          completer?.completeError(err, st);
        },
      );
    }

    if (firstError != null) {
      return Future<List<T>>.error(firstError!, firstStack);
    }
    if (finishedSync) {
      return SynchronousFuture<List<T>>(materialize());
    }
    completer = Completer<List<T>>();
    return completer.future;
  }

  /// Encodes [text] to UTF-8 bytes for atomic blob storage.
  static Uint8List encodeUtf8(String text) =>
      Uint8List.fromList(utf8.encode(text));

  /// Returns `true` when [scopes] contains hydrated frame histogram, waveform,
  /// 2D `OKab` vectorscope, or 2D RGB parade data rather than an unhydrated
  /// cold-boot index-summary placeholder.
  static bool hasHydratedScopes(FrameScopes scopes) =>
      scopes.waveformColumns.isNotEmpty ||
      scopes.vectorscopeBins.isNotEmpty ||
      scopes.rgbParadeBins.isNotEmpty ||
      scopes.lumaHistogram.any((v) => v > 0) ||
      scopes.redHistogram.any((v) => v > 0) ||
      scopes.greenHistogram.any((v) => v > 0) ||
      scopes.blueHistogram.any((v) => v > 0);

  /// Reports a [DamagedRollEntry] via [FlutterError.reportError] without throwing.
  static void reportDamagedEntry(DamagedRollEntry entry) =>
      FlutterError.reportError(
        FlutterErrorDetails(
          exception: StateError(
            '${entry.kind.label}$_damageReportInfix${entry.id}'
            '$_codecDetailSeparator${entry.detail}',
          ),
          library: StorageConstants.rollLocationName,
          context: ErrorDescription('$_restoreContextPrefix${entry.location}'),
        ),
      );

  /// Updates [existingEntry] with [record]'s save/export metadata without
  /// rewriting image or negative blobs.
  static Map<String, Object?> applyFrameSaveMetadata(
    Map<String, Object?> existingEntry,
    CapturedFrameRecord record,
  ) {
    final updatedEntry = Map<String, Object?>.of(existingEntry);
    void setOrRemove(String key, Object? value) {
      if (value == null) {
        updatedEntry.remove(key);
      } else {
        updatedEntry[key] = value;
      }
    }

    updatedEntry[_RollSaveMetadataKeys.exportBasename] =
        record.effectiveExportBasename;
    updatedEntry[_RollSaveMetadataKeys.photoFormat] = record.photoFormat.name;
    setOrRemove(
      _RollSaveMetadataKeys.savedLibraryUri,
      (record.savedJpegLibraryUri?.isNotEmpty ?? false)
          ? record.savedJpegLibraryUri
          : null,
    );
    setOrRemove(
      _RollSaveMetadataKeys.savedDngLibraryUri,
      (record.savedDngLibraryUri?.isNotEmpty ?? false)
          ? record.savedDngLibraryUri
          : null,
    );
    setOrRemove(
      _RollSaveMetadataKeys.savedPhotosLibraryUri,
      (record.savedPhotosLibraryUri?.isNotEmpty ?? false)
          ? record.savedPhotosLibraryUri
          : null,
    );
    setOrRemove(_RollSaveMetadataKeys.savedRecipeHash, record.savedRecipeHash);
    setOrRemove(
      _RollSaveMetadataKeys.hasUnsavedEdits,
      record.hasUnsavedEdits ? true : null,
    );
    setOrRemove(
      _RollSaveMetadataKeys.isImported,
      record.isImported ? true : null,
    );
    setOrRemove(
      _RollSaveMetadataKeys.trashedAt,
      record.trashedAt?.toUtc().toIso8601String(),
    );
    setOrRemove(
      _RollSaveMetadataKeys.showFullNegative,
      record.showFullNegative ? true : null,
    );
    setOrRemove(
      _RollSaveMetadataKeys.stackId,
      (record.stackId?.isNotEmpty ?? false) ? record.stackId : null,
    );
    setOrRemove(
      _RollSaveMetadataKeys.rawOwnerId,
      (record.rawOwnerId?.isNotEmpty ?? false) ? record.rawOwnerId : null,
    );
    setOrRemove(
      _RollSaveMetadataKeys.renderOrdinal,
      record.renderOrdinal > defaultRollRenderOrdinal
          ? record.renderOrdinal
          : null,
    );
    setOrRemove(
      _RollSaveMetadataKeys.isRawOnly,
      record.isRawOnly ? true : null,
    );
    return updatedEntry;
  }

  /// Writes all per-frame blob payloads for [record] and returns the serialized
  /// `roll_index.json` entry map.
  ///
  /// When [record.effectiveRawOwnerId] differs from [record.id] (a stacked render
  /// sharing `<effectiveRawOwnerId>/negative.dng`), `files.negative` (and
  /// `files.originalJpeg` when present) point directly to `<effectiveRawOwnerId>/...`
  /// without rewriting or duplicating the shared DNG or original JPEG.
  Future<Map<String, Object?>> writeFramePayloads({
    required CapturedFrameRecord record,
    required DevelopedPhotoResult developed,
    required bool writeNegativeFile,
    required bool hadOriginalJpeg,
    required Uint8List? originalJpegBytes,
    String? previousDevelopedKey,
    bool writeDevelopedJpegFile = true,
    bool writeOriginalJpegFile = true,
    bool hasExternalOriginalJpeg = false,
    int? sharedOwnerNegativeSizeBytes,
  }) {
    final effectiveOwnerId = record.effectiveRawOwnerId;
    final isSharedExternalOwner = effectiveOwnerId != record.id;
    final Future<(bool, bool)> sharedSourceProbe = isSharedExternalOwner
        ? parallelSyncAware<bool>(<Future<bool>>[
            _blobs.exists(negativeBlobKey(effectiveOwnerId)),
            _blobs.exists(
              CaptureRollStackIoX.originalJpegBlobKey(effectiveOwnerId),
            ),
          ]).then((res) => (res[0], res[1]))
        : SynchronousFuture<(bool, bool)>((false, false));

    return sharedSourceProbe.then((probe) {
      final (ownerNegExists, ownerOrigExists) = probe;
      final negative = developed.dngBytes;
      final hasNegative = (negative != null && negative.isNotEmpty) ||
          (!writeNegativeFile && record.summary.hasNegative) ||
          (isSharedExternalOwner &&
              (ownerNegExists ||
                  sharedOwnerNegativeSizeBytes != null ||
                  record.summary.hasNegative));
      final shouldWriteNegative = writeNegativeFile &&
          negative != null &&
          negative.isNotEmpty &&
          (!isSharedExternalOwner || !ownerNegExists);
      final hasNewOrigBytes = writeOriginalJpegFile &&
          originalJpegBytes != null &&
          originalJpegBytes.isNotEmpty;
      final shouldWriteOriginal =
          hasNewOrigBytes && (!isSharedExternalOwner || !ownerOrigExists);
      final hasOriginalJpeg = shouldWriteOriginal ||
          hadOriginalJpeg ||
          hasExternalOriginalJpeg ||
          ownerOrigExists;

      final files = RollFrameFiles.forFrame(
        record.id,
        hasNegative: hasNegative,
        hasOriginalJpeg: hasOriginalJpeg,
        photoFormat: record.photoFormat,
        rawOwnerId: effectiveOwnerId,
        isRawOnly: record.isRawOnly,
      );
      final manifestBytes = _encodeManifestBytes(
        width: developed.width,
        height: developed.height,
        executionBackend: developed.executionBackend,
        processingTimeMs: developed.processingTimeMs,
        scopes: developed.scopes,
        rawMetadata: record.rawMetadata,
        gps: record.gps,
        stackId: record.stackId,
        rawOwnerId: record.rawOwnerId,
        renderOrdinal: record.renderOrdinal,
        isRawOnly: record.isRawOnly,
      );
      final effectiveWriteDeveloped = writeDevelopedJpegFile &&
          !record.isRawOnly &&
          files.developed != null;
      final developedSizeBytes = record.isRawOnly
          ? 0
          : (effectiveWriteDeveloped && developed.jpegBytes.isNotEmpty
              ? developed.jpegBytes.length
              : record.summary.developedSizeBytes);
      final negativeSizeBytes = hasNegative
          ? ((shouldWriteNegative ? negative.length : null) ??
              (isSharedExternalOwner ? sharedOwnerNegativeSizeBytes : null) ??
              record.summary.negativeSizeBytes ??
              sharedOwnerNegativeSizeBytes ??
              0)
          : null;
      final serializedRecipe = _bridge.toJson(record.recipeSnapshot);
      final defaultStockRecipe = _bridge.toJson(record.stockPreset.recipe);
      final customMinifiedRecipeJson = serializedRecipe == defaultStockRecipe
          ? null
          : jsonEncode(jsonDecode(serializedRecipe));
      final entry = _serializeIndexEntryFromRecord(
        record: record,
        files: files,
        developedSizeBytes: developedSizeBytes,
        negativeSizeBytes: negativeSizeBytes,
        width: developed.width,
        height: developed.height,
        executionBackend: developed.executionBackend,
        processingTimeMs: developed.processingTimeMs,
        scopes: developed.scopes,
        customRecipeJson: customMinifiedRecipeJson,
      );

      final negativeKey = files.negative;
      final Future<void> writeNegative =
          (shouldWriteNegative && negativeKey != null)
              ? _blobs.write(negativeKey, negative)
              : SynchronousFuture<void>(null);
      final originalJpegKey = files.originalJpeg;
      final Future<void> writeOriginal =
          (shouldWriteOriginal && originalJpegKey != null)
              ? _blobs.write(originalJpegKey, originalJpegBytes)
              : SynchronousFuture<void>(null);
      final developedKey = files.developed;
      final Future<void> writeDeveloped =
          (effectiveWriteDeveloped && developedKey != null)
              ? _blobs.write(developedKey, developed.jpegBytes)
              : SynchronousFuture<void>(null);
      final Future<void> removeSupersededDeveloped =
          (previousDevelopedKey != null && previousDevelopedKey != developedKey)
              ? _blobs.delete(previousDevelopedKey)
              : SynchronousFuture<void>(null);
      final ungradedKey = files.ungraded;
      final Future<void> writeOrCleanUngraded = ungradedKey != null
          ? _blobs.write(ungradedKey, developed.ungradedBmpBytes)
          : _deleteLegacyUngradedIfPresent(record.id);

      return writeNegative
          .then((_) => writeOriginal)
          .then((_) => writeDeveloped)
          .then((_) => removeSupersededDeveloped)
          .then((_) => _blobs.write(files.preview, developed.previewBmpBytes))
          .then((_) => writeOrCleanUngraded)
          .then((_) => _blobs.write(files.recipe, encodeUtf8(serializedRecipe)))
          .then((_) => _blobs.write(files.manifest, manifestBytes))
          .then((_) => entry);
    });
  }

  Future<void> _deleteLegacyUngradedIfPresent(String frameId) {
    final legacyBmpKey =
        '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollUngradedFileName}';
    final legacyJpgKey =
        '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollUngradedJpegFileName}';
    return _blobs.exists(legacyBmpKey).then((hasBmp) {
      final Future<void> step1 =
          hasBmp ? _blobs.delete(legacyBmpKey) : SynchronousFuture<void>(null);
      return step1.then(
        (_) => _blobs.exists(legacyJpgKey).then(
              (hasJpg) => hasJpg
                  ? _blobs.delete(legacyJpgKey)
                  : SynchronousFuture<void>(null),
            ),
      );
    });
  }

  /// Writes `roll_index.json` atomically from [entries].
  Future<void> writeRollIndex(List<Map<String, Object?>> entries) =>
      _blobs.write(
        StorageConstants.rollIndexFileName,
        encodeUtf8(jsonEncode(rollIndexDocument(entries))),
      );

  static Uint8List _encodeManifestBytes({
    required int width,
    required int height,
    required String executionBackend,
    required double processingTimeMs,
    required FrameScopes scopes,
    required RawMetadataInfo? rawMetadata,
    required GpsCoordinates? gps,
    String? stackId,
    String? rawOwnerId,
    int renderOrdinal = defaultRollRenderOrdinal,
    bool isRawOnly = false,
  }) {
    final safeWidth = width > 0 ? width : AppConstants.darkroomRenderWidth;
    final safeHeight = height > 0 ? height : AppConstants.darkroomRenderHeight;
    final safeTimeMs = processingTimeMs.isFinite ? processingTimeMs : 0.0;
    final base = buildDevelopedFrameManifest(
      width: safeWidth,
      height: safeHeight,
      executionBackend: executionBackend,
      processingTimeMs: safeTimeMs,
      scopes: scopes,
      rawMetadata: rawMetadata,
      gps: gps,
    );
    final manifest = DevelopedFrameManifest(
      formatVersion: base.formatVersion,
      width: base.width,
      height: base.height,
      executionBackend: base.executionBackend,
      processingTimeMs: base.processingTimeMs,
      scopes: base.scopes,
      rawMetadata: base.rawMetadata,
      gps: base.gps,
      stackId: (stackId != null && stackId.isNotEmpty) ? stackId : null,
      rawOwnerId:
          (rawOwnerId != null && rawOwnerId.isNotEmpty) ? rawOwnerId : null,
      renderOrdinal: renderOrdinal >= defaultRollRenderOrdinal
          ? renderOrdinal
          : defaultRollRenderOrdinal,
      isRawOnly: isRawOnly,
    );
    return encodeUtf8(encodeDevelopedFrameManifest(manifest: manifest));
  }

  static Uint8List _encodeRecordManifestBytes(CapturedFrameRecord record) =>
      _encodeManifestBytes(
        width: record.developed.width,
        height: record.developed.height,
        executionBackend: record.developed.executionBackend,
        processingTimeMs: record.developed.processingTimeMs,
        scopes: record.developed.scopes,
        rawMetadata: record.rawMetadata,
        gps: record.gps,
        stackId: record.stackId,
        rawOwnerId: record.rawOwnerId,
        renderOrdinal: record.renderOrdinal,
        isRawOnly: record.isRawOnly,
      );

  static String negativeBlobKey(String frameId) =>
      '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollNegativeFileName}';

  static String prunedNegativeBlobKey(String frameId) =>
      '$frameId${StorageConstants.rollKeySeparator}${StorageConstants.rollPrunedNegativeFileName}';

  Future<void> _moveBlobReplacing(String fromKey, String toKey) =>
      _blobs.exists(toKey).then((destExists) {
        final Future<void> clearDest =
            destExists ? _blobs.delete(toKey) : SynchronousFuture<void>(null);
        return clearDest.then((_) => _blobs.move(fromKey, toKey));
      });

  static Map<String, Object?> _serializeIndexEntryFromRecord({
    required CapturedFrameRecord record,
    required RollFrameFiles files,
    required int developedSizeBytes,
    required int? negativeSizeBytes,
    required int? width,
    required int? height,
    required String? executionBackend,
    required double? processingTimeMs,
    FrameScopes? scopes,
    String? customRecipeJson,
    String? captureModeOverride,
    String? stockIdOverride,
    String? captureOrientationOverride,
    String? captureTierOverride,
  }) {
    final effectiveScopes = scopes ?? record.developed.scopes;
    final rawMeta = record.rawMetadata;
    final gps = record.gps;
    return <String, Object?>{
      ...RollIndexEntry(
        id: record.id,
        label: record.timestampIso,
        captureMode: captureModeOverride ?? record.captureMode.name,
        stockId: stockIdOverride ?? record.stockPreset.id.name,
        shutterSpeedS: record.shutterSpeedS,
        focusDistanceM: record.focusDistanceM,
        lensFocalMm: record.lensFocalMm,
        hasCalibratedFocalLength: record.hasCalibratedFocalLength,
        lensApertureF: record.lensApertureF,
        cropFactor: record.cropFactor,
        captureOrientation: captureOrientationOverride ??
            (record.captureOrientation == CaptureOrientation.deg0
                ? null
                : record.captureOrientation.name),
        iso: record.recipeSnapshot.iso,
        captureTier: captureTierOverride ?? record.captureTier?.name,
        fallbackReason: record.fallbackReason,
        files: files,
        developedSizeBytes: developedSizeBytes,
        negativeSizeBytes: negativeSizeBytes,
        capturedAt: record.capturedAt,
        capturedAtEpochMs: record.capturedAt?.millisecondsSinceEpoch,
        utcOffsetMinutes: record.utcOffsetMinutes,
        userCaption: record.userCaption,
        width: width,
        height: height,
        executionBackend: executionBackend,
        processingTimeMs: processingTimeMs,
        exportBasename: record.effectiveExportBasename,
        savedLibraryUri: record.savedJpegLibraryUri,
        savedDngLibraryUri: record.savedDngLibraryUri,
        savedPhotosLibraryUri: record.savedPhotosLibraryUri,
        savedRecipeHash: record.savedRecipeHash,
        hasUnsavedEdits: record.hasUnsavedEdits,
        isImported: record.isImported,
        photoFormat: record.photoFormat.name,
        trashedAt: record.trashedAt,
        stackId: record.stackId,
        rawOwnerId: record.rawOwnerId,
        renderOrdinal: record.renderOrdinal,
        isRawOnly: record.isRawOnly,
        focusSharpnessScore: effectiveScopes.focusSharpnessScore,
        dynamicRangeStops: effectiveScopes.dynamicRangeStops,
        meanLumaIre: effectiveScopes.meanLumaIre,
        awbTempK: effectiveScopes.estimatedTemperatureK,
        awbTint: effectiveScopes.estimatedTint,
        rawMake: rawMeta?.make ?? record.cameraMake,
        rawModel: rawMeta?.model ?? record.cameraModel,
        rawWidth: rawMeta?.width,
        rawHeight: rawMeta?.height,
        cfaPattern: rawMeta?.cfaPattern,
        gpsLat: gps?.latitudeDeg,
        gpsLon: gps?.longitudeDeg,
        gpsAlt: gps?.altitudeM,
        gpsTimeUtcS: gps?.timestampUtcUnixS?.toInt(),
        recipeJson: customRecipeJson,
      ).toJson(),
      if (record.rollNumber != null)
        FilmRollSessionJsonKeys.rollNumber: record.rollNumber,
      if (record.rollFrameNumber != null)
        FilmRollSessionJsonKeys.rollFrameNumber: record.rollFrameNumber,
      if (record.rollCharacterBypassed)
        FilmRollSessionJsonKeys.rollCharacterBypassed: true,
      if (record.pushPullStop != FilmPushPullStop.boxSpeed)
        FilmRollSessionJsonKeys.framePushPullStop: record.pushPullStop.name,
      if (record.showFullNegative) _RollSaveMetadataKeys.showFullNegative: true,
    };
  }
}
