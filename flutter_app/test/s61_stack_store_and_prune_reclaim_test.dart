import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart' hide TiffOrientation;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_index.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:filmic/src/services/storage_maintenance.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _benchRawWidth = 64;
const int _benchRawHeight = 48;
const int _primaryOrdinal = 1;
const int _secondOrdinal = 2;
const int _thirdOrdinal = 3;
const int _expectedNextFrameNumberAfterTwoExposures = 3;
const int _zeroCount = 0;
const int _singleCount = 1;
const int _twoItemsCount = 2;
const int _threeRendersCount = 3;
const int _fourRecordsCount = 4;
const double _testShutterSpeedS = 1.0 / 125.0;
const double _testFocusDistanceM = 1.5;
const double _testFocalMm = 35.0;
const double _variant2ExposureEv = 0.6;
const double _variant3Contrast = 1.3;

const String _frame1Id = 'FRM-0001';
const String _frame1R2Id = 'FRM-0001_r2';
const String _frame1R3Id = 'FRM-0001_r3';
const String _frame2Id = 'FRM-0002';
const String _frame3Id = 'FRM-0003';
const String _frame4Id = 'FRM-0004';
const String _frame5Id = 'FRM-0005';
const String _frame5R2Id = 'FRM-0005_r2';
const String _foreignFrameId = 'FRM-0009';
const String _traversalOwnerId = '../escape';
const String _frame1Label = '10:00:00';
const String _frame2Label = '10:05:00';
const String _origJpegStubContent = 'ORIGINAL_JPEG_SOURCE_BYTES';
const String _neutralPreviewStubContent = 'RAW_ONLY_NEUTRAL_PREVIEW_BYTES';

final DateTime _t1Primary = DateTime.utc(2026, 11, 20, 10, 0, 0);
final DateTime _t2SecondExposure = DateTime.utc(2026, 11, 20, 10, 5, 0);
final DateTime _t3StackVariant2 = DateTime.utc(2026, 11, 20, 10, 10, 0);
final DateTime _t4StackVariant3 = DateTime.utc(2026, 11, 20, 10, 15, 0);
final DateTime _tTrashed = DateTime.utc(2026, 11, 20, 10, 20, 0);

File _rollFile(StorageLocations locations, String folderId, String fileName) =>
    File(<String>[folderId, fileName].fold(locations.rollDir, joinStoragePath));

Directory _rollSubdir(StorageLocations locations, String folderId) =>
    Directory(joinStoragePath(locations.rollDir, folderId));

int _countPhysicalDngFilesUnderRoll(StorageLocations locations) {
  final dir = Directory(locations.rollDir);
  if (!dir.existsSync()) {
    return 0;
  }
  var count = 0;
  for (final entity in dir.listSync(recursive: true, followLinks: false)) {
    if (entity is File &&
        entity.path.toLowerCase().endsWith(AppConstants.dngFileExtension) &&
        !entity.path.toLowerCase().endsWith(AppConstants.prunedDngFileSuffix)) {
      count += 1;
    }
  }
  return count;
}

final class _ReadTrackingBlobs implements CaptureRollBlobs {
  _ReadTrackingBlobs(this._inner);

  final CaptureRollBlobs _inner;
  final List<String> readKeys = <String>[];

  @override
  Future<Uint8List?> read(String key) {
    readKeys.add(key);
    return _inner.read(key);
  }

  @override
  Future<bool> exists(String key) => _inner.exists(key);

  @override
  Future<void> write(String key, Uint8List bytes) => _inner.write(key, bytes);

  @override
  Future<void> move(String fromKey, String toKey) =>
      _inner.move(fromKey, toKey);

  @override
  Future<void> delete(String key) => _inner.delete(key);

  @override
  String describe(String key) => _inner.describe(key);

  @override
  Future<Set<String>> topLevelNames() => _inner.topLevelNames();
}

({DevelopedPhotoResult developed, CapturedFrameRecord record})
_buildSyntheticRawCapture({
  required FilmicBridgeService bridge,
  required String id,
  required DateTime capturedAt,
  FilmStockId stockId = FilmStockId.golden200,
  bool includeDng = true,
}) {
  final preset = bridge.presetForStock(stockId);
  final syntheticDng = bridge.exportSyntheticDng(
    scene: SyntheticScenePreset.values.first,
    width: _benchRawWidth,
    height: _benchRawHeight,
    iso: preset.recipe.iso,
    shutterSpeedS: _testShutterSpeedS,
    focusDistanceM: _testFocusDistanceM,
  );
  final graded = bridge.developDngFileBytes(
    dngBytes: syntheticDng,
    recipe: preset.recipe,
    stockId: stockId,
    jpegQuality: AppConstants.defaultJpegQuality,
  );
  final developed = DevelopedPhotoResult(
    width: graded.width,
    height: graded.height,
    jpegBytes: graded.jpegBytes,
    previewBmpBytes: graded.previewBmpBytes,
    ungradedBmpBytes: graded.ungradedBmpBytes,
    dngBytes: includeDng ? syntheticDng : null,
    scopes: graded.scopes,
    executionBackend: graded.executionBackend,
    processingTimeMs: graded.processingTimeMs,
  );
  final rawMeta = includeDng ? bridge.inspectDngMetadata(syntheticDng) : null;
  final record = CapturedFrameRecord(
    id: id,
    timestampIso: _frame1Label,
    captureMode: includeDng
        ? CaptureMode.singleRawDng
        : CaptureMode.singleFilmJpeg,
    stockPreset: preset,
    recipeSnapshot: preset.recipe,
    developed: DevelopedFrameSummary.of(developed),
    shutterSpeedS: _testShutterSpeedS,
    focusDistanceM: _testFocusDistanceM,
    lensFocalMm: _testFocalMm,
    capturedAt: capturedAt,
    rawMetadata: rawMeta,
  );
  return (developed: developed, record: record);
}

({DevelopedPhotoResult developed, CapturedFrameRecord record})
_buildStackedVariantFromDng({
  required FilmicBridgeService bridge,
  required CapturedFrameRecord primary,
  required Uint8List dngBytes,
  required String variantId,
  required int renderOrdinal,
  required FilmStockId stockId,
  required FilmRecipe Function(FilmRecipe base) customizeRecipe,
  required DateTime editedAt,
}) {
  final preset = bridge.presetForStock(stockId);
  final recipe = customizeRecipe(preset.recipe);
  final developed = bridge.developDngFileBytes(
    dngBytes: dngBytes,
    recipe: recipe,
    stockId: stockId,
    jpegQuality: AppConstants.defaultJpegQuality,
  );
  final record = primary.copyWith(
    id: variantId,
    timestampIso: _frame2Label,
    stockPreset: preset,
    recipeSnapshot: recipe,
    baseRecipeSnapshot: preset.recipe,
    developed: DevelopedFrameSummary(
      width: developed.width,
      height: developed.height,
      previewBmpBytes: developed.previewBmpBytes,
      ungradedBmpBytes: developed.ungradedBmpBytes,
      scopes: developed.scopes,
      executionBackend: developed.executionBackend,
      processingTimeMs: developed.processingTimeMs,
      developedSizeBytes: developed.jpegBytes.length,
      negativeSizeBytes: dngBytes.length,
    ),
    capturedAt: editedAt,
    stackId: primary.effectiveStackId,
    rawOwnerId: primary.effectiveRawOwnerId,
    renderOrdinal: renderOrdinal,
    isRawOnly: false,
  );
  return (developed: developed, record: record);
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S61.1 Shared-RAW Stacks, RAW-Only Schema & Pruned-RAW Reclamation', () {
    test(
      '1. Shared-RAW 3-render stack stores 0 duplicate DNG bytes on disk, round-trips through cold-boot CaptureRollStore.restore(), and groupCapturesIntoStackItems preserves primary capturedAt timeline order',
      () async {
        const bridge = FilmicBridgeService();
        final locations = createTestStorageLocations();
        final store = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );

        final shot1 = _buildSyntheticRawCapture(
          bridge: bridge,
          id: _frame1Id,
          capturedAt: _t1Primary,
        );
        final dngBytes = shot1.developed.dngBytes!;
        expect(dngBytes, isNotEmpty);
        expect(shot1.record.renderOrdinal, equals(_primaryOrdinal));
        await store.persist(shot1.record, shot1.developed);

        final shot2 = _buildSyntheticRawCapture(
          bridge: bridge,
          id: _frame2Id,
          capturedAt: _t2SecondExposure,
          stockId: FilmStockId.vivid400,
          includeDng: false,
        );
        await store.persist(shot2.record, shot2.developed);

        // Allocate monotonic variant IDs for FRM-0001 stack.
        final allocatedR2 = nextRenderVariantId(
          _frame1Id,
          <CapturedFrameRecord>[shot1.record, shot2.record],
        );
        expect(allocatedR2, equals(_frame1R2Id));

        final variant2 = _buildStackedVariantFromDng(
          bridge: bridge,
          primary: shot1.record,
          dngBytes: dngBytes,
          variantId: allocatedR2,
          renderOrdinal: _secondOrdinal,
          stockId: FilmStockId.tungsten800T,
          customizeRecipe: (r) =>
              r.copyWith(exposureCompensation: _variant2ExposureEv),
          editedAt: _t3StackVariant2,
        );
        await store.persistStackedRender(variant2.record, variant2.developed);

        final allocatedR3 = nextRenderVariantId(
          _frame1Id,
          <CapturedFrameRecord>[shot1.record, shot2.record, variant2.record],
        );
        expect(allocatedR3, equals(_frame1R3Id));

        final variant3 = _buildStackedVariantFromDng(
          bridge: bridge,
          primary: shot1.record,
          dngBytes: dngBytes,
          variantId: allocatedR3,
          renderOrdinal: _thirdOrdinal,
          stockId: FilmStockId.ironAndSilver,
          customizeRecipe: (r) => r.copyWith(contrast: _variant3Contrast),
          editedAt: _t4StackVariant3,
        );
        await store.persist(
          variant3.record,
          variant3.developed,
          writeNegativeFile: false,
        );

        // Verify physical on-disk layout: exactly 1 negative.dng (0 duplicate DNGs!).
        expect(
          _rollFile(
            locations,
            _frame1Id,
            StorageConstants.rollNegativeFileName,
          ).existsSync(),
          isTrue,
        );
        expect(
          _rollFile(
            locations,
            _frame1R2Id,
            StorageConstants.rollNegativeFileName,
          ).existsSync(),
          isFalse,
        );
        expect(
          _rollFile(
            locations,
            _frame1R3Id,
            StorageConstants.rollNegativeFileName,
          ).existsSync(),
          isFalse,
        );
        expect(
          _countPhysicalDngFilesUnderRoll(locations),
          equals(_singleCount),
        );

        // Verify manifest.json carries stack metadata on disk.
        final r3ManifestJson = _rollFile(
          locations,
          _frame1R3Id,
          StorageConstants.rollManifestFileName,
        ).readAsStringSync();
        final decodedManifest = decodeDevelopedFrameManifest(
          json: r3ManifestJson,
        );
        expect(decodedManifest.stackId, equals(_frame1Id));
        expect(decodedManifest.rawOwnerId, equals(_frame1Id));
        expect(decodedManifest.renderOrdinal, equals(_thirdOrdinal));
        expect(decodedManifest.isRawOnly, isFalse);

        // Cold-boot CaptureRollStore.restore() round-trip on fresh store instance.
        final coldStore = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );
        final restored = await coldStore.restore();
        expect(restored.damaged, isEmpty);
        expect(restored.frames, hasLength(_fourRecordsCount));
        expect(
          restored.nextFrameNumber,
          equals(_expectedNextFrameNumberAfterTwoExposures),
        );

        final restoredR3 = restored.frames.singleWhere(
          (f) => f.id == _frame1R3Id,
        );
        expect(restoredR3.effectiveStackId, equals(_frame1Id));
        expect(restoredR3.effectiveRawOwnerId, equals(_frame1Id));
        expect(restoredR3.renderOrdinal, equals(_thirdOrdinal));
        expect(restoredR3.isRawOnly, isFalse);
        expect(restoredR3.hasRenderedOutput, isTrue);
        expect(restoredR3.canPruneRawNegative, isTrue);
        expect(restoredR3.dngSizeBytes, equals(dngBytes.length));

        // Put newer variants at the front of the input list and verify
        // groupCapturesIntoStackItems still anchors FRM-0001 at _t1Primary
        // behind FRM-0002 (_t2SecondExposure)!
        final reorderedInput = <CapturedFrameRecord>[
          restoredR3,
          ...restored.frames.where((f) => f.id != _frame1R3Id),
        ];
        final groupedDefault = groupCapturesIntoStackItems(reorderedInput);
        expect(groupedDefault, hasLength(_twoItemsCount));
        expect(groupedDefault.first.id, equals(_frame2Id));
        expect(groupedDefault.first.isStacked, isFalse);
        expect(groupedDefault.first.renderCount, equals(_singleCount));

        final stackItem = groupedDefault.last;
        expect(stackItem.stackId, equals(_frame1Id));
        expect(stackItem.capturedAt, equals(_t1Primary));
        expect(stackItem.isStacked, isTrue);
        expect(stackItem.renderCount, equals(_threeRendersCount));
        expect(stackItem.hasSharedNegative, isTrue);
        expect(
          stackItem.stackRenders.map((r) => r.id).toList(),
          equals(<String>[_frame1Id, _frame1R2Id, _frame1R3Id]),
        );
        expect(stackItem.photo.id, equals(_frame1R3Id));

        final groupedOverride = groupCapturesIntoStackItems(
          reorderedInput,
          activeRenderIdByStackId: const <String, String>{
            _frame1Id: _frame1R2Id,
          },
        );
        expect(groupedOverride.last.photo.id, equals(_frame1R2Id));
      },
    );

    test(
      '2. Reference-counted permanent delete preserves shared negative.dng across active and trashed siblings (Cases A & B) and frees 100% of files when last sibling is deleted (Case C)',
      () async {
        const bridge = FilmicBridgeService();
        final locations = createTestStorageLocations();
        final store = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );

        final origJpegBytes = Uint8List.fromList(
          utf8.encode(_origJpegStubContent),
        );
        final shot1 = _buildSyntheticRawCapture(
          bridge: bridge,
          id: _frame1Id,
          capturedAt: _t1Primary,
        );
        final dngBytes = shot1.developed.dngBytes!;
        await store.persist(
          shot1.record,
          shot1.developed,
          originalJpegBytes: origJpegBytes,
        );

        final variant2 = _buildStackedVariantFromDng(
          bridge: bridge,
          primary: shot1.record,
          dngBytes: dngBytes,
          variantId: _frame1R2Id,
          renderOrdinal: _secondOrdinal,
          stockId: FilmStockId.tungsten800T,
          customizeRecipe: (r) => r,
          editedAt: _t3StackVariant2,
        );
        await store.persistStackedRender(variant2.record, variant2.developed);

        final variant3 = _buildStackedVariantFromDng(
          bridge: bridge,
          primary: shot1.record,
          dngBytes: dngBytes,
          variantId: _frame1R3Id,
          renderOrdinal: _thirdOrdinal,
          stockId: FilmStockId.ironAndSilver,
          customizeRecipe: (r) => r,
          editedAt: _t4StackVariant3,
        );
        await store.persistStackedRender(variant3.record, variant3.developed);

        // Case A: Delete stacked variant FRM-0001_r3 -> only roll/FRM-0001_r3/ deleted.
        await store.deleteFramePermanently(_frame1R3Id);
        expect(_rollSubdir(locations, _frame1R3Id).existsSync(), isFalse);
        expect(
          _rollFile(
            locations,
            _frame1Id,
            StorageConstants.rollNegativeFileName,
          ).existsSync(),
          isTrue,
        );

        // Case B: Delete primary FRM-0001 while FRM-0001_r2 survives ->
        // FRM-0001 render payloads deleted, FRM-0001/negative.dng + original.jpg preserved!
        await store.deleteFramePermanently(_frame1Id);
        expect(
          _rollFile(
            locations,
            _frame1Id,
            StorageConstants.rollDevelopedFileName,
          ).existsSync(),
          isFalse,
        );
        expect(
          _rollFile(
            locations,
            _frame1Id,
            StorageConstants.rollPreviewJpegFileName,
          ).existsSync(),
          isFalse,
        );
        expect(
          _rollFile(
            locations,
            _frame1Id,
            StorageConstants.rollManifestFileName,
          ).existsSync(),
          isFalse,
        );
        expect(
          _rollFile(
            locations,
            _frame1Id,
            StorageConstants.rollNegativeFileName,
          ).existsSync(),
          isTrue,
        );
        expect(
          _rollFile(
            locations,
            _frame1Id,
            StorageConstants.rollOriginalJpegFileName,
          ).existsSync(),
          isTrue,
        );
        expect(await store.readNegative(_frame1R2Id), orderedEquals(dngBytes));
        expect(
          await store.readOriginalJpeg(_frame1R2Id),
          orderedEquals(origJpegBytes),
        );

        // Cold-boot restore while primary FRM-0001 is deleted and FRM-0001_r2 survives.
        final coldStore = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );
        final afterPrimaryDelete = await coldStore.restore();
        expect(afterPrimaryDelete.damaged, isEmpty);
        expect(
          afterPrimaryDelete.frames.map((f) => f.id),
          equals(<String>[_frame1R2Id]),
        );
        expect(
          await coldStore.readNegative(_frame1R2Id),
          orderedEquals(dngBytes),
        );

        // Case C: Delete last referencing sibling FRM-0001_r2 -> cleans up FRM-0001/ too!
        await coldStore.deleteFramePermanently(_frame1R2Id);
        expect(_rollSubdir(locations, _frame1R2Id).existsSync(), isFalse);
        expect(_rollSubdir(locations, _frame1Id).existsSync(), isFalse);
        expect(_countPhysicalDngFilesUnderRoll(locations), equals(_zeroCount));

        // Trashed sibling protection: deleting active primary keeps DNG for trashed _r2.
        final shot5 = _buildSyntheticRawCapture(
          bridge: bridge,
          id: _frame5Id,
          capturedAt: _t1Primary,
        );
        await coldStore.persist(shot5.record, shot5.developed);
        final shot5R2 = _buildStackedVariantFromDng(
          bridge: bridge,
          primary: shot5.record,
          dngBytes: shot5.developed.dngBytes!,
          variantId: _frame5R2Id,
          renderOrdinal: _secondOrdinal,
          stockId: FilmStockId.ironAndSilver,
          customizeRecipe: (r) => r,
          editedAt: _t3StackVariant2,
        );
        await coldStore.persistStackedRender(
          shot5R2.record.copyWith(trashedAt: _tTrashed),
          shot5R2.developed,
        );
        await coldStore.deleteFramePermanently(_frame5Id);
        expect(
          _rollFile(
            locations,
            _frame5Id,
            StorageConstants.rollNegativeFileName,
          ).existsSync(),
          isTrue,
        );
        await coldStore.deleteFramesPermanently(<String>[_frame5R2Id]);
        expect(_rollSubdir(locations, _frame5Id).existsSync(), isFalse);
        expect(_rollSubdir(locations, _frame5R2Id).existsSync(), isFalse);
      },
    );

    test(
      '3. convertCaptureToRawOnly transitions sole render to RAW-only, restores via O(1) index summary with 0 DamagedRollEntry, validates safe shared paths, and refuses RAW pruning',
      () async {
        const bridge = FilmicBridgeService();
        final locations = createTestStorageLocations();
        final store = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );

        final rawShot = _buildSyntheticRawCapture(
          bridge: bridge,
          id: _frame2Id,
          capturedAt: _t2SecondExposure,
        );
        final dngBytes = rawShot.developed.dngBytes!;
        await store.persist(rawShot.record, rawShot.developed);

        final jpegOnlyShot = _buildSyntheticRawCapture(
          bridge: bridge,
          id: _frame3Id,
          capturedAt: _t3StackVariant2,
          includeDng: false,
        );
        await store.persist(jpegOnlyShot.record, jpegOnlyShot.developed);

        // JPEG-only capture must refuse convertCaptureToRawOnly so its sole image is never lost.
        final refusedJpegOnly = await store.convertCaptureToRawOnly(_frame3Id);
        expect(refusedJpegOnly, isNull);
        expect(
          _rollFile(
            locations,
            _frame3Id,
            StorageConstants.rollDevelopedFileName,
          ).existsSync(),
          isTrue,
        );

        final neutralPreview = Uint8List.fromList(
          utf8.encode(_neutralPreviewStubContent),
        );
        final rawOnlyRecord = await store.convertCaptureToRawOnly(
          _frame2Id,
          ungradedPreviewBmpOrJpeg: neutralPreview,
          currentRecord: rawShot.record,
        );
        expect(rawOnlyRecord, isNotNull);
        expect(rawOnlyRecord!.isRawOnly, isTrue);
        expect(rawOnlyRecord.hasRenderedOutput, isFalse);
        expect(rawOnlyRecord.canPruneRawNegative, isFalse);
        expect(rawOnlyRecord.summary.hasNegative, isTrue);
        expect(rawOnlyRecord.summary.developedSizeBytes, equals(_zeroCount));
        expect(
          _rollFile(
            locations,
            _frame2Id,
            StorageConstants.rollDevelopedFileName,
          ).existsSync(),
          isFalse,
        );
        expect(
          _rollFile(
            locations,
            _frame2Id,
            StorageConstants.rollNegativeFileName,
          ).existsSync(),
          isTrue,
        );
        expect(
          _rollFile(
            locations,
            _frame2Id,
            StorageConstants.rollPreviewJpegFileName,
          ).readAsBytesSync(),
          orderedEquals(neutralPreview),
        );

        // Cold-boot restore must use _restoreFromIndexSummary (0 manifest/recipe reads)
        // and produce 0 DamagedRollEntry items.
        final trackingBlobs = _ReadTrackingBlobs(
          openCaptureRollBlobs(locations),
        );
        final coldStore = CaptureRollStore(
          blobs: trackingBlobs,
          bridge: bridge,
        );
        final restored = await coldStore.restore();
        expect(restored.damaged, isEmpty);
        expect(
          trackingBlobs.readKeys.contains(
            '$_frame2Id${StorageConstants.rollKeySeparator}${StorageConstants.rollManifestFileName}',
          ),
          isFalse,
        );
        final restoredFrm2 = restored.frames.singleWhere(
          (f) => f.id == _frame2Id,
        );
        expect(restoredFrm2.isRawOnly, isTrue);
        expect(restoredFrm2.hasRenderedOutput, isFalse);
        expect(restoredFrm2.canPruneRawNegative, isFalse);
        expect(restoredFrm2.summary.hasNegative, isTrue);
        expect(restoredFrm2.dngSizeBytes, equals(dngBytes.length));

        // RAW-only safety guard: both stats and softPruneFrameNegatives must refuse!
        final rawOnlyStats = computeDeduplicatedPrunableRawStats(
          <CapturedFrameRecord>[restoredFrm2],
        );
        expect(rawOnlyStats.count, equals(_zeroCount));
        expect(rawOnlyStats.totalBytes, equals(_zeroCount));
        expect(rawOnlyStats.prunableRawOwnerIds, isEmpty);

        final pruneAttempt1 = await coldStore.softPruneFrameNegatives(
          <CapturedFrameRecord>[restoredFrm2],
        );
        expect(pruneAttempt1.prunedRecords, isEmpty);
        expect(pruneAttempt1.reclaimedBytes, equals(_zeroCount));

        final pruneAttempt2 = await coldStore.softPruneFrameNegatives(
          <CapturedFrameRecord>[rawShot.record],
        );
        expect(pruneAttempt2.prunedRecords, isEmpty);
        expect(
          _rollFile(
            locations,
            _frame2Id,
            StorageConstants.rollNegativeFileName,
          ).existsSync(),
          isTrue,
        );

        // Validate RollIndexEntry.fromJson path-traversal & foreign-folder guards.
        final indexRaw =
            jsonDecode(
                  File(
                    joinStoragePath(
                      locations.rollDir,
                      StorageConstants.rollIndexFileName,
                    ),
                  ).readAsStringSync(),
                )
                as Map<String, Object?>;
        final validRawOnlyJson = (indexRaw['frames']! as List<Object?>)
            .whereType<Map<String, Object?>>()
            .singleWhere((m) => m['id'] == _frame2Id);
        expect(RollIndexEntry.fromJson(validRawOnlyJson).isRawOnly, isTrue);

        expect(
          () => RollIndexEntry.fromJson(<String, Object?>{
            ...validRawOnlyJson,
            'rawOwnerId': _traversalOwnerId,
          }),
          throwsFormatException,
        );
        expect(
          () => RollIndexEntry.fromJson(<String, Object?>{
            ...validRawOnlyJson,
            'files': <String, Object?>{
              ...(validRawOnlyJson['files']! as Map<String, Object?>),
              'negative': '$_foreignFrameId/negative.dng',
            },
          }),
          throwsFormatException,
        );
        expect(
          () => RollIndexEntry.fromJson(<String, Object?>{
            ...validRawOnlyJson,
            'isRawOnly': false,
          }),
          throwsFormatException,
        );
      },
    );

    test(
      '4. Deduplicated prunable RAW stats (1x not 3x), stack-wide soft-prune + restore, P-1 storage breakdown fix, and 1-tap physical disk reclamation',
      () async {
        const bridge = FilmicBridgeService();
        final locations = createTestStorageLocations();
        final store = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );

        final shot1 = _buildSyntheticRawCapture(
          bridge: bridge,
          id: _frame1Id,
          capturedAt: _t1Primary,
        );
        final dngBytes = shot1.developed.dngBytes!;
        final dngSize = dngBytes.length;
        await store.persist(shot1.record, shot1.developed);

        final v2 = _buildStackedVariantFromDng(
          bridge: bridge,
          primary: shot1.record,
          dngBytes: dngBytes,
          variantId: _frame1R2Id,
          renderOrdinal: _secondOrdinal,
          stockId: FilmStockId.tungsten800T,
          customizeRecipe: (r) => r,
          editedAt: _t3StackVariant2,
        );
        await store.persistStackedRender(v2.record, v2.developed);

        final v3 = _buildStackedVariantFromDng(
          bridge: bridge,
          primary: shot1.record,
          dngBytes: dngBytes,
          variantId: _frame1R3Id,
          renderOrdinal: _thirdOrdinal,
          stockId: FilmStockId.ironAndSilver,
          customizeRecipe: (r) => r,
          editedAt: _t4StackVariant3,
        );
        await store.persistStackedRender(v3.record, v3.developed);

        final stackFrames = <CapturedFrameRecord>[
          shot1.record,
          v2.record,
          v3.record,
        ];

        // Deduplicated stats: count == 1, totalBytes == 1 * dngSize (never 3x!).
        final stats = computeDeduplicatedPrunableRawStats(stackFrames);
        expect(stats.count, equals(_singleCount));
        expect(stats.totalBytes, equals(dngSize));
        expect(stats.prunableRawOwnerIds, equals(<String>{_frame1Id}));

        // In-memory / Web deduplication helper also deduplicates by effectiveRawOwnerId.
        expect(
          computeDeduplicatedRawNegativeBytes(stackFrames),
          equals(dngSize),
        );
        final emptyDiskLocations = createTestStorageLocations();
        final inMemoryFallbackBreakdown =
            await StorageMaintenanceService.computeBreakdown(
              locations: emptyDiskLocations,
              activePhotos: stackFrames,
              trashedPhotos: const <CapturedFrameRecord>[],
              activeVideos: const <VideoRollItem>[],
              trashedVideos: const <VideoRollItem>[],
            );
        expect(inMemoryFallbackBreakdown.rawNegativesBytes, equals(dngSize));

        // IO storage breakdown before prune: rawNegativesBytes == dngSize.
        final beforePrune = await StorageMaintenanceService.computeBreakdown(
          locations: locations,
          activePhotos: stackFrames,
          trashedPhotos: const <CapturedFrameRecord>[],
          activeVideos: const <VideoRollItem>[],
          trashedVideos: const <VideoRollItem>[],
        );
        expect(beforePrune.rawNegativesBytes, equals(dngSize));

        // Soft-prune via single sibling v2 -> updates ALL 3 siblings atomically!
        final pruneOutcome = await store.softPruneFrameNegatives(
          <CapturedFrameRecord>[v2.record],
        );
        expect(pruneOutcome.reclaimedBytes, equals(dngSize));
        expect(
          pruneOutcome.prunedRecords.map((r) => r.id).toSet(),
          equals(<String>{_frame1Id, _frame1R2Id, _frame1R3Id}),
        );
        expect(
          pruneOutcome.prunedRecords.every((r) => !r.summary.hasNegative),
          isTrue,
        );
        expect(
          _rollFile(
            locations,
            _frame1Id,
            StorageConstants.rollPrunedNegativeFileName,
          ).existsSync(),
          isTrue,
        );

        // P-1 verification: immediately after soft-prune, rawNegativesBytes == 0
        // and *.pruned.dng is counted under tempAndCacheBytes!
        final afterSoftPrune = await StorageMaintenanceService.computeBreakdown(
          locations: locations,
          activePhotos: pruneOutcome.prunedRecords,
          trashedPhotos: const <CapturedFrameRecord>[],
          activeVideos: const <VideoRollItem>[],
          trashedVideos: const <VideoRollItem>[],
        );
        expect(afterSoftPrune.rawNegativesBytes, equals(_zeroCount));
        expect(afterSoftPrune.tempAndCacheBytes, greaterThanOrEqualTo(dngSize));

        // Restore soft-pruned negative -> restores all 3 siblings!
        final restoredSiblings = await store.restorePrunedFrameNegatives(
          stackFrames,
        );
        expect(restoredSiblings, hasLength(_threeRendersCount));
        expect(
          restoredSiblings.every(
            (r) => r.summary.hasNegative && r.dngSizeBytes == dngSize,
          ),
          isTrue,
        );
        final afterRestore = await StorageMaintenanceService.computeBreakdown(
          locations: locations,
          activePhotos: restoredSiblings,
          trashedPhotos: const <CapturedFrameRecord>[],
          activeVideos: const <VideoRollItem>[],
          trashedVideos: const <VideoRollItem>[],
        );
        expect(afterRestore.rawNegativesBytes, equals(dngSize));

        // Soft-prune again and physically reclaim via store.reclaimPrunedNegatives()!
        await store.softPruneFrameNegatives(stackFrames);
        final reclaimedViaStore = await store.reclaimPrunedNegatives();
        expect(reclaimedViaStore, equals(dngSize));
        expect(
          _rollFile(
            locations,
            _frame1Id,
            StorageConstants.rollPrunedNegativeFileName,
          ).existsSync(),
          isFalse,
        );

        // Seed FRM-0004, soft-prune, and verify clearTemporaryAndExportCaches
        // also physically frees 100% of *.pruned.dng bytes!
        final shot4 = _buildSyntheticRawCapture(
          bridge: bridge,
          id: _frame4Id,
          capturedAt: _t2SecondExposure,
        );
        final dng4Size = shot4.developed.dngBytes!.length;
        await store.persist(shot4.record, shot4.developed);
        await store.softPruneFrameNegatives(<CapturedFrameRecord>[
          shot4.record,
        ]);
        expect(
          _rollFile(
            locations,
            _frame4Id,
            StorageConstants.rollPrunedNegativeFileName,
          ).existsSync(),
          isTrue,
        );

        final reclaimedViaCacheClear =
            await StorageMaintenanceService.clearTemporaryAndExportCaches(
              locations: locations,
            );
        expect(reclaimedViaCacheClear, greaterThanOrEqualTo(dng4Size));
        expect(
          _rollFile(
            locations,
            _frame4Id,
            StorageConstants.rollPrunedNegativeFileName,
          ).existsSync(),
          isFalse,
        );

        final afterReclaim = await StorageMaintenanceService.computeBreakdown(
          locations: locations,
          activePhotos: pruneOutcome.prunedRecords,
          trashedPhotos: const <CapturedFrameRecord>[],
          activeVideos: const <VideoRollItem>[],
          trashedVideos: const <VideoRollItem>[],
        );
        expect(afterReclaim.rawNegativesBytes, equals(_zeroCount));
      },
    );
  });
}
