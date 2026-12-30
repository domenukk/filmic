import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/utils/fmc_media_naming.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/filmic_capture_worker.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int _testFrameWidth = 96;
const int _testFrameHeight = 72;
const int _compactPreviewWidth = 32;
const int _compactPreviewHeight = 24;
const int _burstSceneWidth = 640;
const int _burstSceneHeight = 480;
const int _rgbChannels = 3;
const int _byteMask = 0xFF;
const int _workerRgbStride = 29;
const int _testIso = 400;
const int _pass1Iso = 200;
const int _meteredInitialIso = 640;
const int _meteredFollowupIso = 320;
const int _meteredInitialExposureNs = 8000000;
const int _meteredFollowupExposureNs = 4000000;
const double _testShutterSpeedS = 1.0 / 125.0;
const double _testFocusDistanceM = 1.5;
const double _synthTimeSec = 0.25;
const double _gravityMajorAxisG = 0.98;
const double _gravityMinorRollJitterG = 0.05;
const double _zeroGravityG = 0.0;
const int _warmR = 228;
const int _warmG = 182;
const int _warmB = 118;
const int _coolR = 52;
const int _coolG = 164;
const int _coolB = 236;

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Background Isolate Worker, Live Continuity & Off-Viewfinder Gravity', () {
    testWidgets(
      'Real persistent background Isolate executes all synthetic and RAW/JPEG capture jobs off the UI thread',
      (tester) async {
        await tester.runAsync(() async {
          const bridge = FilmicBridgeService();
          final worker = FilmicCaptureWorker(
            bridge: bridge,
            forceBackgroundIsolate: true,
          );
          await worker.warmUp();

          final recipe = bridge.presetForStock(FilmStockId.vivid400).recipe;

          final rawResult = await worker.captureSyntheticRawDng(
            scene: SyntheticScenePreset.colorCheckerStudio,
            width: _testFrameWidth,
            height: _testFrameHeight,
            iso: _testIso,
            shutterSpeedS: _testShutterSpeedS,
            focusDistanceM: _testFocusDistanceM,
            recipe: recipe,
            stockId: FilmStockId.vivid400,
          );
          expect(rawResult.dngBytes, isNotEmpty);
          expect(rawResult.metadata.cfaPattern, equals('RGGB'));
          expect(rawResult.developed.jpegBytes, isNotEmpty);
          expect(rawResult.developed.previewBmpBytes, isNotEmpty);

          final jpegResult = await worker.captureSyntheticFilmJpeg(
            scene: SyntheticScenePreset.neonNightStreet,
            width: _testFrameWidth,
            height: _testFrameHeight,
            iso: _testIso,
            shutterSpeedS: _testShutterSpeedS,
            focusDistanceM: _testFocusDistanceM,
            timeSec: _synthTimeSec,
            recipe: recipe,
            stockId: FilmStockId.vivid400,
          );
          expect(jpegResult.jpegBytes, isNotEmpty);

          final burstResult = await worker.captureSyntheticBurstStack(
            scene: SyntheticScenePreset.highContrastArchitecture,
            width: _testFrameWidth,
            height: _testFrameHeight,
            iso: _testIso,
            shutterSpeedS: _testShutterSpeedS,
            focusDistanceM: _testFocusDistanceM,
            recipe: recipe,
            stockId: FilmStockId.vivid400,
          );
          expect(burstResult.developed.jpegBytes, isNotEmpty);
          expect(burstResult.metadata?.cfaPattern, equals('RGGB'));

          final hdrResult = await worker.captureSyntheticBracketHdr(
            scene: SyntheticScenePreset.goldenHourPortrait,
            width: _testFrameWidth,
            height: _testFrameHeight,
            baseShutterSpeedS: _testShutterSpeedS,
            focusDistanceM: _testFocusDistanceM,
            hdrRecipe: recipe,
            stockId: FilmStockId.vivid400,
          );
          expect(hdrResult.developed.jpegBytes, isNotEmpty);

          final multiResult = await worker.captureSyntheticMultiExposurePass2(
            scene: SyntheticScenePreset.monochromeStillLife,
            width: _testFrameWidth,
            height: _testFrameHeight,
            pass1Iso: _pass1Iso,
            pass1ShutterSpeedS: _testShutterSpeedS,
            pass2Iso: _testIso,
            pass2ShutterSpeedS: _testShutterSpeedS,
            focusDistanceM: _testFocusDistanceM,
            compositeRecipe: recipe,
            stockId: FilmStockId.vivid400,
          );
          expect(multiResult.developed.jpegBytes, isNotEmpty);

          final redevelopedDng = await worker.developDngFileBytes(
            dngBytes: rawResult.dngBytes,
            recipe: recipe,
            stockId: FilmStockId.vivid400,
          );
          expect(redevelopedDng.jpegBytes, isNotEmpty);

          final redevelopedEncoded = await worker.developEncodedPhoto(
            encodedBytes: rawResult.developed.previewBmpBytes,
            recipe: recipe,
            stockId: FilmStockId.vivid400,
          );
          expect(redevelopedEncoded.jpegBytes, isNotEmpty);
        });
      },
    );

    test(
      'Startup photo captured before async roll restore completes is re-numbered above restored frames without data loss',
      () async {
        final sharedLocations = createTestStorageLocations();

        final seedContainer = ProviderContainer(
          overrides: <Override>[storageOverride(sharedLocations)],
        );
        final seedController = seedContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        await seedController.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await seedController.triggerShutterCapture();
        await seedController.triggerShutterCapture();
        await seedController.waitForPendingCaptureFlushes();
        expect(
          seedContainer
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .map((f) => f.id)
              .toList(),
          equals(<String>['FRM-0002', 'FRM-0001']),
        );
        seedContainer.dispose();

        final loadGate = Completer<void>();
        final innerBlobs = openCaptureRollBlobs(sharedLocations);
        final gatedBlobs = _GatedCaptureRollBlobs(
          inner: innerBlobs,
          initialReadGate: loadGate.future,
        );
        final container = ProviderContainer(
          overrides: <Override>[
            storageOverride(sharedLocations),
            captureRollStoreProvider.overrideWith(
              (ref) => CaptureRollStore(
                blobs: gatedBlobs,
                bridge: ref.watch(filmicBridgeServiceProvider),
              ),
            ),
          ],
        );
        addTearDown(container.dispose);

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );

        await controller.triggerShutterCapture();
        await controller.triggerShutterCapture();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .map((f) => f.id)
              .toList(),
          equals(<String>['FRM-0002', 'FRM-0001']),
        );

        gatedBlobs.gateReads = false;
        loadGate.complete();
        await controller.waitForPendingCaptureFlushes();

        final mergedIds = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .map((f) => f.id)
            .toList();
        expect(
          mergedIds,
          equals(<String>['FRM-0004', 'FRM-0003', 'FRM-0002', 'FRM-0001']),
        );

        final selectedCapture = container
            .read(filmicStudioControllerProvider)
            .selectedCapture;
        expect(selectedCapture, isNotNull);
        expect(selectedCapture!.id, equals('FRM-0004'));
        expect(
          selectedCapture.effectiveExportBasename,
          startsWith('${FmcMediaNaming.prefix}_'),
        );
        final exported = await controller.exportSelectedCaptureBundle();
        expect(exported, isNotNull);
        expect(
          exported!.jpgPath,
          contains(selectedCapture.effectiveExportBasename),
        );

        final verifyStore = CaptureRollStore(
          blobs: innerBlobs,
          bridge: const FilmicBridgeService(),
        );
        final diskRoll = await verifyStore.load();
        expect(
          diskRoll.frames.map((f) => f.id).toList(),
          equals(<String>['FRM-0004', 'FRM-0003', 'FRM-0002', 'FRM-0001']),
        );
      },
    );

    testWidgets(
      'Live preview frames continue developing and updating state.liveFrame without freeze while still capture is in flight and ShutterSnapOverlay is animating',
      (tester) async {
        final darkFrameBytes = Uint8List.fromList(
          List<int>.filled(
            _testFrameWidth * _testFrameHeight * _rgbChannels,
            _compactPreviewHeight,
          ),
        );
        final (container, _, delayedDriver) = await mountDelayedLiveCameraApp(
          tester,
          initialFrame: CapturedRgbCameraFrame(
            width: _testFrameWidth,
            height: _testFrameHeight,
            rgbBytes: darkFrameBytes,
            sensorIso: _meteredInitialIso,
            sensorExposureTimeNs: _meteredInitialExposureNs,
          ),
        );

        final beforeSnapFrame = container
            .read(filmicStudioControllerProvider)
            .liveFrame;
        expect(beforeSnapFrame, isNotNull);
        final initialGradedBytes = Uint8List.fromList(
          beforeSnapFrame!.gradedBmpBytes,
        );
        final initialSimTime = container
            .read(filmicStudioControllerProvider)
            .simulationTimeSec;

        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 100));

        expect(delayedDriver.captureGate.isCompleted, isFalse);
        expect(
          find.byKey(const Key('shutter_flying_capture_card')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('shutter_flying_capture_card')),
          findsOneWidget,
        );
        expect(
          delayedDriver.lastCaptureRequest?.iso,
          equals(_meteredInitialIso),
        );

        final brightWarmBytes = Uint8List.fromList(
          List<int>.generate(
            _testFrameWidth * _testFrameHeight * _rgbChannels,
            (i) => switch (i % _rgbChannels) {
              0 => _warmR,
              1 => _warmG,
              _ => _warmB,
            },
          ),
        );
        delayedDriver.pushPreviewFrame(
          CapturedRgbCameraFrame(
            width: _testFrameWidth,
            height: _testFrameHeight,
            rgbBytes: brightWarmBytes,
            sensorIso: _meteredFollowupIso,
            sensorExposureTimeNs: _meteredFollowupExposureNs,
          ),
        );
        await tester.pump(const Duration(milliseconds: 40));

        final midFlightFrame1 = container
            .read(filmicStudioControllerProvider)
            .liveFrame;
        expect(midFlightFrame1, isNotNull);
        expect(
          midFlightFrame1!.gradedBmpBytes,
          isNot(equals(initialGradedBytes)),
          reason:
              'Live viewfinder must develop incoming frames while capture & ShutterSnapOverlay are active',
        );
        expect(
          container.read(filmicStudioControllerProvider).simulationTimeSec,
          greaterThan(initialSimTime),
        );

        final coolCyanBytes = Uint8List.fromList(
          List<int>.generate(
            _testFrameWidth * _testFrameHeight * _rgbChannels,
            (i) => switch (i % _rgbChannels) {
              0 => _coolR,
              1 => _coolG,
              _ => _coolB,
            },
          ),
        );
        delayedDriver.pushPreviewFrame(
          CapturedRgbCameraFrame(
            width: _testFrameWidth,
            height: _testFrameHeight,
            rgbBytes: coolCyanBytes,
          ),
        );
        await tester.pump(const Duration(milliseconds: 40));

        final midFlightFrame2 = container
            .read(filmicStudioControllerProvider)
            .liveFrame;
        expect(
          midFlightFrame2!.gradedBmpBytes,
          isNot(equals(midFlightFrame1.gradedBmpBytes)),
        );

        delayedDriver.captureGate.complete();
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 400));
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll,
          hasLength(1),
        );
      },
    );

    testWidgets(
      'Dual-isolate FilmicCaptureWorker develops live preview frames concurrently while synthetic RAW burst runs, and file-backed roll persists without rewriting DNG/JPEG from memory',
      (tester) async {
        await tester.runAsync(() async {
          const bridge = FilmicBridgeService();
          final worker = FilmicCaptureWorker(
            bridge: bridge,
            forceBackgroundIsolate: true,
          );
          await worker.warmUp();

          final recipe = bridge.presetForStock(FilmStockId.vivid400).recipe;
          final liveRgb = Uint8List.fromList(
            List<int>.generate(
              _compactPreviewWidth * _compactPreviewHeight * _rgbChannels,
              (i) => (i * _workerRgbStride) & _byteMask,
            ),
          );

          var heavyCaptureDone = false;
          final heavyCaptureFuture = worker
              .captureSyntheticBurstStack(
                scene: SyntheticScenePreset.highContrastArchitecture,
                width: _burstSceneWidth,
                height: _burstSceneHeight,
                iso: _testIso,
                shutterSpeedS: _testShutterSpeedS,
                focusDistanceM: _testFocusDistanceM,
                recipe: recipe,
                stockId: FilmStockId.vivid400,
              )
              .whenComplete(() => heavyCaptureDone = true);

          final previewOut = await worker.developLiveViewfinderFrame(
            rgbBytes: liveRgb,
            width: _compactPreviewWidth,
            height: _compactPreviewHeight,
            recipe: recipe,
            stockId: FilmStockId.vivid400,
            jpegQuality: AppConstants.livePreviewGradedOnlyQuality,
            computeRangefinder: false,
            prevPeakSharpness: 0.0,
            prevSharpness: 0.0,
            dialDeltaM: 0.0,
          );
          final previewCompletedBeforeCapture = !heavyCaptureDone;
          final burstOut = await heavyCaptureFuture;

          expect(previewOut.developed.previewBmpBytes, isNotEmpty);
          expect(burstOut.developed.jpegBytes, isNotEmpty);
          expect(
            previewCompletedBeforeCapture,
            isTrue,
            reason:
                'developLiveViewfinderFrame must run on the dedicated preview isolate without waiting on capture isolate jobs',
          );

          final tempCaptureDir = Directory.systemTemp.createTempSync(
            'filmic_s35_zero_copy_',
          );
          try {
            final dngBytes = bridge.exportSyntheticDng(
              scene: SyntheticScenePreset.colorCheckerStudio,
              width: _compactPreviewWidth,
              height: _compactPreviewHeight,
              iso: _testIso,
              shutterSpeedS: _testShutterSpeedS,
              focusDistanceM: _testFocusDistanceM,
            );
            final dngFile = File('${tempCaptureDir.path}/raw_shot.dng')
              ..writeAsBytesSync(dngBytes);
            final locations = createTestStorageLocations();
            final spyBlobs = _GatedCaptureRollBlobs(
              inner: openCaptureRollBlobs(locations),
              initialReadGate: Future<void>.value(),
            )..gateReads = false;

            final fileDriver =
                DelayedHardwareCameraDriver(
                    sampleRgbFrame: CapturedRgbCameraFrame(
                      width: _compactPreviewWidth,
                      height: _compactPreviewHeight,
                      rgbBytes: liveRgb,
                    ),
                    sampleEncodedBytes: previewOut.developed.previewBmpBytes,
                  )
                  ..fileNegativeOverride = FileNegative(
                    path: dngFile.path,
                    kind: NegativeKind.dng,
                  )
                  ..captureGate.complete();

            final fileContainer = ProviderContainer(
              overrides: <Override>[
                storageOverride(locations),
                systemPhotoLibraryOverride(locations),
                captureRollStoreProvider.overrideWith(
                  (ref) => CaptureRollStore(
                    blobs: spyBlobs,
                    bridge: ref.watch(filmicBridgeServiceProvider),
                  ),
                ),
                crossPlatformCameraServiceProvider.overrideWithValue(
                  CrossPlatformCameraService(driverOverride: fileDriver),
                ),
              ],
            );
            try {
              final ctrl = fileContainer.read(
                filmicStudioControllerProvider.notifier,
              );
              await ctrl.selectFeedSourceMode(
                CameraFeedSourceMode.webOrDeviceCamera,
              );
              ctrl.selectCaptureMode(CaptureMode.singleRawDng);
              spyBlobs.writtenKeys.clear();
              await ctrl.triggerShutterCapture();
              await ctrl.waitForPendingCaptureFlushes();

              expect(
                spyBlobs.writtenKeys,
                isNot(
                  contains(
                    'FRM-0001${StorageConstants.rollKeySeparator}${StorageConstants.rollNegativeFileName}',
                  ),
                ),
              );
              expect(
                spyBlobs.writtenKeys,
                isNot(
                  contains(
                    'FRM-0001${StorageConstants.rollKeySeparator}${StorageConstants.rollDevelopedFileName}',
                  ),
                ),
              );

              final reloaded = await CaptureRollStore(
                blobs: openCaptureRollBlobs(locations),
                bridge: bridge,
              ).load();
              expect(reloaded.damaged, isEmpty);
              expect(reloaded.frames, hasLength(1));
              expect(reloaded.frames.single.summary.hasNegative, isTrue);
              expect(
                reloaded.frames.single.summary.developedSizeBytes,
                greaterThan(0),
              );
            } finally {
              fileContainer.dispose();
            }
          } finally {
            tempCaptureDir.deleteSync(recursive: true);
          }
        });
      },
    );

    test(
      'updateGravity suppresses horizon-roll state rebuilds in Darkroom and Film Lab when captureOrientation is unchanged, while updating on 90-degree tilt',
      () async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        var rebuilds = 0;
        final sub = container.listen(
          filmicStudioControllerProvider,
          (_, _) => rebuilds += 1,
        );
        addTearDown(sub.close);

        // Seed Deg180 in Viewfinder so (x: 0.05, y: 0.98, z: 0.0) keeps captureOrientation unchanged.
        controller.updateGravity(
          const GravityVector(
            x: _zeroGravityG,
            y: _gravityMajorAxisG,
            z: _zeroGravityG,
            source: GravitySource.gravity,
          ),
        );
        expect(
          container.read(filmicStudioControllerProvider).captureOrientation,
          equals(CaptureOrientation.deg180),
        );

        for (final tab in const <WorkspaceTab>[
          WorkspaceTab.darkroom,
          WorkspaceTab.filmLab,
        ]) {
          controller.selectWorkspace(tab);
          rebuilds = 0;

          // Sub-quarter-turn roll jitter in Darkroom / Film Lab must NOT emit a state rebuild.
          controller.updateGravity(
            const GravityVector(
              x: _gravityMinorRollJitterG,
              y: _gravityMajorAxisG,
              z: _zeroGravityG,
              source: GravitySource.gravity,
            ),
          );
          expect(
            rebuilds,
            equals(0),
            reason: 'Unchanged captureOrientation must not rebuild $tab',
          );

          // A 90-degree clockwise tilt MUST update captureOrientation even off-Viewfinder.
          controller.updateGravity(
            const GravityVector(
              x: _gravityMajorAxisG,
              y: _zeroGravityG,
              z: _zeroGravityG,
              source: GravitySource.gravity,
            ),
          );
          expect(rebuilds, equals(1));
          expect(
            container.read(filmicStudioControllerProvider).captureOrientation,
            equals(CaptureOrientation.deg90),
          );

          // Restore Deg180 before testing the next off-Viewfinder tab.
          controller.updateGravity(
            const GravityVector(
              x: _zeroGravityG,
              y: _gravityMajorAxisG,
              z: _zeroGravityG,
              source: GravitySource.gravity,
            ),
          );
        }
      },
    );
  });
}

class _GatedCaptureRollBlobs implements CaptureRollBlobs {
  _GatedCaptureRollBlobs({required this.inner, required this.initialReadGate});

  final CaptureRollBlobs inner;
  final Future<void> initialReadGate;
  final List<String> writtenKeys = <String>[];
  bool gateReads = true;

  @override
  Future<Uint8List?> read(String key) async {
    if (gateReads) {
      await initialReadGate;
    }
    return inner.read(key);
  }

  @override
  Future<bool> exists(String key) => inner.exists(key);

  @override
  Future<void> write(String key, Uint8List bytes) {
    writtenKeys.add(key);
    return inner.write(key, bytes);
  }

  @override
  Future<void> move(String fromKey, String toKey) => inner.move(fromKey, toKey);

  @override
  Future<void> delete(String key) => inner.delete(key);

  @override
  String describe(String key) => inner.describe(key);

  @override
  Future<Set<String>> topLevelNames() => inner.topLevelNames();
}
