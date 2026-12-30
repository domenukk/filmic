import 'dart:async';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/widgets/gapless_bmp_image.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_index.dart';
import 'package:filmic/src/services/capture_roll_payload_io.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/host_camera_platform.dart';
import 'package:filmic/src/services/system_photo_library_io.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _fixtureWidth = 16;
const int _fixtureHeight = 12;
const int _rgbChannels = 3;
const int _seedRed = 148;
const int _seedGreen = 112;
const int _seedBlue = 88;
const double _fixtureFocalMm = 35.0;
const double _editedExposureEv = 0.7;
const String _frameTimestampLabel = 'JPEG · K64 · ISO 64';
const String _firstFrameId = 'FRM-0001';
const String _secondFrameId = 'FRM-0002';
const String _thirdFrameId = 'FRM-0003';
const String _iosCombinedAssetUri = 'ph://A1B2C3D4-1111-2222-3333/L0/001';
const String _iosReplacedJpegUri = 'ph://E5F6A7B8-4444-5555-6666/L0/001';
const String _macPersistedPhotosUri = 'ph://99887766-AAAA-BBBB-CCCC/L0/001';
const String _macPersistedJpegPath =
    '/tmp/filmic_test_pictures/FMC_20261112_120000.jpg';
const String _iosMockChannelName = 'co.dmnk.filmic.test/s40_ios_combined_dng';
const Duration _pollStep = Duration(milliseconds: 15);
const int _maxPollSteps = 80;
const Size _darkroomPhoneViewport = Size(430, 932);
const String _crashAfterIndexMessage = 'Simulated crash after roll_index write';

final class _OrderedMutationSpyBlobs implements CaptureRollBlobs {
  _OrderedMutationSpyBlobs(this._inner);

  final CaptureRollBlobs _inner;
  final List<String> mutationLog = <String>[];
  bool failMoveAfterNextIndexWrite = false;
  bool _sawIndexWrite = false;
  Completer<void>? writeIndexGate;
  Completer<void>? enteredIndexWrite;

  @override
  Future<Uint8List?> read(String key) => _inner.read(key);

  @override
  Future<bool> exists(String key) => _inner.exists(key);

  @override
  Future<void> write(String key, Uint8List bytes) async {
    mutationLog.add('write:$key');
    if (key == StorageConstants.rollIndexFileName) {
      enteredIndexWrite?.complete();
      enteredIndexWrite = null;
      if (writeIndexGate != null) {
        await writeIndexGate!.future;
      }
      if (failMoveAfterNextIndexWrite) {
        _sawIndexWrite = true;
      }
    }
    await _inner.write(key, bytes);
  }

  @override
  Future<void> move(String fromKey, String toKey) async {
    mutationLog.add('move:$fromKey->$toKey');
    if (failMoveAfterNextIndexWrite && _sawIndexWrite) {
      failMoveAfterNextIndexWrite = false;
      _sawIndexWrite = false;
      throw StateError(_crashAfterIndexMessage);
    }
    await _inner.move(fromKey, toKey);
  }

  @override
  Future<void> delete(String key) async {
    mutationLog.add('delete:$key');
    await _inner.delete(key);
  }

  @override
  String describe(String key) => _inner.describe(key);

  @override
  Future<Set<String>> topLevelNames() => _inner.topLevelNames();
}

DevelopedPhotoResult _buildFixtureDeveloped(
  FilmicBridgeService bridge,
  FilmStockPreset preset,
) {
  final rgb = Uint8List(_fixtureWidth * _fixtureHeight * _rgbChannels);
  for (var i = 0; i < rgb.length; i += _rgbChannels) {
    rgb[i] = _seedRed;
    rgb[i + 1] = _seedGreen;
    rgb[i + 2] = _seedBlue;
  }
  return bridge.developRgbFrame(
    rgbBytes: rgb,
    width: _fixtureWidth,
    height: _fixtureHeight,
    recipe: preset.recipe,
    stockId: preset.id,
  );
}

Future<void> _awaitCondition(bool Function() predicate) async {
  for (var step = 0; step < _maxPollSteps && !predicate(); step++) {
    await Future<void>.delayed(_pollStep);
  }
}

Future<void> _seedColdRollFrames({
  required CaptureRollStore store,
  required FilmicBridgeService bridge,
  required int count,
  int trashedNewestCount = 0,
}) async {
  final preset = bridge.presetForStock(FilmStockId.chrome64);
  final dev = _buildFixtureDeveloped(bridge, preset);
  for (var n = 1; n <= count; n++) {
    final isTrashed = n > (count - trashedNewestCount);
    await store.persist(
      CapturedFrameRecord(
        id: formatRollFrameId(n),
        timestampIso: _frameTimestampLabel,
        captureMode: CaptureMode.singleFilmJpeg,
        stockPreset: preset,
        recipeSnapshot: preset.recipe,
        baseRecipeSnapshot: preset.recipe,
        developed: DevelopedFrameSummary.of(dev),
        shutterSpeedS: AppConstants.defaultShutterSpeedS,
        focusDistanceM: AppConstants.defaultFocusDistanceM,
        lensFocalMm: _fixtureFocalMm,
        capturedAt: DateTime.utc(2026, 11, 12, 12, 0, n % 60),
        trashedAt: isTrashed ? DateTime.utc(2026, 11, 12, 13, 0, 0) : null,
      ),
      dev,
    );
  }
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S40.2 #17+ Roll Hydration, Revert/Cancel/Undo & Composite', () {
    test(
      'openSelectedPhotoInFilmLab hydrates #17+ frames and preserves hydrated preview across revertPhotoEdit, cancel, Quick Undo, non-linear composite, and >=16 trashed cold restore',
      () async {
        final locations = createTestStorageLocations();
        const bridge = FilmicBridgeService();
        final seedStore = CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: bridge,
        );
        const totalFrames = CaptureRollStore.eagerPreviewLimit + 2;
        await _seedColdRollFrames(
          store: seedStore,
          bridge: bridge,
          count: totalFrames,
        );

        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        await _awaitCondition(
          () =>
              container.read(filmicStudioControllerProvider).rollRestore
                  is RollRestored,
        );
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        FilmicStudioState state() =>
            container.read(filmicStudioControllerProvider);

        // Oldest two frames (#17 and #18 from newest) start unhydrated on cold restore.
        final idx1 = state().capturedRoll.indexWhere(
          (f) => f.id == _firstFrameId,
        );
        final idx2 = state().capturedRoll.indexWhere(
          (f) => f.id == _secondFrameId,
        );
        expect(state().capturedRoll[idx1].hasLoadedPreview, isFalse);
        expect(state().capturedRoll[idx2].hasLoadedPreview, isFalse);

        // 1. openSelectedPhotoInFilmLab hydrates #17+ and updates _photoRecordBeforeEdit
        // so revertPhotoEdit() and finishPhotoEdit(keepChanges: false) keep preview loaded!
        ctrl
          ..selectCapturedFrame(idx1)
          ..openSelectedPhotoInFilmLab();
        await _awaitCondition(
          () => state().capturedRoll
              .firstWhere((f) => f.id == _firstFrameId)
              .hasLoadedPreview,
        );
        expect(state().selectedCapture?.hasLoadedPreview, isTrue);

        ctrl.updateRecipe(
          state().activeRecipe.copyWith(
            exposureCompensation: _editedExposureEv,
          ),
        );
        ctrl.revertPhotoEdit();
        expect(
          state().capturedRoll
              .firstWhere((f) => f.id == _firstFrameId)
              .hasLoadedPreview,
          isTrue,
        );

        ctrl.updateRecipe(
          state().activeRecipe.copyWith(
            exposureCompensation: _editedExposureEv,
          ),
        );
        ctrl.finishPhotoEdit(keepChanges: false);
        expect(
          state().capturedRoll
              .firstWhere((f) => f.id == _firstFrameId)
              .hasLoadedPreview,
          isTrue,
        );

        // 2. Editing an unhydrated #17+ frame pushes Quick Undo, and undoing hydrates its snapshot.
        expect(
          state().capturedRoll
              .firstWhere((f) => f.id == _secondFrameId)
              .hasLoadedPreview,
          isFalse,
        );
        ctrl
          ..selectCapturedFrame(
            state().capturedRoll.indexWhere((f) => f.id == _secondFrameId),
          )
          ..selectFilmStock(FilmStockId.tungsten800T);
        await ctrl.redevelopSelectedCaptureWithActiveRecipe();
        expect(
          state().quickUndoBanner?.actionKind,
          QuickUndoActionKind.photoLookOrFrameEdit,
        );
        await ctrl.undoLastQuickAction();
        await _awaitCondition(
          () => state().capturedRoll
              .firstWhere((f) => f.id == _secondFrameId)
              .hasLoadedPreview,
        );
        final undoneSecond = state().capturedRoll.firstWhere(
          (f) => f.id == _secondFrameId,
        );
        expect(undoneSecond.stockPreset.id, FilmStockId.chrome64);
        expect(undoneSecond.hasLoadedPreview, isTrue);

        // 3. Non-linear Darkroom composite (screen & photometric) loads ungraded.bmp from disk
        // when hasInMemoryUngradedPreview is false on cold-restored frames.
        final preCompositeCount = state().capturedRoll.length;
        await ctrl.developDarkroomComposite(
          selectedFrames: <CapturedFrameRecord>[
            state().capturedRoll[state().capturedRoll.length - 1],
            state().capturedRoll[state().capturedRoll.length - 2],
          ],
          blendMode: CompositeBlendMode.screen,
          autoEv: true,
        );
        await ctrl.waitForPendingCaptureFlushes();
        expect(state().capturedRoll.length, preCompositeCount + 1);
        expect(state().capturedRoll.first.hasLoadedPreview, isTrue);

        // 4. Cold restore with >= 16 newest entries in Trash still hydrates mergedRollFrames.first.
        final trashedLocations = createTestStorageLocations();
        final trashedSeedStore = CaptureRollStore(
          blobs: openCaptureRollBlobs(trashedLocations),
          bridge: bridge,
        );
        await _seedColdRollFrames(
          store: trashedSeedStore,
          bridge: bridge,
          count: totalFrames,
          trashedNewestCount: CaptureRollStore.eagerPreviewLimit,
        );
        final trashedContainer = createTestContainer(
          locations: trashedLocations,
        );
        await selectCalibrationBench(trashedContainer);
        await _awaitCondition(
          () =>
              trashedContainer.read(filmicStudioControllerProvider).rollRestore
                  is RollRestored &&
              trashedContainer
                  .read(filmicStudioControllerProvider)
                  .capturedRoll
                  .first
                  .hasLoadedPreview,
        );
        final restoredFirstActive = trashedContainer
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .first;
        expect(restoredFirstActive.id, _secondFrameId);
        expect(restoredFirstActive.hasLoadedPreview, isTrue);
      },
    );

    testWidgets(
      'DarkroomWorkspace re-hydrates selected photo when hasLoadedPreview transitions to false and GaplessBmpImage.evict clears ResizeImage keys',
      (tester) async {
        tester.view.physicalSize = _darkroomPhoneViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        late final ProviderContainer container;
        late final Uint8List sampleBmpBytes;
        await tester.runAsync(() async {
          final locations = createTestStorageLocations();
          const bridge = FilmicBridgeService();
          final preset = bridge.presetForStock(FilmStockId.chrome64);
          final dev = _buildFixtureDeveloped(bridge, preset);
          sampleBmpBytes = dev.previewBmpBytes;
          final store = CaptureRollStore(
            blobs: openCaptureRollBlobs(locations),
            bridge: bridge,
          );
          await _seedColdRollFrames(
            store: store,
            bridge: bridge,
            count: CaptureRollStore.maxResidentPreviews + 4,
          );
          container = createTestContainer(locations: locations);
          await selectCalibrationBench(container);
          await _awaitCondition(
            () =>
                container.read(filmicStudioControllerProvider).rollRestore
                    is RollRestored,
          );
        });

        // Populate both MemoryImage and contact-sheet ResizeImage keys in ImageCache.
        final imageCache = PaintingBinding.instance.imageCache;
        final memProvider = MemoryImage(sampleBmpBytes);
        final resizedProvider = ResizeImage.resizeIfNeeded(
          LayoutConstants.contactSheetThumbCacheWidth,
          null,
          memProvider,
        );
        late final Object resizedCacheKey;
        await tester.runAsync(() async {
          resizedCacheKey = await resizedProvider.obtainKey(
            ImageConfiguration.empty,
          );
          final c1 = Completer<void>();
          final s1 = memProvider.resolve(ImageConfiguration.empty);
          late final ImageStreamListener l1;
          l1 = ImageStreamListener((_, _) {
            s1.removeListener(l1);
            if (!c1.isCompleted) c1.complete();
          });
          s1.addListener(l1);
          await c1.future;

          final c2 = Completer<void>();
          final s2 = resizedProvider.resolve(ImageConfiguration.empty);
          late final ImageStreamListener l2;
          l2 = ImageStreamListener((_, _) {
            s2.removeListener(l2);
            if (!c2.isCompleted) c2.complete();
          });
          s2.addListener(l2);
          await c2.future;
        });
        expect(imageCache.containsKey(memProvider), isTrue);
        expect(imageCache.containsKey(resizedCacheKey), isTrue);
        GaplessBmpImage.evict(sampleBmpBytes);
        expect(imageCache.containsKey(memProvider), isFalse);
        expect(imageCache.containsKey(resizedCacheKey), isFalse);

        // Mount DarkroomWorkspace on #1 (unhydrated), verify it hydrates automatically.
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final oldestIdx =
            container.read(filmicStudioControllerProvider).capturedRoll.length -
            1;
        ctrl
          ..selectWorkspace(WorkspaceTab.darkroom)
          ..selectCapturedFrame(oldestIdx);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: DarkroomWorkspace())),
          ),
        );
        await tester.pump();
        await tester.runAsync(
          () => _awaitCondition(
            () =>
                container
                    .read(filmicStudioControllerProvider)
                    .selectedCapture
                    ?.hasLoadedPreview ??
                false,
          ),
        );
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture
              ?.hasLoadedPreview,
          isTrue,
        );
        expect(tester.takeException(), isNull);
      },
    );
  });

  group(
    'S40.2 Batch Prune Partial-Trash Survival, Crash-Safe Restore & Library Safety',
    () {
      test(
        'partial permanent Trash deletion after pruneAllRollRawNegatives preserves surviving .pruned.dng files and Quick Undo restores surviving RAW negatives',
        () async {
          final locations = createTestStorageLocations();
          final blobs = openCaptureRollBlobs(locations);
          final container = createTestContainer(locations: locations);
          await selectCalibrationBench(container);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          FilmicStudioState state() =>
              container.read(filmicStudioControllerProvider);

          await captureBenchFrame(container, CaptureMode.singleRawDng);
          await captureBenchFrame(container, CaptureMode.singleRawDng);
          await captureBenchFrame(container, CaptureMode.singleRawDng);
          await ctrl.waitForPendingCaptureFlushes();

          expect(await ctrl.pruneAllRollRawNegatives(), 3);
          expect(
            state().quickUndoBanner?.actionKind,
            QuickUndoActionKind.pruneAllRaws,
          );

          // Trash and permanently delete ONLY FRM-0002; FRM-0001 and FRM-0003 must keep .pruned.dng!
          await ctrl.trashPhotoById(_secondFrameId);
          await ctrl.permanentlyDeleteTrashedItem(_secondFrameId);
          await Future<void>.delayed(_pollStep);

          expect(
            await blobs.exists(
              CaptureRollPayloadIo.prunedNegativeBlobKey(_secondFrameId),
            ),
            isFalse,
          );
          expect(
            await blobs.exists(
              CaptureRollPayloadIo.prunedNegativeBlobKey(_firstFrameId),
            ),
            isTrue,
          );
          expect(
            await blobs.exists(
              CaptureRollPayloadIo.prunedNegativeBlobKey(_thirdFrameId),
            ),
            isTrue,
          );
          expect(state().canQuickUndo, isTrue);

          // Undo batch prune: surviving FRM-0001 and FRM-0003 recover their 16-bit RAW negatives!
          await ctrl.undoLastQuickAction();
          final restoredIds = state().capturedRoll
              .where((f) => f.developed.hasNegative && f.rawMetadata != null)
              .map((f) => f.id)
              .toSet();
          expect(restoredIds, equals(<String>{_firstFrameId, _thirdFrameId}));
          expect(
            await blobs.exists(
              CaptureRollPayloadIo.negativeBlobKey(_firstFrameId),
            ),
            isTrue,
          );
          expect(
            await blobs.exists(
              CaptureRollPayloadIo.negativeBlobKey(_thirdFrameId),
            ),
            isTrue,
          );
        },
      );

      test(
        'restorePrunedFrameNegatives commits roll_index.json before moving .pruned.dng, auto-heals interrupted restore, and serializes load() behind _activeWriteTail',
        () async {
          final locations = createTestStorageLocations();
          final spyBlobs = _OrderedMutationSpyBlobs(
            openCaptureRollBlobs(locations),
          );
          const bridge = FilmicBridgeService();
          final store = CaptureRollStore(blobs: spyBlobs, bridge: bridge);
          final container = createTestContainer(
            locations: locations,
            extraOverrides: <Override>[
              captureRollStoreProvider.overrideWithValue(store),
            ],
          );
          await selectCalibrationBench(container);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);

          await captureBenchFrame(container, CaptureMode.singleRawDng);
          await ctrl.waitForPendingCaptureFlushes();
          final prePruneSnapshot = container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .single;

          await store.softPruneFrameNegatives(<CapturedFrameRecord>[
            prePruneSnapshot,
          ]);
          spyBlobs.mutationLog.clear();

          // 1. Normal restore: roll_index.json write MUST precede negative.pruned.dng -> negative.dng move and manifest write.
          final restored = await store.restorePrunedFrameNegatives(
            <CapturedFrameRecord>[prePruneSnapshot],
          );
          expect(restored, hasLength(1));
          final indexWritePos = spyBlobs.mutationLog.indexOf(
            'write:${StorageConstants.rollIndexFileName}',
          );
          final movePos = spyBlobs.mutationLog.indexOf(
            'move:${CaptureRollPayloadIo.prunedNegativeBlobKey(_firstFrameId)}->${CaptureRollPayloadIo.negativeBlobKey(_firstFrameId)}',
          );
          final manifestPos = spyBlobs.mutationLog.indexOf(
            'write:$_firstFrameId/${StorageConstants.rollManifestFileName}',
          );
          expect(indexWritePos, greaterThanOrEqualTo(0));
          expect(movePos, greaterThan(indexWritePos));
          expect(manifestPos, greaterThan(movePos));

          // 2. Crash right after roll_index.json write (before move): cold-boot load() auto-heals .pruned.dng -> negative.dng!
          await store.softPruneFrameNegatives(<CapturedFrameRecord>[
            prePruneSnapshot,
          ]);
          spyBlobs.failMoveAfterNextIndexWrite = true;
          await expectLater(
            store.restorePrunedFrameNegatives(<CapturedFrameRecord>[
              prePruneSnapshot,
            ]),
            throwsA(isA<StateError>()),
          );
          expect(
            await spyBlobs.exists(
              CaptureRollPayloadIo.prunedNegativeBlobKey(_firstFrameId),
            ),
            isTrue,
          );
          final crashRecovered = await CaptureRollStore(
            blobs: openCaptureRollBlobs(locations),
            bridge: bridge,
          ).load();
          expect(crashRecovered.damaged, isEmpty);
          expect(crashRecovered.frames.single.developed.hasNegative, isTrue);

          // 3. load() awaits in-flight _activeWriteTail before clearing _entries or reading roll_index.json.
          final preset = bridge.presetForStock(FilmStockId.chrome64);
          final dev = _buildFixtureDeveloped(bridge, preset);
          final secondRecord = CapturedFrameRecord(
            id: _secondFrameId,
            timestampIso: _frameTimestampLabel,
            captureMode: CaptureMode.singleFilmJpeg,
            stockPreset: preset,
            recipeSnapshot: preset.recipe,
            baseRecipeSnapshot: preset.recipe,
            developed: DevelopedFrameSummary.of(dev),
            shutterSpeedS: AppConstants.defaultShutterSpeedS,
            focusDistanceM: AppConstants.defaultFocusDistanceM,
            lensFocalMm: _fixtureFocalMm,
            savedJpegLibraryUri: _macPersistedJpegPath,
            savedPhotosLibraryUri: _macPersistedPhotosUri,
            capturedAt: DateTime.utc(2026, 11, 12, 15, 0, 0),
          );
          final gate = Completer<void>();
          final entered = Completer<void>();
          spyBlobs
            ..writeIndexGate = gate
            ..enteredIndexWrite = entered;
          final inFlightPersist = store.persist(secondRecord, dev);
          await entered.future;
          var loadFinished = false;
          final concurrentLoad = store.load().then((r) {
            loadFinished = true;
            return r;
          });
          await Future<void>.delayed(_pollStep);
          expect(loadFinished, isFalse);
          spyBlobs.writeIndexGate = null;
          gate.complete();
          await inFlightPersist;
          final serializedRoll = await concurrentLoad;
          expect(serializedRoll.damaged, isEmpty);
          final restoredSecond = serializedRoll.frames.firstWhere(
            (f) => f.id == _secondFrameId,
          );
          expect(
            restoredSecond.savedPhotosLibraryUri,
            equals(_macPersistedPhotosUri),
          );
        },
      );

      test(
        'iOS JPEG-only re-save omits replaceJpegUri when savedDngLibraryUri shares the combined PhotoKit PHAsset',
        () async {
          const channel = MethodChannel(_iosMockChannelName);
          final saveArgsLog = <Map<Object?, Object?>>[];
          var callIndex = 0;
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(channel, (call) async {
                if (call.method ==
                    HardwareCameraMethod.saveToSystemLibrary.wire) {
                  final args = call.arguments as Map<Object?, Object?>;
                  saveArgsLog.add(args);
                  callIndex += 1;
                  if (callIndex == 1) {
                    return <String, Object?>{
                      HardwareCameraKey.saved: true,
                      HardwareCameraKey.savedPhotosUri: _iosCombinedAssetUri,
                      HardwareCameraKey.savedJpegUri: _iosCombinedAssetUri,
                      HardwareCameraKey.savedDngUri: _iosCombinedAssetUri,
                    };
                  }
                  return <String, Object?>{
                    HardwareCameraKey.saved: true,
                    HardwareCameraKey.savedPhotosUri: _iosReplacedJpegUri,
                    HardwareCameraKey.savedJpegUri: _iosReplacedJpegUri,
                  };
                }
                return true;
              });
          addTearDown(
            () => TestDefaultBinaryMessengerBinding
                .instance
                .defaultBinaryMessenger
                .setMockMethodCallHandler(channel, null),
          );

          final locations = createTestStorageLocations();
          final container = createTestContainer(
            locations: locations,
            includeDefaultPhotoLibrary: false,
            extraOverrides: <Override>[
              systemPhotoLibraryServiceProvider.overrideWithValue(
                SystemPhotoLibraryService(
                  platformOverride: HostCameraPlatform.ios,
                  controlChannelOverride: channel,
                ),
              ),
            ],
          );
          await selectCalibrationBench(container);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);

          await captureBenchFrame(container, CaptureMode.singleRawDng);
          await ctrl.waitForPendingCaptureFlushes();
          await Future<void>.delayed(_pollStep);
          expect(saveArgsLog, hasLength(1));

          // Prune internal RAW negative; external DNG lives inside _iosCombinedAssetUri in Apple Photos!
          expect(await ctrl.pruneSelectedCaptureRawNegative(), isTrue);

          // Re-save edited JPEG: must NOT pass replaceJpegUri (which would delete _iosCombinedAssetUri)!
          await ctrl.saveSelectedCaptureToLibrary();
          expect(saveArgsLog, hasLength(2));
          expect(saveArgsLog[1][HardwareCameraArg.replaceJpegUri], isNull);
          expect(saveArgsLog[1][HardwareCameraArg.dngPath], isNull);

          // External DNG URI stays preserved on the record while JPEG URI points to the new asset.
          final afterSave = container
              .read(filmicStudioControllerProvider)
              .selectedCapture!;
          expect(afterSave.savedDngLibraryUri, equals(_iosCombinedAssetUri));
          expect(afterSave.savedJpegLibraryUri, equals(_iosReplacedJpegUri));
        },
      );
    },
  );
}
