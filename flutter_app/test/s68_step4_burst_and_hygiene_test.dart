import 'dart:async';
import 'dart:io';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/storage_locations_io.dart'
    show joinStoragePath;
import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

final class _GateableBurstCameraService extends CrossPlatformCameraService {
  final StreamController<CapturedRgbCameraFrame> previewFramesController =
      StreamController<CapturedRgbCameraFrame>.broadcast();

  bool streaming = true;
  String activeCameraId = 'cam_main';
  HardwareCameraPhotoPayload? nextStillPayload;
  Completer<HardwareCameraPhotoPayload?>? stillCaptureGate;

  @override
  HardwareCameraCapabilities get capabilities => HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: true,
    cameraId: activeCameraId,
    activePhysicalCameraId: activeCameraId,
    deviceMake: 'Generic',
    deviceModel: 'BurstTestRig',
    cfaPattern: 'RGGB',
    sensorWidth: 64,
    sensorHeight: 48,
    lensFacing: CameraLensFacing.back,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: RawResolutionMode.maximumResolution,
  );

  @override
  bool get isLiveCameraStreaming => streaming;

  @override
  LiveStreamState get liveStreamState => LiveStreamState(
    started: streaming,
    previewRenderMode: PreviewRenderMode.engineFrameStream,
  );

  @override
  Stream<CapturedRgbCameraFrame> get previewFrames =>
      previewFramesController.stream;

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => capabilities;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => streaming;

  @override
  Future<bool> setZoomFactor(double zoomFactor) async => true;

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async {
    final gate = stillCaptureGate;
    if (gate != null) {
      return gate.future;
    }
    return nextStillPayload;
  }

  @override
  void dispose() {
    unawaited(previewFramesController.close());
    super.dispose();
  }
}

List<File> _stageTempDngBatch(
  String capturesCacheDir,
  String prefix,
  int count, {
  Uint8List? validDngBytes,
}) => <File>[
  for (var i = 0; i < count; i++)
    File(joinStoragePath(capturesCacheDir, '${prefix}_$i.dng'))
      ..createSync(recursive: true)
      ..writeAsBytesSync(validDngBytes ?? <int>[0x49, 0x49, 0x2A, 0x00, i]),
];

void main() {
  const bridge = FilmicBridgeService();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
    installDefaultMockCameraChannel();
  });

  group('6. [P1] Multi-file burst/HDR/multi-exposure temp path tracking', () {
    test(
      'protects additionalInputPaths during clearTemporaryAndExportCaches and deletes them on queue cancel',
      () async {
        final locations = createTestStorageLocations();
        final mockCam = _GateableBurstCameraService();
        final container = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
          ],
        );
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await ctrl.connectLiveCamera();

        final supportDir = Directory(locations.rollDir).parent.path;
        final capturesCacheDir = joinStoragePath(
          supportDir,
          StorageConstants.capturesCacheSubdir,
        );
        final burstFiles = _stageTempDngBatch(capturesCacheDir, 'burst', 4);
        final orphanFile = File(
          joinStoragePath(capturesCacheDir, 'stale_orphan.dng'),
        )..writeAsBytesSync(<int>[1, 2, 3, 4]);

        mockCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareBayerBurst16,
          negatives: <CapturedNegative>[
            for (final f in burstFiles)
              FileNegative(path: f.path, kind: NegativeKind.dng),
          ],
          width: 64,
          height: 48,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: 'Generic',
          deviceModel: 'BurstRig',
          cameraId: 'cam_main',
        );

        ctrl.captureQueue.pause();
        ctrl.selectCaptureMode(CaptureMode.burstStack4x);
        final captureFuture = unawaitedLogged(ctrl.triggerShutterCapture());
        await Future<void>.delayed(const Duration(milliseconds: 20));

        // S92.8: burst inputs are atomically promoted out of purgeable
        // `cache/captures/` into durable `roll/pending_captures/<jobId>/`.
        for (final f in burstFiles) {
          expect(f.existsSync(), isFalse);
        }
        final protectedPaths = ctrl.captureQueue.activeAndQueuedPaths;
        final durableInputs = protectedPaths
            .where(
              (p) =>
                  p.contains(StorageConstants.pendingCapturesSubdir) &&
                  p.contains(StorageConstants.pendingCaptureInputPrefix),
            )
            .toList(growable: false);
        expect(durableInputs, hasLength(4));
        for (final durablePath in durableInputs) {
          expect(File(durablePath).existsSync(), isTrue);
        }

        await ctrl.clearTemporaryAndExportCaches();
        expect(orphanFile.existsSync(), isFalse);
        for (final durablePath in durableInputs) {
          expect(File(durablePath).existsSync(), isTrue);
        }

        final queuedId = container
            .read(filmicStudioControllerProvider)
            .capturedRoll
            .first
            .id;
        await ctrl.trashPhotoById(queuedId);
        ctrl.captureQueue.resume();
        await captureFuture;

        for (final durablePath in durableInputs) {
          expect(File(durablePath).existsSync(), isFalse);
        }
        expect(
          File(
            joinStoragePath(
              locations.rollDir,
              StorageConstants.pendingCapturesIndexFileName,
            ),
          ).existsSync(),
          isFalse,
        );
      },
    );

    test(
      'deletes staged temp DNGs on pre-cancel, pre-enqueue early-error, and session-dispose',
      () async {
        // --- Case A: pre-cancel while hardware captureStillPhoto is in-flight ---
        final preCancelLocs = createTestStorageLocations();
        final preCancelCam = _GateableBurstCameraService();
        final stillGate = Completer<HardwareCameraPhotoPayload?>();
        preCancelCam.stillCaptureGate = stillGate;

        final preCancelContainer = createTestContainer(
          locations: preCancelLocs,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(preCancelCam),
          ],
        );
        final preCancelCtrl = preCancelContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        await preCancelCtrl.connectLiveCamera();
        preCancelCtrl.selectCaptureMode(CaptureMode.burstStack4x);

        final preCancelCacheDir = joinStoragePath(
          Directory(preCancelLocs.rollDir).parent.path,
          StorageConstants.capturesCacheSubdir,
        );
        final preCancelFiles = _stageTempDngBatch(
          preCancelCacheDir,
          'burst_precancel',
          4,
        );

        final preCancelFuture = unawaitedLogged(
          preCancelCtrl.triggerShutterCapture(),
        );
        await Future<void>.delayed(Duration.zero);

        final inFlightId = preCancelContainer
            .read(filmicStudioControllerProvider)
            .inFlightCaptureFrameId;
        expect(inFlightId, isNotNull);
        await preCancelCtrl.trashPhotoById(inFlightId!);

        stillGate.complete(
          HardwareCameraPhotoPayload(
            tier: HardwareCameraCaptureTier.hardwareBayerBurst16,
            negatives: <CapturedNegative>[
              for (final f in preCancelFiles)
                FileNegative(path: f.path, kind: NegativeKind.dng),
            ],
            width: 64,
            height: 48,
            sensorOrientation: SensorMountOrientation.deg90,
            lensFacing: CameraLensFacing.back,
            deviceMake: 'Generic',
            deviceModel: 'BurstRig',
            cameraId: 'cam_main',
          ),
        );
        await preCancelFuture;

        for (final f in preCancelFiles) {
          expect(f.existsSync(), isFalse, reason: 'pre-cancel: ${f.path}');
        }
        expect(
          preCancelContainer.read(filmicStudioControllerProvider).capturedRoll,
          isEmpty,
        );

        // --- Case B: pre-enqueue early-error (burst + multi-exposure Pass 2) ---
        preCancelCam.stillCaptureGate = null;
        final earlyBurstFiles = _stageTempDngBatch(
          preCancelCacheDir,
          'burst_early_err',
          2,
        );
        preCancelCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareBayerBurst16,
          negatives: <CapturedNegative>[
            for (final f in earlyBurstFiles)
              FileNegative(path: f.path, kind: NegativeKind.dng),
            InMemoryNegative(
              bytes: Uint8List.fromList(<int>[1, 2, 3, 4]),
              kind: NegativeKind.dng,
            ),
          ],
          width: 64,
          height: 48,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: 'Generic',
          deviceModel: 'BurstRig',
          cameraId: 'cam_main',
        );
        await preCancelCtrl.triggerShutterCapture();
        expect(
          preCancelContainer.read(filmicStudioControllerProvider).captureStatus,
          isA<CaptureStatusFailed>(),
        );
        for (final f in earlyBurstFiles) {
          expect(f.existsSync(), isFalse, reason: 'early-error: ${f.path}');
        }

        // Multi-exposure Pass 1 (valid DNG) -> Pass 2 early-error cleans Pass 1 + Pass 2 DNGs
        final syntheticDngBytes = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.values.first,
          width: 64,
          height: 48,
          iso: 100,
          shutterSpeedS: 1.0 / 125.0,
          focusDistanceM: 2.0,
        );
        final pass1File = _stageTempDngBatch(
          preCancelCacheDir,
          'multiexp_pass1',
          1,
          validDngBytes: syntheticDngBytes,
        ).single;
        preCancelCtrl.selectCaptureMode(CaptureMode.multiExposure2x);
        preCancelCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          negatives: <CapturedNegative>[
            FileNegative(path: pass1File.path, kind: NegativeKind.dng),
          ],
          width: 64,
          height: 48,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: 'Generic',
          deviceModel: 'BurstRig',
          cameraId: 'cam_main',
        );
        await preCancelCtrl.triggerShutterCapture();
        expect(
          preCancelContainer
              .read(filmicStudioControllerProvider)
              .multiExposureSession
              .latentFrames,
          hasLength(1),
        );
        expect(pass1File.existsSync(), isTrue);

        final pass2ErrFiles = _stageTempDngBatch(
          preCancelCacheDir,
          'multiexp_pass2_err',
          2,
        );
        preCancelCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          negatives: <CapturedNegative>[
            for (final f in pass2ErrFiles)
              FileNegative(path: f.path, kind: NegativeKind.dng),
          ],
          width: 64,
          height: 48,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: 'Generic',
          deviceModel: 'BurstRig',
          cameraId: 'cam_main',
        );
        await preCancelCtrl.triggerShutterCapture();
        expect(pass1File.existsSync(), isFalse, reason: 'pass1 latent cleaned');
        for (final f in pass2ErrFiles) {
          expect(f.existsSync(), isFalse, reason: 'pass2 early-error cleaned');
        }
        expect(
          preCancelContainer
              .read(filmicStudioControllerProvider)
              .multiExposureSession
              .latentFrames,
          isEmpty,
        );

        // --- Case C: session-dispose preserves durable pending burst & recovers on reopen (S92.8) ---
        final disposeLocs = createTestStorageLocations();
        final disposeCam = _GateableBurstCameraService();
        final disposeContainer = ProviderContainer(
          overrides: <Override>[
            ...testStorageOverrides(disposeLocs),
            crossPlatformCameraServiceProvider.overrideWithValue(disposeCam),
          ],
        );
        final disposeCtrl = disposeContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        await disposeCtrl.connectLiveCamera();

        final disposeCacheDir = joinStoragePath(
          Directory(disposeLocs.rollDir).parent.path,
          StorageConstants.capturesCacheSubdir,
        );
        final disposeFiles = _stageTempDngBatch(
          disposeCacheDir,
          'burst_session_dispose',
          4,
          validDngBytes: syntheticDngBytes,
        );
        disposeCam.nextStillPayload = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareBayerBurst16,
          negatives: <CapturedNegative>[
            for (final f in disposeFiles)
              FileNegative(path: f.path, kind: NegativeKind.dng),
          ],
          width: 64,
          height: 48,
          sensorOrientation: SensorMountOrientation.deg90,
          lensFacing: CameraLensFacing.back,
          deviceMake: 'Generic',
          deviceModel: 'BurstRig',
          cameraId: 'cam_main',
        );

        disposeCtrl.captureQueue.pause();
        disposeCtrl.selectCaptureMode(CaptureMode.burstStack4x);
        final disposedShotFuture = unawaitedLogged(
          disposeCtrl.triggerShutterCapture(),
        );
        await Future<void>.delayed(const Duration(milliseconds: 20));
        for (final f in disposeFiles) {
          expect(f.existsSync(), isFalse);
        }
        final durableBurstInputs = disposeCtrl.captureQueue.activeAndQueuedPaths
            .where(
              (p) =>
                  p.contains(StorageConstants.pendingCapturesSubdir) &&
                  p.contains(StorageConstants.pendingCaptureInputPrefix),
            )
            .toList(growable: false);
        expect(durableBurstInputs, hasLength(4));

        disposeContainer.dispose();
        await disposedShotFuture;
        await Future<void>.delayed(Duration.zero);

        // Journal & durable pending inputs survive session disposal (never dropped!).
        final journalIndexFile = File(
          joinStoragePath(
            disposeLocs.rollDir,
            StorageConstants.pendingCapturesIndexFileName,
          ),
        );
        expect(journalIndexFile.existsSync(), isTrue);
        for (final durablePath in durableBurstInputs) {
          expect(File(durablePath).existsSync(), isTrue);
        }

        // Reopening on the same storage automatically finishes & persists the 4x burst.
        final reopenedContainer = createTestContainer(locations: disposeLocs);
        final reopenedCtrl = reopenedContainer.read(
          filmicStudioControllerProvider.notifier,
        );
        await reopenedCtrl.waitForPendingCaptureFlushes();
        final recoveredRoll = reopenedContainer
            .read(filmicStudioControllerProvider)
            .capturedRoll;
        expect(recoveredRoll, hasLength(1));
        expect(recoveredRoll.single.isDeveloping, isFalse);
        expect(recoveredRoll.single.developed.hasNegative, isTrue);
        expect(journalIndexFile.existsSync(), isFalse);
      },
    );
  });

  group(
    '7. [P2] Self-timer disposed-notifier safety & fresh post-countdown state',
    () {
      testWidgets(
        'disposing controller mid self-timer countdown never throws StateError',
        (tester) async {
          final locations = createTestStorageLocations();
          final container = ProviderContainer(
            overrides: <Override>[...testStorageOverrides(locations)],
          );
          final ctrl = container.read(filmicStudioControllerProvider.notifier)
            ..debugRunSelfTimerInTests = true;
          await ctrl.selectFeedSourceMode(
            CameraFeedSourceMode.calibrationBench,
          );

          ctrl.cycleSelfTimer();
          expect(
            container.read(filmicStudioControllerProvider).selfTimer,
            equals(SelfTimerDuration.sec3),
          );
          Object? caughtError;
          unawaited(
            ctrl.triggerShutterCapture().catchError((Object err) {
              caughtError = err;
            }),
          );
          await tester.pump(const Duration(seconds: 1));
          expect(
            container.read(filmicStudioControllerProvider).captureStatus,
            isA<CaptureStatusInProgress>(),
          );

          container.dispose();
          await tester.pump(const Duration(seconds: 5));
          expect(caughtError, isNull);
          expect(tester.takeException(), isNull);
        },
      );

      testWidgets(
        'self-timer re-reads fresh post-countdown state and aborts cleanly if !canReleaseShutter',
        (tester) async {
          final locations = createTestStorageLocations();
          final mockCam = _GateableBurstCameraService();
          final container = ProviderContainer(
            overrides: <Override>[
              ...testStorageOverrides(locations),
              crossPlatformCameraServiceProvider.overrideWithValue(mockCam),
            ],
          );
          addTearDown(container.dispose);

          final ctrl = container.read(filmicStudioControllerProvider.notifier)
            ..debugRunSelfTimerInTests = true;
          await ctrl.selectFeedSourceMode(
            CameraFeedSourceMode.calibrationBench,
          );

          ctrl.selectFilmStock(FilmStockId.chrome64);
          ctrl.cycleSelfTimer();
          final benchShotFuture = ctrl.triggerShutterCapture();
          await tester.pump(const Duration(seconds: 1));

          ctrl.selectFilmStock(FilmStockId.classicBw);
          await tester.pump(const Duration(seconds: 3));
          await benchShotFuture;

          final captured = container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .first;
          expect(captured.stockPreset.id, equals(FilmStockId.classicBw));

          await ctrl.connectLiveCamera();
          final countBeforeAbort = container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .length;

          final abortedFuture = ctrl.triggerShutterCapture();
          await tester.pump(const Duration(seconds: 1));
          mockCam.streaming = false;
          await ctrl.connectLiveCamera();
          await tester.pump(const Duration(seconds: 3));
          await abortedFuture;

          final postAbort = container.read(filmicStudioControllerProvider);
          expect(postAbort.capturedRoll.length, equals(countBeforeAbort));
          expect(postAbort.inFlightCaptureFrameId, isNull);
          expect(postAbort.captureStatus, isA<CaptureStatusIdle>());
        },
      );
    },
  );

  group('8. [P2] Brand-free UI enums & app icon tooling scripts', () {
    test(
      'UI optical enums and all tool/app_icons/*.py & assets/icons/*.svg contain zero brand strings',
      () {
        expect(
          CrossProcessMode.colorChrome.description,
          startsWith('Sub-surface Beer-Lambert'),
        );
        expect(
          CrossProcessMode.lumaSkinPro.label,
          equals('Portrait Luma & Skin Uniformity'),
        );
        expect(CrossProcessMode.lumaSkinPro.shortLabel, equals('Portrait'));
        expect(CrossProcessMode.lumaSkinPro.tag, equals('LUMA-PRO'));
        expect(
          CrossProcessMode.lumaSkinPro.description,
          equals(
            'Studio luma-preserving contrast curve with portrait skin-tone hue and saturation uniformity.',
          ),
        );
        for (final mode in CrossProcessMode.values) {
          final combined =
              '${mode.label} ${mode.shortLabel} ${mode.tag} ${mode.description}';
          expect(combined.toLowerCase(), isNot(contains('capture one')));
          expect(combined, isNot(contains('C1')));
        }

        expect(
          FramingAspectRatio.ratio3x2.description,
          equals('Classic 36x24mm 135 full-frame still film ratio.'),
        );
        for (final ratio in FramingAspectRatio.values) {
          expect(ratio.description.toLowerCase(), isNot(contains('leica')));
        }

        final pyFiles = Directory('tool/app_icons')
            .listSync()
            .whereType<File>()
            .where((f) => f.path.endsWith('.py'))
            .toList(growable: false);
        final svgFiles = Directory('assets/icons')
            .listSync()
            .whereType<File>()
            .where((f) => f.path.endsWith('.svg'))
            .toList(growable: false);
        expect(pyFiles, isNotEmpty);
        expect(svgFiles, isNotEmpty);

        for (final file in <File>[...pyFiles, ...svgFiles]) {
          final content = file.readAsStringSync().toLowerCase();
          expect(content, isNot(contains('kodak')), reason: file.path);
          expect(content, isNot(contains('tri-x')), reason: file.path);
          expect(content, isNot(contains('tri_x')), reason: file.path);
          expect(content, isNot(contains('leica')), reason: file.path);
          expect(content, isNot(contains('capture one')), reason: file.path);
        }
      },
    );
  });
}

Future<void> unawaitedLogged(Future<void> future) =>
    future.catchError((Object err) {
      debugPrint('s68_step4_burst_and_hygiene_test: observed error: $err');
    });
