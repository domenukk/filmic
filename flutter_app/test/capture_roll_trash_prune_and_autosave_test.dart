import 'dart:convert';
import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/features/darkroom/film_roll_contact_sheet.dart';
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

const int _testWidth = 16;
const int _testHeight = 12;
const int _rgbChannels = 3;
const int _testR = 140;
const int _testG = 110;
const int _testB = 90;
const double _testFocalMm = 35.0;
const String _firstFrameId = 'FRM-0001';
const String _secondFrameId = 'FRM-0002';
const String _thirdFrameId = 'FRM-0003';
const String _fourthFrameId = 'FRM-0004';
const int _restoredAllRollCount = 4;
const Duration _lazyHydrationPollStep = Duration(milliseconds: 20);
const int _maxHydrationPollAttempts = 60;
const Size _wideContactSheetViewport = Size(2000, 320);
const String _frameTimestampLabel = 'JPEG · K64 · ISO 64';
const String _previewDecodeErrorToken = 'Preview decode failed';

Future<void> _verifyRestartedTrashRestoreAndPurge(
  StorageLocations locations,
  WriteTrackingRollBlobs trackingBlobs,
) async {
  final restarted = createTestContainer(
    locations: locations,
    extraOverrides: <Override>[
      captureRollStoreProvider.overrideWith(
        (ref) => CaptureRollStore(
          blobs: trackingBlobs,
          bridge: ref.watch(filmicBridgeServiceProvider),
        ),
      ),
    ],
  );
  await selectCalibrationBench(restarted);
  FilmicStudioState state() => restarted.read(filmicStudioControllerProvider);
  final ctrl = restarted.read(filmicStudioControllerProvider.notifier);

  expect(
    state().capturedRoll.map((f) => f.id),
    orderedEquals(<String>[_secondFrameId, _firstFrameId]),
  );
  expect(state().trashedRoll.map((f) => f.id), <String>[_thirdFrameId]);
  final afterNew = await captureBenchFrame(
    restarted,
    CaptureMode.singleFilmJpeg,
  );
  expect(afterNew.capturedRoll.first.id, _fourthFrameId);

  await ctrl.restoreTrashedItem(_thirdFrameId);
  expect(state().trashedRoll, isEmpty);
  expect(state().capturedRoll.map((f) => f.id), contains(_thirdFrameId));

  await ctrl.trashPhotoById(_secondFrameId);
  await ctrl.trashPhotoById(_firstFrameId);
  expect(state().trashedCount, 2);
  await ctrl.restoreAllTrashedItems();
  expect(state().hasTrashedItems, isFalse);
  expect(state().capturedRoll.length, _restoredAllRollCount);

  await ctrl.trashPhotoById(_thirdFrameId);
  await ctrl.trashPhotoById(_firstFrameId);
  trackingBlobs.clearLog();
  await ctrl.permanentlyDeleteTrashedItem(_thirdFrameId);
  expect(
    trackingBlobs.deletedKeys,
    contains(CaptureRollPayloadIo.negativeBlobKey(_thirdFrameId)),
  );
  expect(
    await trackingBlobs.exists(
      '$_thirdFrameId${StorageConstants.rollKeySeparator}${StorageConstants.rollDevelopedFileName}',
    ),
    isFalse,
  );
  expect(state().trashedRoll.map((f) => f.id), <String>[_firstFrameId]);

  await ctrl.emptyTrash();
  expect(state().hasTrashedItems, isFalse);
  expect(
    await trackingBlobs.exists(
      CaptureRollPayloadIo.negativeBlobKey(_firstFrameId),
    ),
    isFalse,
  );

  final finalLoaded = await CaptureRollStore(
    blobs: openCaptureRollBlobs(locations),
    bridge: const FilmicBridgeService(),
  ).load();
  expect(finalLoaded.damaged, isEmpty);
  expect(
    finalLoaded.frames.map((f) => f.id),
    orderedEquals(<String>[_fourthFrameId, _secondFrameId]),
  );
}

Future<void> _verifyDarkroomLookAndFrameQuickUndo(
  ProviderContainer container,
  FilmicStudioController controller,
  StorageLocations locations,
) async {
  FilmicStudioState state() => container.read(filmicStudioControllerProvider);
  controller.selectCapturedFrame(0);
  expect(state().selectedCapture?.id, _thirdFrameId);
  final originalPhoto = state().selectedCapture!;
  expect(originalPhoto.showFullNegative, isFalse);
  expect(originalPhoto.stockPreset.id, FilmStockId.chrome64);

  await controller.toggleSelectedCaptureFullNegative();
  expect(state().selectedCapture?.showFullNegative, isTrue);
  expect(
    state().quickUndoBanner?.actionKind,
    QuickUndoActionKind.photoLookOrFrameEdit,
  );
  await controller.undoLastQuickAction();
  expect(state().selectedCapture?.showFullNegative, isFalse);

  expect(controller.effectivePhotoFrameConfig.preset, PhotoFramePreset.off);
  expect(state().photoFrameConfig.preset, PhotoFramePreset.off);
  controller.selectPhotoFramePreset(PhotoFramePreset.filmRebate35mm);
  expect(
    controller.effectivePhotoFrameConfig.preset,
    PhotoFramePreset.filmRebate35mm,
  );
  expect(
    state().selectedCapture?.frameConfigOverride?.preset,
    PhotoFramePreset.filmRebate35mm,
  );
  // Darkroom per-photo frame edit leaves global camera default untouched.
  expect(state().photoFrameConfig.preset, PhotoFramePreset.off);
  await controller.undoLastQuickAction();
  expect(controller.effectivePhotoFrameConfig.preset, PhotoFramePreset.off);
  expect(state().photoFrameConfig.preset, PhotoFramePreset.off);

  controller.selectFilmStock(FilmStockId.tungsten800T);
  await controller.redevelopSelectedCaptureWithActiveRecipe();
  expect(state().selectedCapture?.stockPreset.id, FilmStockId.tungsten800T);
  await controller.undoLastQuickAction();
  expect(state().selectedCapture?.stockPreset.id, FilmStockId.chrome64);

  await controller.toggleCaptureRollCharacterFresh(_thirdFrameId);
  expect(state().selectedCapture?.rollCharacterBypassed, isTrue);
  await controller.undoLastQuickAction();
  expect(state().selectedCapture?.rollCharacterBypassed, isFalse);

  final reloaded = await CaptureRollStore(
    blobs: openCaptureRollBlobs(locations),
    bridge: const FilmicBridgeService(),
  ).load();
  final reloadedThird = reloaded.frames.firstWhere(
    (f) => f.id == _thirdFrameId,
  );
  expect(reloadedThird.stockPreset.id, FilmStockId.chrome64);
  expect(reloadedThird.isTrashed, isFalse);
  expect(reloaded.videoClips.every((c) => !c.isTrashed), isTrue);
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Trash Bin, Restore, Permanent Purge & Quick Undo (S36.1)', () {
    test(
      'soft-deleting a photo persists trashedAt without deleting blobs, advances selection, survives restart without ID collision, and supports restore & permanent purge',
      () async {
        final locations = createTestStorageLocations();
        final trackingBlobs = WriteTrackingRollBlobs(
          openCaptureRollBlobs(locations),
        );
        final container = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            captureRollStoreProvider.overrideWith(
              (ref) => CaptureRollStore(
                blobs: trackingBlobs,
                bridge: ref.watch(filmicBridgeServiceProvider),
              ),
            ),
          ],
        );
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await captureBenchFrame(container, CaptureMode.singleRawDng);
        await captureBenchFrame(container, CaptureMode.singleFilmJpeg);
        await captureBenchFrame(container, CaptureMode.singleRawDng);

        controller.selectWorkspace(WorkspaceTab.darkroom);
        final beforeTrash = container.read(filmicStudioControllerProvider);
        expect(
          beforeTrash.capturedRoll.map((f) => f.id),
          orderedEquals(<String>[_thirdFrameId, _secondFrameId, _firstFrameId]),
        );
        expect(beforeTrash.selectedCapture?.id, _thirdFrameId);
        expect(beforeTrash.canQuickUndo, isFalse);

        trackingBlobs.clearLog();
        await controller.trashSelectedRollItem();

        final afterTrash = container.read(filmicStudioControllerProvider);
        expect(
          afterTrash.capturedRoll.map((f) => f.id),
          orderedEquals(<String>[_secondFrameId, _firstFrameId]),
        );
        expect(afterTrash.trashedRoll.single.id, _thirdFrameId);
        expect(afterTrash.trashedRoll.single.isTrashed, isTrue);
        expect(afterTrash.trashedCount, 1);
        expect(afterTrash.hasTrashedItems, isTrue);
        expect(afterTrash.selectedCapture?.id, _secondFrameId);
        expect(
          afterTrash.quickUndoBanner?.actionKind,
          QuickUndoActionKind.trashPhoto,
        );
        expect(afterTrash.canQuickUndo, isTrue);
        expect(trackingBlobs.deletedKeys, isEmpty);
        expect(
          await trackingBlobs.exists(
            CaptureRollPayloadIo.negativeBlobKey(_thirdFrameId),
          ),
          isTrue,
        );
        expect(
          await trackingBlobs.exists(
            '$_thirdFrameId${StorageConstants.rollKeySeparator}${StorageConstants.rollDevelopedFileName}',
          ),
          isTrue,
        );

        final rawIndexBytes = await trackingBlobs.read(
          StorageConstants.rollIndexFileName,
        );
        final decodedIndex =
            jsonDecode(utf8.decode(rawIndexBytes!)) as Map<String, Object?>;
        final thirdIndexEntry = RollIndexEntry.fromJson(
          rollIndexFrames(
            decodedIndex,
          ).firstWhere((e) => rawRollEntryId(e) == _thirdFrameId),
        );
        expect(thirdIndexEntry.trashedAt, isNotNull);
        await _verifyRestartedTrashRestoreAndPurge(locations, trackingBlobs);
      },
    );

    test(
      'undoLastQuickAction restores trashed photos and video clips to their original indices and reverts Darkroom look, full-negative, frame, and fresh-character edits',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await captureBenchFrame(container, CaptureMode.singleRawDng);
        await captureBenchFrame(container, CaptureMode.singleFilmJpeg);
        await captureBenchFrame(container, CaptureMode.singleRawDng);

        controller.selectCaptureMode(CaptureMode.video);
        for (var i = 0; i < 4; i++) {
          await controller.triggerShutterCapture();
        }

        final initialClips = container
            .read(filmicStudioControllerProvider)
            .capturedVideoClips
            .map((c) => c.id)
            .toList();
        expect(initialClips, hasLength(2));
        final olderVideoId = initialClips[1];

        controller.selectWorkspace(WorkspaceTab.darkroom);

        await controller.trashPhotoById(_secondFrameId);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .map((f) => f.id),
          orderedEquals(<String>[_thirdFrameId, _firstFrameId]),
        );
        controller.dismissQuickUndoBanner();
        expect(
          container.read(filmicStudioControllerProvider).quickUndoBanner,
          isNull,
        );
        expect(
          container.read(filmicStudioControllerProvider).canQuickUndo,
          isTrue,
        );

        await controller.undoLastQuickAction();
        final afterPhotoUndo = container.read(filmicStudioControllerProvider);
        expect(
          afterPhotoUndo.capturedRoll.map((f) => f.id),
          orderedEquals(<String>[_thirdFrameId, _secondFrameId, _firstFrameId]),
        );
        expect(afterPhotoUndo.capturedRoll[1].isTrashed, isFalse);
        expect(afterPhotoUndo.trashedRoll, isEmpty);

        await controller.trashVideoClipById(olderVideoId);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .trashedRollItems
              .single
              .id,
          olderVideoId,
        );
        await controller.undoLastQuickAction();
        final afterVideoUndo = container.read(filmicStudioControllerProvider);
        expect(
          afterVideoUndo.capturedVideoClips.map((c) => c.id),
          orderedEquals(initialClips),
        );
        expect(afterVideoUndo.trashedVideoClips, isEmpty);
        await _verifyDarkroomLookAndFrameQuickUndo(
          container,
          controller,
          locations,
        );
      },
    );
  });

  group('RAW Pruning, Export Removal & Auto RAW Save (S37.2)', () {
    test(
      'prunes single and all RAW negatives while keeping developed.jpg, previews, and 0 damaged entries across restart',
      () async {
        final locations = createTestStorageLocations();
        final blobs = openCaptureRollBlobs(locations);
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        await captureBenchFrame(container, CaptureMode.singleRawDng);
        await captureBenchFrame(container, CaptureMode.singleFilmJpeg);
        await captureBenchFrame(container, CaptureMode.singleRawDng);
        await ctrl.waitForPendingCaptureFlushes();
        ctrl
          ..selectWorkspace(WorkspaceTab.darkroom)
          ..selectCapturedFrame(0);
        expect(
          container.read(filmicStudioControllerProvider).prunableRawCount,
          2,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .canPruneSelectedCaptureRaw,
          isTrue,
        );

        expect(await ctrl.pruneSelectedCaptureRawNegative(), isTrue);
        final afterSingle = container.read(filmicStudioControllerProvider);
        expect(afterSingle.selectedCapture?.developed.hasNegative, isFalse);
        expect(afterSingle.selectedCapture?.rawMetadata, isNull);
        expect(afterSingle.inspectedDngMetadata, isNull);
        expect(afterSingle.canPruneSelectedCaptureRaw, isFalse);
        expect(afterSingle.prunableRawCount, 1);
        expect(await blobs.exists('$_thirdFrameId/negative.dng'), isFalse);
        expect(await blobs.exists('$_thirdFrameId/developed.jpg'), isTrue);
        expect(await blobs.exists('$_thirdFrameId/preview.jpg'), isTrue);
        expect(await blobs.exists('$_thirdFrameId/ungraded.bmp'), isFalse);

        expect(await ctrl.pruneAllRollRawNegatives(), 1);
        expect(
          container.read(filmicStudioControllerProvider).prunableRawCount,
          0,
        );
        expect(await blobs.exists('$_firstFrameId/negative.dng'), isFalse);

        final restored = await CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: const FilmicBridgeService(),
        ).load();
        expect(restored.damaged, isEmpty);
        expect(restored.frames, hasLength(3));
        expect(restored.frames.every((f) => !f.developed.hasNegative), isTrue);
        expect(restored.frames.every((f) => f.rawMetadata == null), isTrue);
      },
    );

    test(
      'removeSelectedCaptureExport and removeCaptureExportById delete disk and Android MediaStore exports and clear URIs',
      () async {
        final desktopContainer = createTestContainer(
          locations: createTestStorageLocations(),
        );
        await selectCalibrationBench(desktopContainer);
        final desktopCtrl = desktopContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        await captureBenchFrame(desktopContainer, CaptureMode.singleRawDng);
        await desktopCtrl.waitForPendingCaptureFlushes();
        desktopCtrl.selectWorkspace(WorkspaceTab.darkroom);

        final bundle = (await desktopCtrl.exportSelectedCaptureBundle())!;
        expect(File(bundle.jpgPath).existsSync(), isTrue);
        expect(File(bundle.dngPath!).existsSync(), isTrue);
        expect(File(bundle.filmicSidecarPath).existsSync(), isTrue);
        expect(await desktopCtrl.removeSelectedCaptureExport(), isTrue);
        expect(File(bundle.jpgPath).existsSync(), isFalse);
        expect(File(bundle.dngPath!).existsSync(), isFalse);
        expect(File(bundle.filmicSidecarPath).existsSync(), isFalse);
        final clearedDesktop = desktopContainer.read(
          filmicStudioControllerProvider,
        );
        expect(clearedDesktop.lastExportedBundle, isNull);
        expect(clearedDesktop.selectedCapture?.savedJpegLibraryUri, isNull);
        expect(clearedDesktop.selectedCapture?.savedDngLibraryUri, isNull);
        expect(clearedDesktop.canRemoveSelectedCaptureExport, isFalse);

        const mockChannel = MethodChannel('co.dmnk.filmic.test/control_s37_2');
        final deletedUris = <String>[];
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(mockChannel, (call) async {
              if (call.method ==
                  HardwareCameraMethod.saveToSystemLibrary.wire) {
                return <String, Object?>{
                  HardwareCameraKey.saved: true,
                  HardwareCameraKey.savedJpegUri:
                      'content://media/external/images/media/701',
                  HardwareCameraKey.savedDngUri:
                      'content://media/external/images/media/702',
                };
              }
              final args = call.arguments as Map<Object?, Object?>;
              deletedUris.addAll(
                (args[HardwareCameraArg.uris] as List).cast<String>(),
              );
              return <String, Object?>{HardwareCameraKey.deletedCount: 2};
            });
        addTearDown(
          () => TestDefaultBinaryMessengerBinding
              .instance
              .defaultBinaryMessenger
              .setMockMethodCallHandler(mockChannel, null),
        );

        final androidLocations = createTestStorageLocations();
        final androidContainer = createTestContainer(
          locations: androidLocations,
          includeDefaultPhotoLibrary: false,
          extraOverrides: <Override>[
            systemPhotoLibraryServiceProvider.overrideWithValue(
              SystemPhotoLibraryService(
                platformOverride: HostCameraPlatform.android,
                controlChannelOverride: mockChannel,
              ),
            ),
          ],
        );
        await selectCalibrationBench(androidContainer);
        final androidCtrl = androidContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        await captureBenchFrame(androidContainer, CaptureMode.singleRawDng);
        await androidCtrl.waitForPendingCaptureFlushes();
        expect(
          await androidCtrl.removeCaptureExportById(_firstFrameId),
          isTrue,
        );
        expect(
          deletedUris,
          containsAll(<String>[
            'content://media/external/images/media/701',
            'content://media/external/images/media/702',
          ]),
        );

        final reloaded = await CaptureRollStore(
          blobs: openCaptureRollBlobs(androidLocations),
          bridge: const FilmicBridgeService(),
        ).load();
        expect(reloaded.frames.single.savedJpegLibraryUri, isNull);
        expect(reloaded.frames.single.savedDngLibraryUri, isNull);
      },
    );

    test(
      'auto-saves RAW .dng when saveRawDngToLibrary is true, skips when false, stages byte-backed mobile saves, and formats explanations',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        await captureBenchFrame(container, CaptureMode.singleRawDng);
        await ctrl.waitForPendingCaptureFlushes();
        final first = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .first;
        expect(first.savedJpegLibraryUri, isNotNull);
        expect(File(first.savedDngLibraryUri!).existsSync(), isTrue);

        ctrl.setSaveRawDngToLibrary(false);
        await captureBenchFrame(container, CaptureMode.singleRawDng);
        await ctrl.waitForPendingCaptureFlushes();
        final second = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .first;
        expect(second.savedJpegLibraryUri, isNotNull);
        expect(second.savedDngLibraryUri, isNull);
        final reloaded = await CaptureRollStore(
          blobs: openCaptureRollBlobs(locations),
          bridge: const FilmicBridgeService(),
        ).load();
        expect(reloaded.studioSettings?.saveRawDngToLibrary, isFalse);

        const mobileChannel = MethodChannel('co.dmnk.filmic.test/mobile_stage');
        String? stagedPath;
        var existedDuringCall = false;
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(mobileChannel, (call) async {
              final args = call.arguments as Map<Object?, Object?>;
              stagedPath = args[HardwareCameraArg.jpegPath] as String?;
              existedDuringCall =
                  stagedPath != null && File(stagedPath!).existsSync();
              return <String, Object?>{
                HardwareCameraKey.saved: true,
                HardwareCameraKey.savedJpegUri:
                    'content://media/external/images/media/900',
              };
            });
        addTearDown(
          () => TestDefaultBinaryMessengerBinding
              .instance
              .defaultBinaryMessenger
              .setMockMethodCallHandler(mobileChannel, null),
        );

        final mobileContainer = createTestContainer(
          includeDefaultPhotoLibrary: false,
          extraOverrides: <Override>[
            systemPhotoLibraryServiceProvider.overrideWithValue(
              SystemPhotoLibraryService(
                platformOverride: HostCameraPlatform.ios,
                controlChannelOverride: mobileChannel,
              ),
            ),
          ],
        );
        await selectCalibrationBench(mobileContainer);
        final mobileCtrl = mobileContainer.read(
          filmicStudioControllerProvider.notifier,
        )..setSaveRawDngToLibrary(false);
        await captureBenchFrame(mobileContainer, CaptureMode.singleFilmJpeg);
        await mobileCtrl.waitForPendingCaptureFlushes();
        expect(existedDuringCall, isTrue);
        // Unedited already-saved frame performs an instant 'Saved ✓' no-op;
        // byte-backed staging via saveCaptureWithMetadata cleans up temp files!
        expect(
          await mobileCtrl.saveSelectedCaptureToLibrary(),
          'content://media/external/images/media/900',
        );
        final byteStagedService = SystemPhotoLibraryService(
          platformOverride: HostCameraPlatform.ios,
          controlChannelOverride: mobileChannel,
        );
        await byteStagedService.saveCaptureWithMetadata(
          basename: 'FMC_20261115_120000',
          jpegBytes: Uint8List.fromList(<int>[0xFF, 0xD8, 0xFF, 0xD9]),
        );
        expect(existedDuringCall, isTrue);
        expect(File(stagedPath!).existsSync(), isFalse);

        final recipe = mobileContainer
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .copyWith(
              name: 'Kodachrome 64',
              description: 'Warm archival slide',
            );
        expect(recipe.explanation, 'Warm archival slide');
        expect(
          recipe.formatShareableRecipeText('filmic://recipe?json=abc'),
          'Kodachrome 64 — Warm archival slide\nfilmic://recipe?json=abc',
        );
      },
    );
  });

  group('Crash-Safe Soft-Prune & Contact Sheet Lazy Hydration (S39.3)', () {
    test(
      'CaptureRollStore.load auto-recovers frame when negative.dng moved to negative.pruned.dng before roll_index.json updated',
      () async {
        final locations = createTestStorageLocations();
        final blobs = openCaptureRollBlobs(locations);
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        await captureBenchFrame(container, CaptureMode.singleRawDng);
        await ctrl.waitForPendingCaptureFlushes();

        final negKey = CaptureRollPayloadIo.negativeBlobKey(_firstFrameId);
        final prunedKey = CaptureRollPayloadIo.prunedNegativeBlobKey(
          _firstFrameId,
        );
        expect(await blobs.exists(negKey), isTrue);

        // Simulate crash mid-softPruneFrameNegatives after renaming negative.dng -> negative.pruned.dng.
        await blobs.move(negKey, prunedKey);
        expect(await blobs.exists(negKey), isFalse);
        expect(await blobs.exists(prunedKey), isTrue);

        final coldLoaded = await CaptureRollStore(
          blobs: blobs,
          bridge: const FilmicBridgeService(),
        ).load();
        expect(coldLoaded.damaged, isEmpty);
        expect(coldLoaded.frames, hasLength(1));
        expect(coldLoaded.frames.single.id, _firstFrameId);
        expect(
          coldLoaded.frames.single.summary.developedSizeBytes,
          greaterThan(0),
        );
      },
    );

    testWidgets(
      'FilmRollContactSheet and ContactSheetRollCard render empty previewBmpBytes without decode errors and hydrate #17+ tiles',
      (tester) async {
        tester.view.physicalSize = _wideContactSheetViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final logs = <String>[];
        final prevDebugPrint = debugPrint;
        debugPrint = (String? msg, {int? wrapWidth}) {
          if (msg != null) logs.add(msg);
        };
        try {
          late final ProviderContainer container;
          await tester.runAsync(() async {
            final locations = createTestStorageLocations();
            const bridge = FilmicBridgeService();
            final writer = CaptureRollStore(
              blobs: openCaptureRollBlobs(locations),
              bridge: bridge,
            );
            final preset = bridge.presetForStock(FilmStockId.chrome64);
            final rgb = Uint8List(_testWidth * _testHeight * _rgbChannels);
            for (var i = 0; i < rgb.length; i += _rgbChannels) {
              rgb[i] = _testR;
              rgb[i + 1] = _testG;
              rgb[i + 2] = _testB;
            }
            final dev = bridge.developRgbFrame(
              rgbBytes: rgb,
              width: _testWidth,
              height: _testHeight,
              recipe: preset.recipe,
              stockId: preset.id,
            );
            final total = CaptureRollStore.eagerPreviewLimit + 2;
            for (var n = 1; n <= total; n++) {
              await writer.persist(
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
                  lensFocalMm: _testFocalMm,
                  capturedAt: DateTime.utc(2026, 11, 10, 14, 0, n),
                ),
                dev,
              );
            }
            container = createTestContainer(locations: locations);
            await selectCalibrationBench(container);
            for (
              var i = 0;
              i < _maxHydrationPollAttempts &&
                  container.read(filmicStudioControllerProvider).rollRestore
                      is! RollRestored;
              i++
            ) {
              await Future<void>.delayed(_lazyHydrationPollStep);
            }
          });

          final initialOldest = container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .last;
          expect(initialOldest.id, _firstFrameId);
          expect(initialOldest.hasLoadedPreview, isFalse);
          expect(initialOldest.summary.previewBmpBytes, isEmpty);

          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: MaterialApp(
                home: Scaffold(
                  body: Consumer(
                    builder: (context, ref, _) {
                      final st = ref.watch(filmicStudioControllerProvider);
                      return Column(
                        children: <Widget>[
                          ContactSheetRollCard(
                            cardKey: const Key('direct_empty_preview_card'),
                            frameId: _firstFrameId,
                            caption: _firstFrameId,
                            isSelected: false,
                            isCompositeSelected: false,
                            onTap: () {},
                            session: st.filmRollSession,
                            previewBytes: Uint8List(0),
                            isDeveloping: false,
                          ),
                          Expanded(
                            child: FilmRollContactSheet(
                              studioState: st,
                              controller: ref.read(
                                filmicStudioControllerProvider.notifier,
                              ),
                            ),
                          ),
                        ],
                      );
                    },
                  ),
                ),
              ),
            ),
          );
          await tester.pump();
          await tester.runAsync(() async {
            for (
              var i = 0;
              i < _maxHydrationPollAttempts &&
                  !container
                      .read(filmicStudioControllerProvider)
                      .capturedRoll
                      .last
                      .hasLoadedPreview;
              i++
            ) {
              await Future<void>.delayed(_lazyHydrationPollStep);
            }
          });
          await tester.pump();

          expect(tester.takeException(), isNull);
          expect(
            logs.where((m) => m.contains(_previewDecodeErrorToken)),
            isEmpty,
          );
          expect(
            container
                .read(filmicStudioControllerProvider)
                .capturedRoll
                .last
                .hasLoadedPreview,
            isTrue,
          );
        } finally {
          debugPrint = prevDebugPrint;
        }
      },
    );
  });
}
