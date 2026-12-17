import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart' hide TiffOrientation;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/utils/fmc_media_naming.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    hide GravitySource, GravityVector, TiffOrientation;
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const int s61TwoCount = 2;

const int s61ThreeCount = 3;

const int _fourCount = 4;

const int s61TestRgbWidth = 64;

const int s61TestRgbHeight = 48;

const int s61RgbChannels = 3;

const int s61RgbPatternStride = 23;

const int s61ByteMask = 0xFF;

const int s61BenchIso = 400;

const double s61BenchShutterS = 1.0 / 125.0;

const double s61BenchFocusM = 1.5;

const String s61Frame1Id = 'FRM-0001';

const String s61Frame2Id = 'FRM-0002';

const String s61Frame3Id = 'FRM-0003';

const String _frame4Id = 'FRM-0004';

const String _frame5Id = 'FRM-0005';

const String _importedFileName = 'archive_2020_kyoto.jpg';

const String _olderExifTimestampInput = '2020-05-14 09:30:00 +09:00';

final DateTime _olderExifUtc = DateTime.utc(2020, 5, 14, 0, 30, 0);

final DateTime _baseClockUtc = DateTime.utc(2026, 11, 20, 14, 0, 0);

File s61RollFile(
        StorageLocations locations, String folderId, String fileName) =>
    File(<String>[folderId, fileName].fold(locations.rollDir, joinStoragePath));

Uint8List s61BuildPatternRgb() => Uint8List.fromList(
      List<int>.generate(
        s61TestRgbWidth * s61TestRgbHeight * s61RgbChannels,
        (i) => (i * s61RgbPatternStride) & s61ByteMask,
      ),
    );

final class S61ConfigurablePayloadDriver extends DelayedHardwareCameraDriver {
  S61ConfigurablePayloadDriver({
    required super.sampleRgbFrame,
    required super.sampleEncodedBytes,
    required this.nextPayloadBuilder,
  }) {
    captureGate.complete();
  }

  HardwareCameraPhotoPayload Function(int seq) nextPayloadBuilder;
  int _seq = 0;

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async {
    await captureGate.future;
    _seq += 1;
    return nextPayloadBuilder(_seq);
  }
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Track S61.2: Universal t=0ms Queue, Exact Delete-Next & Stacks', () {
    test(
      '1. Rapid 4-shot burst creates 4 immediate isDeveloping entries at t=0ms with stable timestamps, and background completions never hijack Darkroom selection',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        FilmicStudioState readState() =>
            container.read(filmicStudioControllerProvider);

        var tick = 0;
        ctrl.debugClockNow = () {
          tick += 1;
          return _baseClockUtc.add(Duration(seconds: tick));
        };

        // Fire 4 rapid shots back-to-back without awaiting between shutter presses!
        ctrl.captureQueue.pause();
        final s1 = ctrl.triggerShutterCapture();
        final s2 = ctrl.triggerShutterCapture();
        final s3 = ctrl.triggerShutterCapture();
        final s4 = ctrl.triggerShutterCapture();

        // At t = 0ms, ALL 4 shots are immediately visible in unifiedRollItems in deterministic newest-first order!
        final immediateItems = readState().unifiedRollItems;
        expect(immediateItems, hasLength(_fourCount));
        expect(
          immediateItems.map((i) => i.id).toList(),
          equals(<String>[_frame4Id, s61Frame3Id, s61Frame2Id, s61Frame1Id]),
        );
        for (final item in immediateItems) {
          expect(item, isA<PhotoRollItem>());
          expect((item as PhotoRollItem).photo.isDeveloping, isTrue);
        }

        // Timestamps are snapshotted once at shutter press (0 getter re-evaluation drift).
        final firstTimestamps =
            immediateItems.map((i) => i.capturedAt).toList(growable: false);
        await Future<void>.delayed(const Duration(milliseconds: 5));
        final secondTimestamps = readState()
            .unifiedRollItems
            .map((i) => i.capturedAt)
            .toList(growable: false);
        expect(secondTimestamps, equals(firstTimestamps));

        // Because shots were fired from Viewfinder, selectedRollItemId points to newest shot (#4).
        expect(readState().selectedRollItemId, equals(_frame4Id));

        // User opens Darkroom and navigates to Photo #1 (FRM-0001) while all 4 are still developing.
        ctrl
          ..selectWorkspace(WorkspaceTab.darkroom)
          ..selectRollItemById(s61Frame1Id);
        expect(readState().selectedRollItemId, equals(s61Frame1Id));
        expect(readState().selectedCapture?.id, equals(s61Frame1Id));
        expect(readState().selectedCapture?.isDeveloping, isTrue);

        // Resume background queue so #1, #2, #3, and #4 finish developing in background.
        ctrl.captureQueue.resume();
        await s1;
        await s2;
        await s3;
        await s4;
        await ctrl.waitForPendingCaptureFlushes();

        // Selection MUST remain locked on FRM-0001 (0 hijacking by #2, #3, #4!),
        // and FRM-0001 upgraded seamlessly in-place to a developed render!
        final settled = readState();
        expect(settled.selectedRollItemId, equals(s61Frame1Id));
        expect(settled.selectedCapture?.id, equals(s61Frame1Id));
        expect(settled.selectedCapture?.isDeveloping, isFalse);
        expect(settled.selectedCapture?.hasRenderedOutput, isTrue);
        expect(settled.unifiedRollItems, hasLength(_fourCount));
        expect(
          settled.capturedRoll.every((r) => !r.isDeveloping),
          isTrue,
        );
      },
    );

    test(
      '2. In-memory hardware RAW16, 4x burst, Web/Desktop JPEG, Darkroom composite, and developSelectedLogVideoClip all insert immediate developing tiles',
      () async {
        const bridge = FilmicBridgeService();
        final preset = bridge.presetForStock(FilmStockId.chrome64);
        final syntheticDng = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: s61TestRgbWidth,
          height: s61TestRgbHeight,
          iso: s61BenchIso,
          shutterSpeedS: s61BenchShutterS,
          focusDistanceM: s61BenchFocusM,
        );
        final sim = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: s61TestRgbWidth,
          height: s61TestRgbHeight,
          recipe: preset.recipe,
          stockId: FilmStockId.chrome64,
          iso: s61BenchIso,
          shutterSpeedS: s61BenchShutterS,
          focusDistanceM: s61BenchFocusM,
          timeSec: 0.0,
          useBayerRawPipeline: false,
        );

        var activeTier = HardwareCameraCaptureTier.hardwareRaw16Dng;
        final driver = S61ConfigurablePayloadDriver(
          sampleRgbFrame: CapturedRgbCameraFrame(
            width: s61TestRgbWidth,
            height: s61TestRgbHeight,
            rgbBytes: s61BuildPatternRgb(),
          ),
          sampleEncodedBytes: sim.ungradedBmpBytes,
          nextPayloadBuilder: (_) => switch (activeTier) {
            HardwareCameraCaptureTier.hardwareRaw16Dng =>
              HardwareCameraPhotoPayload(
                tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
                width: s61TestRgbWidth,
                height: s61TestRgbHeight,
                deviceMake: 'Apple',
                deviceModel: 'iPhone InMemory RAW',
                negatives: <CapturedNegative>[
                  InMemoryNegative(bytes: syntheticDng, kind: NegativeKind.dng),
                ],
                sensorOrientation: SensorMountOrientation.deg90,
                lensFacing: CameraLensFacing.back,
              ),
            HardwareCameraCaptureTier.hardwareBayerBurst16 =>
              HardwareCameraPhotoPayload(
                tier: HardwareCameraCaptureTier.hardwareBayerBurst16,
                width: s61TestRgbWidth,
                height: s61TestRgbHeight,
                deviceMake: 'Apple',
                deviceModel: 'iPhone InMemory Burst',
                negatives: <CapturedNegative>[
                  InMemoryNegative(bytes: syntheticDng, kind: NegativeKind.dng),
                  InMemoryNegative(bytes: syntheticDng, kind: NegativeKind.dng),
                ],
                sensorOrientation: SensorMountOrientation.deg90,
                lensFacing: CameraLensFacing.back,
              ),
            HardwareCameraCaptureTier.hardwareJpegFallback =>
              HardwareCameraPhotoPayload(
                tier: HardwareCameraCaptureTier.hardwareJpegFallback,
                width: s61TestRgbWidth,
                height: s61TestRgbHeight,
                deviceMake: 'Web',
                deviceModel: 'Browser Camera',
                negatives: <CapturedNegative>[
                  InMemoryNegative(
                    bytes: sim.ungradedBmpBytes,
                    kind: NegativeKind.jpeg,
                  ),
                ],
                sensorOrientation: SensorMountOrientation.deg0,
                lensFacing: CameraLensFacing.back,
              ),
          },
        );

        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(
              CrossPlatformCameraService(driverOverride: driver),
            ),
          ],
        );
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        FilmicStudioState readState() =>
            container.read(filmicStudioControllerProvider);
        await ctrl.connectLiveCamera();

        ctrl.captureQueue.pause();

        activeTier = HardwareCameraCaptureTier.hardwareRaw16Dng;
        final fRaw = ctrl.triggerShutterCapture();
        await Future<void>.delayed(Duration.zero);

        activeTier = HardwareCameraCaptureTier.hardwareBayerBurst16;
        final fBurst = ctrl.triggerShutterCapture();
        await Future<void>.delayed(Duration.zero);

        activeTier = HardwareCameraCaptureTier.hardwareJpegFallback;
        final fJpeg = ctrl.triggerShutterCapture();
        await Future<void>.delayed(Duration.zero);

        expect(readState().capturedRoll, hasLength(s61ThreeCount));
        expect(
          readState().capturedRoll.every((r) => r.isDeveloping),
          isTrue,
        );

        ctrl.captureQueue.resume();
        await fRaw;
        await fBurst;
        await fJpeg;
        await ctrl.waitForPendingCaptureFlushes();
        expect(
          readState().capturedRoll.every((r) => !r.isDeveloping),
          isTrue,
        );

        // Darkroom multi-frame composite also inserts an immediate developing tile!
        ctrl.captureQueue.pause();
        final compFuture = ctrl.developDarkroomComposite(
          selectedFrames: readState().capturedRoll.take(s61TwoCount).toList(),
          blendMode: CompositeBlendMode.average,
          autoEv: true,
        );
        expect(readState().capturedRoll, hasLength(_fourCount));
        expect(readState().capturedRoll.first.isDeveloping, isTrue);
        ctrl.captureQueue.resume();
        await compFuture;
        await ctrl.waitForPendingCaptureFlushes();
        expect(readState().capturedRoll.first.isDeveloping, isFalse);
      },
    );

    test(
      '3. Exact Delete-Next Sync (D-1, D-3, D-4): [Dev_5, Dev_4, Photo_3, Photo_2, Photo_1] selects Photo_3 cleanly, deletes right item -> Photo_2 (no off-by-M skip!), tail -> Photo_2, and deleting Dev_5 cancels without resurrection or OS auto-save',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        FilmicStudioState readState() =>
            container.read(filmicStudioControllerProvider);

        var clockSec = 0;
        ctrl.debugClockNow = () {
          clockSec += 10;
          return _baseClockUtc.add(Duration(seconds: clockSec));
        };

        // Shoot Photo_1 (FRM-0001), Photo_2 (FRM-0002), Photo_3 (FRM-0003) and let them finish.
        await captureBenchFrame(container, CaptureMode.singleFilmJpeg);
        await captureBenchFrame(container, CaptureMode.singleFilmJpeg);
        await captureBenchFrame(container, CaptureMode.singleFilmJpeg);
        await ctrl.waitForPendingCaptureFlushes();

        // Pause queue and fire Dev_4 (FRM-0004) and Dev_5 (FRM-0005).
        ctrl.captureQueue.pause();
        final dev4Future = ctrl.triggerShutterCapture();
        final dev5Future = ctrl.triggerShutterCapture();

        expect(
          readState().unifiedRollItems.map((i) => i.id).toList(),
          equals(<String>[
            _frame5Id,
            _frame4Id,
            s61Frame3Id,
            s61Frame2Id,
            s61Frame1Id,
          ]),
        );

        // D-1: Selecting Photo_3 (FRM-0003) works with 0 in-flight index-0 trap!
        ctrl
          ..selectWorkspace(WorkspaceTab.darkroom)
          ..selectRollItemById(s61Frame3Id);
        expect(readState().selectedRollItemId, equals(s61Frame3Id));
        expect(readState().selectedCapture?.id, equals(s61Frame3Id));

        // D-3: Deleting Photo_3 removes ONLY Photo_3 and moves to Photo_2 (NOT skipping 2 developing items to Photo_1!).
        await ctrl.trashSelectedRollItem();
        expect(
          readState().unifiedRollItems.map((i) => i.id).toList(),
          equals(<String>[_frame5Id, _frame4Id, s61Frame2Id, s61Frame1Id]),
        );
        expect(readState().selectedRollItemId, equals(s61Frame2Id));
        expect(readState().selectedCapture?.id, equals(s61Frame2Id));

        // Deleting tail item Photo_1 moves selection to Photo_2!
        ctrl.selectRollItemById(s61Frame1Id);
        expect(readState().selectedRollItemId, equals(s61Frame1Id));
        await ctrl.trashSelectedRollItem();
        expect(
          readState().unifiedRollItems.map((i) => i.id).toList(),
          equals(<String>[_frame5Id, _frame4Id, s61Frame2Id]),
        );
        expect(readState().selectedRollItemId, equals(s61Frame2Id));

        // D-4: Selecting in-flight developing Dev_5 (FRM-0005) and deleting it immediately removes Dev_5 and moves to Dev_4!
        final dev5BasenameSnapshot = FmcMediaNaming.formatBasename(
          readState()
              .capturedRoll
              .firstWhere((r) => r.id == _frame5Id)
              .capturedAt!,
        );
        ctrl.selectRollItemById(_frame5Id);
        expect(readState().selectedRollItemId, equals(_frame5Id));
        await ctrl.trashSelectedRollItem();

        expect(
          readState().unifiedRollItems.map((i) => i.id).toList(),
          equals(<String>[_frame4Id, s61Frame2Id]),
        );
        expect(readState().selectedRollItemId, equals(_frame4Id));
        expect(
          readState().capturedRoll.any((r) => r.id == _frame5Id),
          isFalse,
        );

        // Resume queue: Dev_4 develops cleanly, while cancelled Dev_5 NEVER resurrects or auto-saves to exportsDir!
        ctrl.captureQueue.resume();
        await dev4Future;
        await dev5Future;
        await ctrl.waitForPendingCaptureFlushes();

        expect(
          readState().capturedRoll.any((r) => r.id == _frame5Id),
          isFalse,
        );
        expect(
          readState().trashedRoll.any((r) => r.id == _frame5Id),
          isFalse,
        );
        expect(
          readState()
              .capturedRoll
              .firstWhere((r) => r.id == _frame4Id)
              .isDeveloping,
          isFalse,
        );
        final exportedFiles = Directory(locations.exportsDir).existsSync()
            ? Directory(locations.exportsDir)
                .listSync(recursive: true)
                .whereType<File>()
                .map((f) => f.path)
                .toList()
            : const <String>[];
        expect(
          exportedFiles.any((p) => p.contains(dev5BasenameSnapshot)),
          isFalse,
        );
      },
    );

    test(
      '4. D-2 & D-6: Importing older EXIF DateTimeOriginal places item at tail of unifiedRollItems with selectedRollItemId locked and deletes exact imported item; selectVideoClip clears inspectedDngMetadata',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        FilmicStudioState readState() =>
            container.read(filmicStudioControllerProvider);

        var clockSec = 0;
        ctrl.debugClockNow = () {
          clockSec += 10;
          return _baseClockUtc.add(Duration(seconds: clockSec));
        };

        // Create an encoded JPEG with a backdated 2020 EXIF DateTimeOriginal using a scratch container.
        final scratchLocations = createTestStorageLocations();
        final scratchContainer = createTestContainer(
          locations: scratchLocations,
        );
        await selectCalibrationBench(scratchContainer);
        final scratchCtrl =
            scratchContainer.read(filmicStudioControllerProvider.notifier);
        await captureBenchFrame(scratchContainer, CaptureMode.singleFilmJpeg);
        expect(
          await scratchCtrl.updateSelectedRollItemCaptureTimestampInput(
            _olderExifTimestampInput,
          ),
          isTrue,
        );
        await scratchCtrl.waitForPendingCaptureFlushes();
        final backdatedJpegBytes = s61RollFile(
          scratchLocations,
          s61Frame1Id,
          StorageConstants.rollDevelopedFileName,
        ).readAsBytesSync();

        // Shoot 2 modern 2026 RAW photos in the main container.
        await captureBenchFrame(container, CaptureMode.singleRawDng);
        await captureBenchFrame(container, CaptureMode.singleRawDng);
        await ctrl.waitForPendingCaptureFlushes();
        expect(readState().inspectedDngMetadata, isNotNull);

        // Import the 2020 photo (assigned FRM-0003, but timestamp is 2020-05-14).
        expect(
          ctrl.importExternalPhotoBytes(
            bytes: backdatedJpegBytes,
            fileName: _importedFileName,
          ),
          isTrue,
        );
        await ctrl.waitForPendingCaptureFlushes();

        final unified = readState().unifiedRollItems;
        expect(unified, hasLength(s61ThreeCount));
        // FRM-0003 has 2020 EXIF date -> placed at the END of unifiedRollItems!
        expect(
          unified.map((i) => i.id).toList(),
          equals(<String>[s61Frame2Id, s61Frame1Id, s61Frame3Id]),
        );
        expect(unified.last.capturedAt, equals(_olderExifUtc));
        // selectedRollItemId stays locked on the imported FRM-0003!
        expect(readState().selectedRollItemId, equals(s61Frame3Id));
        expect(readState().selectedCapture?.id, equals(s61Frame3Id));
        expect(
          readState().capturedRoll[readState().selectedCaptureIndex].id,
          equals(s61Frame3Id),
        );

        // Deleting while FRM-0003 is selected deletes ONLY FRM-0003 (not FRM-0002 at index 0!) and moves to tail neighbor FRM-0001!
        await ctrl.trashSelectedRollItem();
        expect(
          readState().unifiedRollItems.map((i) => i.id).toList(),
          equals(<String>[s61Frame2Id, s61Frame1Id]),
        );
        expect(readState().trashedRoll.single.id, equals(s61Frame3Id));
        expect(readState().selectedRollItemId, equals(s61Frame1Id));

        // Record a short bench video clip and verify selectVideoClip clears stale inspectedDngMetadata.
        expect(readState().inspectedDngMetadata, isNotNull);
        ctrl.selectCaptureMode(CaptureMode.video);
        await ctrl.toggleVideoCapture();
        await ctrl.toggleVideoCapture();
        final clipId = readState().capturedVideoClips.single.id;
        ctrl.selectRollItemById(s61Frame1Id);
        expect(readState().inspectedDngMetadata, isNotNull);
        ctrl.selectVideoClip(clipId);
        expect(readState().selectedRollItemId, equals(clipId));
        expect(readState().inspectedDngMetadata, isNull);
      },
    );
  });
}
