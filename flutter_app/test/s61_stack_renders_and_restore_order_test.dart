import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart' hide TiffOrientation;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    hide GravitySource, GravityVector, TiffOrientation;
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';
import 's61_queue_delete_and_stack_controller_test.dart' hide main;

const int _zeroCount = 0;

const int _oneCount = 1;

const double _editedContrast = 1.25;

const String _frame1R2Id = 'FRM-0001_r2';

const String _frame1R3Id = 'FRM-0001_r3';

int _countMatchingFilesUnder(Directory dir, bool Function(String lower) match) {
  if (!dir.existsSync()) {
    return _zeroCount;
  }
  var count = _zeroCount;
  for (final entity in dir.listSync(recursive: true, followLinks: false)) {
    if (entity is File && match(entity.path.toLowerCase())) {
      count += 1;
    }
  }
  return count;
}

int _countLiveDngFiles(StorageLocations locations) => _countMatchingFilesUnder(
  Directory(locations.rollDir),
  (p) =>
      p.endsWith(AppConstants.dngFileExtension) &&
      !p.endsWith(AppConstants.prunedDngFileSuffix),
);

int _countPrunedDngFiles(StorageLocations locations) =>
    _countMatchingFilesUnder(
      Directory(locations.rollDir),
      (p) => p.endsWith(AppConstants.prunedDngFileSuffix),
    );

final class _GatedRestoreRollBlobs implements CaptureRollBlobs {
  _GatedRestoreRollBlobs(this._inner, this._restoreGate);

  final CaptureRollBlobs _inner;
  final Completer<void> _restoreGate;

  @override
  Future<Uint8List?> read(String key) async {
    if (key == StorageConstants.rollIndexFileName) {
      await _restoreGate.future;
    }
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

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Track S61.2: Multi-Render Stacks, Pruning & Restore Ordering', () {
    test(
      '5. Multi-Render RAW Stacking: savePhotoEditAsNewRender keeps FRM-0001 untouched at Kodachrome64, adds FRM-0001_r2 (ClassicBw) sharing 1 DNG, supports 0ms selectStackRender, and single-render Trash falls back to FRM-0001',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        FilmicStudioState readState() =>
            container.read(filmicStudioControllerProvider);

        ctrl.selectFilmStock(FilmStockId.chrome64);
        await captureBenchFrame(container, CaptureMode.singleRawDng);
        await ctrl.waitForPendingCaptureFlushes();

        final originalRender1 = readState().selectedCapture!;
        expect(originalRender1.id, equals(s61Frame1Id));
        expect(originalRender1.stockPreset.id, equals(FilmStockId.chrome64));
        final singleDngBytes = originalRender1.dngSizeBytes;
        expect(singleDngBytes, greaterThan(_zeroCount));

        // Open FRM-0001 in Film Lab, change stock to ClassicBw + contrast, and Save as New Render!
        ctrl
          ..openSelectedPhotoInFilmLab()
          ..selectFilmStock(FilmStockId.classicBw)
          ..updateRecipe(
            readState().activeRecipe.copyWith(contrast: _editedContrast),
          );
        final createdR2 = await ctrl.savePhotoEditAsNewRender();
        await ctrl.waitForPendingCaptureFlushes();

        expect(createdR2, isNotNull);
        expect(createdR2!.id, equals(_frame1R2Id));
        expect(createdR2.stackId, equals(s61Frame1Id));
        expect(createdR2.rawOwnerId, equals(s61Frame1Id));
        expect(createdR2.stockPreset.id, equals(FilmStockId.classicBw));

        final afterSave = readState();
        expect(afterSave.activeWorkspace, equals(WorkspaceTab.darkroom));
        expect(afterSave.filmLabGradesSelectedPhoto, isFalse);

        // Render 1 (FRM-0001) MUST remain 100% untouched at Kodachrome64!
        final render1After = afterSave.capturedRoll.firstWhere(
          (r) => r.id == s61Frame1Id,
        );
        expect(render1After.stockPreset.id, equals(FilmStockId.chrome64));
        expect(
          render1After.recipeSnapshot.contrast,
          equals(originalRender1.recipeSnapshot.contrast),
        );

        // Stack grouping & deduplicated RAW stats:
        expect(afterSave.unifiedRollItems, hasLength(_oneCount));
        final stackItem = afterSave.unifiedRollItems.single as PhotoRollItem;
        expect(stackItem.stackId, equals(s61Frame1Id));
        expect(stackItem.stackRenders, hasLength(s61TwoCount));
        expect(stackItem.photo.id, equals(_frame1R2Id));
        expect(afterSave.prunableRawCount, equals(_oneCount));
        expect(afterSave.prunableRawBytes, equals(singleDngBytes));
        expect(_countLiveDngFiles(locations), equals(_oneCount));

        // Instant in-place switching between FRM-0001 and FRM-0001_r2:
        ctrl.selectStackRender(s61Frame1Id, s61Frame1Id);
        expect(readState().selectedRollItemId, equals(s61Frame1Id));
        expect(readState().selectedCapture?.id, equals(s61Frame1Id));

        ctrl.selectStackRender(s61Frame1Id, _frame1R2Id);
        expect(readState().selectedRollItemId, equals(s61Frame1Id));
        expect(readState().selectedCapture?.id, equals(_frame1R2Id));

        // Trashing FRM-0001_r2 removes ONLY _r2 and falls back in-place to FRM-0001 with negative.dng intact!
        await ctrl.trashSelectedRollItem();
        await ctrl.waitForPendingCaptureFlushes();
        expect(readState().capturedRoll.map((r) => r.id), <String>[
          s61Frame1Id,
        ]);
        expect(readState().trashedRoll.map((r) => r.id), <String>[_frame1R2Id]);
        expect(readState().selectedRollItemId, equals(s61Frame1Id));
        expect(readState().selectedCapture?.id, equals(s61Frame1Id));
        expect(
          s61RollFile(
            locations,
            s61Frame1Id,
            StorageConstants.rollNegativeFileName,
          ).existsSync(),
          isTrue,
        );

        // QuickUndo restores FRM-0001_r2 back into the stack, and duplicateCaptureAsNewRender creates _r3!
        await ctrl.undoLastQuickAction();
        expect(
          (readState().unifiedRollItems.single as PhotoRollItem).stackRenders,
          hasLength(s61TwoCount),
        );
        final createdR3 = await ctrl.duplicateCaptureAsNewRender(
          sourceRenderId: s61Frame1Id,
          stockOverride: FilmStockId.tungsten800T,
        );
        expect(createdR3?.id, equals(_frame1R3Id));
        expect(
          (readState().unifiedRollItems.single as PhotoRollItem).stackRenders,
          hasLength(s61ThreeCount),
        );
        expect(_countLiveDngFiles(locations), equals(_oneCount));
      },
    );

    test(
      '6. Independent RAW/Render Removal & Space Reclamation: removeCaptureRenderById transitions 1-render RAW to isRawOnly with QuickUndo restore; shared-stack prune clears hasNegative across all siblings and reclaimPrunedRawSpaceNow frees 100% of .pruned.dng bytes',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        FilmicStudioState readState() =>
            container.read(filmicStudioControllerProvider);

        await captureBenchFrame(container, CaptureMode.singleRawDng);
        await ctrl.waitForPendingCaptureFlushes();
        ctrl.selectWorkspace(WorkspaceTab.darkroom);

        // Remove Render — Keep RAW on 1-render RAW photo FRM-0001:
        expect(await ctrl.removeCaptureRenderById(s61Frame1Id), isTrue);
        final rawOnly = readState().selectedCapture!;
        expect(rawOnly.id, equals(s61Frame1Id));
        expect(rawOnly.isRawOnly, isTrue);
        expect(rawOnly.summary.hasNegative, isTrue);
        expect(rawOnly.hasRenderedOutput, isFalse);
        expect(rawOnly.canPruneRawNegative, isFalse);
        expect(readState().canPruneSelectedCaptureRaw, isFalse);
        expect(readState().prunableRawCount, equals(_zeroCount));
        expect(
          s61RollFile(
            locations,
            s61Frame1Id,
            StorageConstants.rollDevelopedFileName,
          ).existsSync(),
          isFalse,
        );
        expect(
          s61RollFile(
            locations,
            s61Frame1Id,
            StorageConstants.rollNegativeFileName,
          ).existsSync(),
          isTrue,
        );

        // Batch RAW prune MUST NOT prune an unrendered isRawOnly negative!
        expect(await ctrl.pruneAllRollRawNegatives(), equals(_zeroCount));
        expect(rawOnly.summary.hasNegative, isTrue);

        // QuickUndo re-develops FRM-0001 from the preserved DNG negative!
        await ctrl.undoLastQuickAction();
        await ctrl.waitForPendingCaptureFlushes();
        final restoredRender = readState().selectedCapture!;
        expect(restoredRender.isRawOnly, isFalse);
        expect(restoredRender.hasRenderedOutput, isTrue);
        expect(restoredRender.canPruneRawNegative, isTrue);
        expect(
          s61RollFile(
            locations,
            s61Frame1Id,
            StorageConstants.rollDevelopedFileName,
          ).existsSync(),
          isTrue,
        );

        // Add a second render FRM-0001_r2 and prune the shared RAW negative:
        final r2 = await ctrl.duplicateCaptureAsNewRender(
          sourceRenderId: s61Frame1Id,
          stockOverride: FilmStockId.classicBw,
        );
        expect(r2?.id, equals(_frame1R2Id));
        await ctrl.waitForPendingCaptureFlushes();

        final expectedDngSize = readState().prunableRawBytes;
        expect(expectedDngSize, greaterThan(_zeroCount));
        expect(readState().prunableRawCount, equals(_oneCount));

        expect(await ctrl.pruneCaptureRawNegativeById(_frame1R2Id), isTrue);
        expect(readState().prunableRawCount, equals(_zeroCount));
        expect(
          readState().capturedRoll.every((r) => !r.summary.hasNegative),
          isTrue,
        );
        expect(
          readState().capturedRoll.every((r) => r.hasRenderedOutput),
          isTrue,
        );
        expect(_countPrunedDngFiles(locations), equals(_oneCount));

        // QuickUndo restores hasNegative across BOTH renders in the stack!
        await ctrl.undoLastQuickAction();
        expect(
          readState().capturedRoll.every((r) => r.summary.hasNegative),
          isTrue,
        );
        expect(readState().prunableRawCount, equals(_oneCount));

        // Prune again and call reclaimPrunedRawSpaceNow() -> frees 100% of .pruned.dng bytes!
        expect(await ctrl.pruneCaptureRawNegativeById(s61Frame1Id), isTrue);
        expect(_countPrunedDngFiles(locations), equals(_oneCount));
        final freedBytes = await ctrl.reclaimPrunedRawSpaceNow();
        expect(freedBytes, equals(expectedDngSize));
        expect(_countPrunedDngFiles(locations), equals(_zeroCount));
        expect(_countLiveDngFiles(locations), equals(_zeroCount));
        expect(
          readState().storageBreakdown.rawNegativesBytes,
          equals(_zeroCount),
        );
        expect(readState().quickUndoBanner, isNull);
        expect(readState().undoTargetLabel, contains(_frame1R2Id));

        // Target-ID-bound mutations (D-5) + trashEntireStackById:
        final savedUri = await ctrl.saveCaptureToLibraryById(_frame1R2Id);
        expect(savedUri, isNotNull);
        expect(
          readState().capturedRoll
              .firstWhere((r) => r.id == _frame1R2Id)
              .isSavedToLibrary,
          isTrue,
        );
        expect(await ctrl.removeCaptureExportById(_frame1R2Id), isTrue);
        expect(
          readState().capturedRoll
              .firstWhere((r) => r.id == _frame1R2Id)
              .isSavedToLibrary,
          isFalse,
        );
        await ctrl.trashEntireStackById(s61Frame1Id);
        expect(readState().capturedRoll, isEmpty);
        expect(readState().trashedRoll, hasLength(s61TwoCount));
        await ctrl.undoLastQuickAction();
        expect(readState().capturedRoll, hasLength(s61TwoCount));
      },
    );

    test(
      '7. S10 developRewoundRoll marks frames isDeveloping upfront without clobbering concurrent deletions, and developSelectedLogVideoClip inserts immediate developing clip',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        FilmicStudioState readState() =>
            container.read(filmicStudioControllerProvider);

        await ctrl.loadFilmRoll(
          capacity: FilmRollCapacity.exp24,
          noPeeking: true,
        );
        await captureBenchFrame(container, CaptureMode.singleFilmJpeg);
        await captureBenchFrame(container, CaptureMode.singleFilmJpeg);
        await ctrl.waitForPendingCaptureFlushes();
        await ctrl.rewindFilmRoll();

        var sawDevelopingDuringRollDevelop = false;
        var trashedDuringDevelop = false;
        final sub = container.listen<FilmicStudioState>(
          filmicStudioControllerProvider,
          (_, next) {
            if (!sawDevelopingDuringRollDevelop &&
                next.capturedRoll.any((r) => r.isDeveloping)) {
              sawDevelopingDuringRollDevelop = true;
              if (!trashedDuringDevelop) {
                trashedDuringDevelop = true;
                unawaited(ctrl.trashPhotoById(s61Frame1Id));
              }
            }
          },
        );
        addTearDown(sub.close);

        await ctrl.developRewoundRoll(pushPull: FilmPushPullStop.push1);
        await ctrl.waitForPendingCaptureFlushes();

        expect(sawDevelopingDuringRollDevelop, isTrue);
        expect(
          readState().capturedRoll.map((r) => r.id).toList(),
          equals(<String>[s61Frame2Id]),
        );
        expect(
          readState().trashedRoll.map((r) => r.id).toList(),
          equals(<String>[s61Frame1Id]),
        );

        ctrl
          ..toggleLogRecording()
          ..selectCaptureMode(CaptureMode.video);
        await ctrl.toggleVideoCapture();
        await ctrl.toggleVideoCapture();
        final logClip = readState().capturedVideoClips.single;
        expect(logClip.is10BitLog, isTrue);

        var sawDevelopingVideoClip = false;
        final videoSub = container.listen<FilmicStudioState>(
          filmicStudioControllerProvider,
          (_, next) {
            if (next.capturedVideoClips.any((c) => c.isDeveloping)) {
              sawDevelopingVideoClip = true;
            }
          },
        );
        addTearDown(videoSub.close);

        final gradedClip = await ctrl.developSelectedLogVideoClip(
          clipId: logClip.id,
          targetStockId: FilmStockId.golden200,
        );
        expect(sawDevelopingVideoClip, isTrue);
        expect(gradedClip, isNotNull);
        expect(gradedClip!.isDeveloping, isFalse);
      },
    );

    test(
      '8. File-backed hardware capture inserts immediate provisional developing record even while _rollRestoreGate != null and cleanly shifts ID upon cold-boot restore',
      () async {
        const bridge = FilmicBridgeService();
        final syntheticDng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: s61TestRgbWidth,
          height: s61TestRgbHeight,
          iso: s61BenchIso,
          shutterSpeedS: s61BenchShutterS,
          focusDistanceM: s61BenchFocusM,
        );
        final locations = createTestStorageLocations();

        // Seed 2 persisted frames (FRM-0001, FRM-0002) on disk before simulated cold boot.
        final seedContainer = createTestContainer(locations: locations);
        await selectCalibrationBench(seedContainer);
        await captureBenchFrame(seedContainer, CaptureMode.singleFilmJpeg);
        await captureBenchFrame(seedContainer, CaptureMode.singleFilmJpeg);
        await seedContainer
            .read(filmicStudioControllerProvider.notifier)
            .waitForPendingCaptureFlushes();

        final stagingDir = Directory.systemTemp.createTempSync(
          'filmic_s61_prerestore_',
        );
        addTearDown(() {
          if (stagingDir.existsSync()) {
            stagingDir.deleteSync(recursive: true);
          }
        });
        final restoreGate = Completer<void>();
        final gatedBlobs = _GatedRestoreRollBlobs(
          openCaptureRollBlobs(locations),
          restoreGate,
        );
        final driver = S61ConfigurablePayloadDriver(
          sampleRgbFrame: CapturedRgbCameraFrame(
            width: s61TestRgbWidth,
            height: s61TestRgbHeight,
            rgbBytes: s61BuildPatternRgb(),
          ),
          sampleEncodedBytes: syntheticDng,
          nextPayloadBuilder: (seq) {
            final path = '${stagingDir.path}/raw_$seq.dng';
            File(path).writeAsBytesSync(syntheticDng, flush: true);
            return HardwareCameraPhotoPayload(
              tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
              width: s61TestRgbWidth,
              height: s61TestRgbHeight,
              deviceMake: 'Google',
              deviceModel: 'Pixel PreRestore RAW',
              negatives: <CapturedNegative>[
                FileNegative(path: path, kind: NegativeKind.dng),
              ],
              sensorOrientation: SensorMountOrientation.deg90,
              lensFacing: CameraLensFacing.back,
            );
          },
        );

        final bootContainer = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            captureRollStoreProvider.overrideWith(
              (ref) => CaptureRollStore(
                blobs: gatedBlobs,
                bridge: ref.watch(filmicBridgeServiceProvider),
              ),
            ),
            crossPlatformCameraServiceProvider.overrideWithValue(
              CrossPlatformCameraService(driverOverride: driver),
            ),
          ],
        );
        final bootCtrl = bootContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        FilmicStudioState bootState() =>
            bootContainer.read(filmicStudioControllerProvider);

        expect(bootState().isRollRestoring, isTrue);
        await bootCtrl.connectLiveCamera();
        bootCtrl.captureQueue.pause();

        // Shoot a file-backed RAW while _rollRestoreGate is STILL open (`isRollRestoring == true`)!
        final preRestoreShot = bootCtrl.triggerShutterCapture();
        await Future<void>.delayed(Duration.zero);

        expect(bootState().isRollRestoring, isTrue);
        expect(bootState().capturedRoll, hasLength(_oneCount));
        expect(bootState().capturedRoll.single.id, equals(s61Frame1Id));
        expect(bootState().capturedRoll.single.isDeveloping, isTrue);

        // Complete cold-boot roll restore: pre-restore provisional FRM-0001 shifts cleanly to FRM-0003!
        restoreGate.complete();
        await Future<void>.delayed(const Duration(milliseconds: 20));
        expect(bootState().isRollRestoring, isFalse);
        expect(
          bootState().capturedRoll.map((r) => r.id).toList(),
          equals(<String>[s61Frame3Id, s61Frame2Id, s61Frame1Id]),
        );
        expect(bootState().capturedRoll.first.isDeveloping, isTrue);
        expect(bootState().selectedRollItemId, equals(s61Frame3Id));

        bootCtrl.captureQueue.resume();
        await preRestoreShot;
        await bootCtrl.waitForPendingCaptureFlushes();
        expect(bootState().capturedRoll.first.id, equals(s61Frame3Id));
        expect(bootState().capturedRoll.first.isDeveloping, isFalse);
      },
    );
  });
}
