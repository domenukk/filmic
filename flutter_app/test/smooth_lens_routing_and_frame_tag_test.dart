import 'dart:async';
import 'dart:typed_data';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/filmic_capture_worker.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const List<PhysicalCamera> flagshipThreeCameras = <PhysicalCamera>[
  // ~13.6 mm equivalent ultrawide
  PhysicalCamera(
    cameraId: 'cam_uw',
    focalLengthMm: 2.2,
    sensorWidthMm: 5.6,
    sensorHeightMm: 4.2,
    pixelWidth: 4000,
    pixelHeight: 3000,
  ),
  // ~24.0 mm equivalent main wide
  PhysicalCamera(
    cameraId: 'cam_main',
    focalLengthMm: 6.8,
    sensorWidthMm: 9.8,
    sensorHeightMm: 7.35,
    pixelWidth: 8000,
    pixelHeight: 6000,
  ),
  // ~77.3 mm equivalent 3x telephoto
  PhysicalCamera(
    cameraId: 'cam_tele3x',
    focalLengthMm: 12.5,
    sensorWidthMm: 5.6,
    sensorHeightMm: 4.2,
    pixelWidth: 4000,
    pixelHeight: 3000,
  ),
];

const List<PhysicalCamera> _flagshipFourCameras = <PhysicalCamera>[
  ...flagshipThreeCameras,
  // ~120.5 mm equivalent 5x periscope telephoto
  PhysicalCamera(
    cameraId: 'cam_tele5x',
    focalLengthMm: 19.5,
    sensorWidthMm: 5.6,
    sensorHeightMm: 4.2,
    pixelWidth: 4000,
    pixelHeight: 3000,
  ),
];

class ControllableCameraService extends CrossPlatformCameraService {
  final List<String> selectedCameraIds = <String>[];
  final List<double> zoomFactorCalls = <double>[];
  final List<String> callLog = <String>[];
  final Map<String, Completer<bool>> switchGatesByCameraId =
      <String, Completer<bool>>{};
  final StreamController<CapturedRgbCameraFrame> previewFramesController =
      StreamController<CapturedRgbCameraFrame>.broadcast();

  HardwareCameraCapabilities capabilitiesToReturn =
      const HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: true,
    cameraId: 'cam_main',
    deviceMake: 'Apple',
    deviceModel: 'iPhone 16 Pro',
    cfaPattern: 'RGGB',
    sensorWidth: 8000,
    sensorHeight: 6000,
    lensFacing: CameraLensFacing.back,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: RawResolutionMode.maximumResolution,
    supportsFocusRegions: true,
    supportsExposureRegions: true,
    supportsAeLock: true,
    supportsAfLock: true,
  );

  @override
  HardwareCameraCapabilities get capabilities => capabilitiesToReturn;

  @override
  bool get isLiveCameraStreaming => true;

  @override
  LiveStreamState get liveStreamState => const LiveStreamState(
        started: true,
        previewRenderMode: PreviewRenderMode.engineFrameStream,
      );

  @override
  Stream<CapturedRgbCameraFrame> get previewFrames =>
      previewFramesController.stream;

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      capabilitiesToReturn;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      true;

  @override
  Future<bool> selectPhysicalCamera(String cameraId) async {
    selectedCameraIds.add(cameraId);
    callLog.add('selectPhysicalCamera:$cameraId');
    final gate = switchGatesByCameraId[cameraId];
    if (gate != null) {
      return gate.future;
    }
    return true;
  }

  HardwareCameraPhotoPayload? stillPayloadToReturn;

  @override
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async {
    if (stillPayloadToReturn != null) {
      return stillPayloadToReturn;
    }
    return super.captureStillPhoto(request);
  }

  @override
  Future<bool> setZoomFactor(double factor) async {
    zoomFactorCalls.add(factor);
    callLog.add('setZoomFactor:${factor.toStringAsFixed(3)}');
    return true;
  }

  @override
  Future<bool> setFocusMeteringPoint({
    required double normX,
    required double normY,
    required int sensorLeft,
    required int sensorTop,
    required int sensorRight,
    required int sensorBottom,
    bool continuousTracking = false,
  }) async {
    callLog.add('setFocusMeteringPoint:continuous=$continuousTracking');
    return true;
  }
}

class _DelayedLiveFrameCaptureWorker implements FilmicCaptureWorker {
  _DelayedLiveFrameCaptureWorker(this._delegate);

  final FilmicCaptureWorker _delegate;
  Completer<void>? liveFrameGate;

  @override
  bool get runsSynchronouslyInTests => false;

  @override
  Future<void> warmUp() => _delegate.warmUp();

  @override
  Future<LiveFrameDevelopOutput> developLiveViewfinderFrame({
    required Uint8List rgbBytes,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required int jpegQuality,
    required bool computeRangefinder,
    required double prevPeakSharpness,
    required double prevSharpness,
    required double dialDeltaM,
  }) async {
    final gate = liveFrameGate;
    if (gate != null) {
      await gate.future;
    }
    return _delegate.developLiveViewfinderFrame(
      rgbBytes: rgbBytes,
      width: width,
      height: height,
      recipe: recipe,
      stockId: stockId,
      jpegQuality: jpegQuality,
      computeRangefinder: computeRangefinder,
      prevPeakSharpness: prevPeakSharpness,
      prevSharpness: prevSharpness,
      dialDeltaM: dialDeltaM,
    );
  }

  @override
  Future<SyntheticRawCaptureOutput> captureSyntheticRawDng({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  }) =>
      _delegate.captureSyntheticRawDng(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        recipe: recipe,
        stockId: stockId,
      );

  @override
  Future<DevelopedPhotoResult> captureSyntheticFilmJpeg({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required double timeSec,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  }) =>
      _delegate.captureSyntheticFilmJpeg(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        timeSec: timeSec,
        recipe: recipe,
        stockId: stockId,
      );

  @override
  Future<SyntheticBurstCaptureOutput> captureSyntheticBurstStack({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
  }) =>
      _delegate.captureSyntheticBurstStack(
        scene: scene,
        width: width,
        height: height,
        iso: iso,
        shutterSpeedS: shutterSpeedS,
        focusDistanceM: focusDistanceM,
        recipe: recipe,
        stockId: stockId,
      );

  @override
  Future<SyntheticBurstCaptureOutput> captureSyntheticBracketHdr({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required double baseShutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe hdrRecipe,
    required FilmStockId? stockId,
  }) =>
      _delegate.captureSyntheticBracketHdr(
        scene: scene,
        width: width,
        height: height,
        baseShutterSpeedS: baseShutterSpeedS,
        focusDistanceM: focusDistanceM,
        hdrRecipe: hdrRecipe,
        stockId: stockId,
      );

  @override
  Future<SyntheticBurstCaptureOutput> captureSyntheticMultiExposurePass2({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int pass1Iso,
    required double pass1ShutterSpeedS,
    required int pass2Iso,
    required double pass2ShutterSpeedS,
    required double focusDistanceM,
    required FilmRecipe compositeRecipe,
    required FilmStockId? stockId,
  }) =>
      _delegate.captureSyntheticMultiExposurePass2(
        scene: scene,
        width: width,
        height: height,
        pass1Iso: pass1Iso,
        pass1ShutterSpeedS: pass1ShutterSpeedS,
        pass2Iso: pass2Iso,
        pass2ShutterSpeedS: pass2ShutterSpeedS,
        focusDistanceM: focusDistanceM,
        compositeRecipe: compositeRecipe,
        stockId: stockId,
      );

  @override
  Future<InMemoryRawCaptureOutput> developInMemoryRawOrDng({
    required Uint8List bytes,
    required bool isTiff,
    required int sensorWidth,
    required int sensorHeight,
    required String deviceMake,
    required String deviceModel,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    required bool includeDng,
  }) =>
      _delegate.developInMemoryRawOrDng(
        bytes: bytes,
        isTiff: isTiff,
        sensorWidth: sensorWidth,
        sensorHeight: sensorHeight,
        deviceMake: deviceMake,
        deviceModel: deviceModel,
        recipe: recipe,
        stockId: stockId,
        includeDng: includeDng,
      );

  @override
  Future<DevelopedPhotoResult> developEncodedPhoto({
    required Uint8List encodedBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) =>
      _delegate.developEncodedPhoto(
        encodedBytes: encodedBytes,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      );

  @override
  Future<DevelopedPhotoResult> developDngFileBytes({
    required Uint8List dngBytes,
    required FilmRecipe recipe,
    required FilmStockId? stockId,
    int jpegQuality = AppConstants.defaultJpegQuality,
  }) =>
      _delegate.developDngFileBytes(
        dngBytes: dngBytes,
        recipe: recipe,
        stockId: stockId,
        jpegQuality: jpegQuality,
      );
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Multi-Lens Controller Routing & Switch Synchronization', () {
    test(
      '8. Superseded rapid cross-camera switch and stale background-isolate frame epoch rejection',
      timeout: const Timeout(Duration(minutes: 2)),
      () async {
        final cameraService = ControllableCameraService();
        final defaultWorker = FilmicCaptureWorker(
          bridge: const FilmicBridgeService(),
        );
        final delayedWorker = _DelayedLiveFrameCaptureWorker(defaultWorker);
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
            filmicCaptureWorkerProvider.overrideWithValue(delayedWorker),
          ],
        );
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        controller.setAvailablePhysicalCameras(flagshipThreeCameras);

        final mainNative = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera('cam_main')!;
        final main2x = container
            .read(filmicStudioControllerProvider)
            .focalStops
            .firstWhere(
              (s) => s.physicalCameraId == 'cam_main' && s.cropFactor > 1.0,
            );
        final teleNative = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera('cam_tele3x')!;

        await controller.selectFocalStopWithRouting(mainNative);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .activePhysicalCameraId,
          equals('cam_main'),
        );

        // 1. Gate 'cam_tele3x' switch, trigger tele switch, then immediately supersede with main 2x crop!
        final teleGate = Completer<bool>();
        cameraService.switchGatesByCameraId['cam_tele3x'] = teleGate;

        final supersededTeleFuture = controller.selectFocalStopWithRouting(
          teleNative,
        );
        var main2xSettled = false;
        final main2xFuture = controller
            .selectFocalStopWithRouting(
          main2x,
        )
            .then((_) {
          main2xSettled = true;
        });
        await Future<void>.delayed(Duration.zero);
        expect(main2xSettled, isFalse);
        expect(
          container.read(filmicStudioControllerProvider).activeFocalStop,
          equals(main2x),
        );

        // Now complete the late 'cam_tele3x' switch: activePhysicalCameraId must remain 'cam_main'!
        teleGate.complete(true);
        await Future.wait(<Future<void>>[supersededTeleFuture, main2xFuture]);
        expect(main2xSettled, isTrue);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .activePhysicalCameraId,
          equals('cam_main'),
        );

        // 2. Verify stale background-isolate live frame from before a camera switch is discarded via _cameraSwitchEpoch:
        await controller.connectLiveCamera();
        final frameGate = Completer<void>();
        delayedWorker.liveFrameGate = frameGate;

        // Emit a bright red frame while on 'cam_main' (epoch N), pausing inside the worker isolate:
        final redRgb = Uint8List.fromList(
          List<int>.generate(16 * 12 * 3, (i) => i % 3 == 0 ? 250 : 10),
        );
        cameraService.previewFramesController.add(
          CapturedRgbCameraFrame(width: 16, height: 12, rgbBytes: redRgb),
        );
        await Future<void>.delayed(Duration.zero);

        // Switch physical camera to 'cam_tele3x' (increments _cameraSwitchEpoch to N+1):
        cameraService.switchGatesByCameraId.remove('cam_tele3x');
        await controller.selectFocalStopWithRouting(
          teleNative,
        );

        // Release the stale pre-switch red frame from the worker isolate:
        delayedWorker.liveFrameGate = null;
        frameGate.complete();
        await Future<void>.delayed(const Duration(milliseconds: 20));

        // The stale pre-switch frame from epoch N must have been discarded!
        expect(
          container.read(filmicStudioControllerProvider).liveFrame,
          isNull,
        );

        // Now emit a fresh post-switch frame at epoch N+1 -> accepted into liveFrame!
        cameraService.previewFramesController.add(
          CapturedRgbCameraFrame(width: 16, height: 12, rgbBytes: redRgb),
        );
        await Future<void>.delayed(const Duration(milliseconds: 50));
        expect(
          container.read(filmicStudioControllerProvider).liveFrame,
          isNotNull,
        );

        await cameraService.previewFramesController.close();
      },
    );

    test(
      '9. Full 6-stop pinch-in (14mm->135mm) and pinch-out (135mm->14mm) across 4-camera flagship executes pre-switch zoom before camera switch at every boundary',
      () async {
        final cameraService = ControllableCameraService();
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        controller.setAvailablePhysicalCameras(_flagshipFourCameras);

        // Start at widest stop ('cam_uw'):
        final stops = container.read(filmicStudioControllerProvider).focalStops;
        expect(stops, isNotEmpty);
        final firstStop = stops.first;
        await controller.selectFocalStopWithRouting(firstStop);
        expect(
          container.read(filmicStudioControllerProvider).activeFocalStop,
          equals(firstStop),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .activePhysicalCameraId,
          equals(firstStop.physicalCameraId),
        );

        // Pinch IN step by step:
        for (final target in stops.sublist(1)) {
          final prevCam = container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .activePhysicalCameraId;
          cameraService.callLog.clear();
          await controller.pinchStepFocalLens(1.30);
          final nextState = container.read(filmicStudioControllerProvider);
          expect(nextState.activeFocalStop, equals(target));
          final nextCam = nextState.focusExposureHud.activePhysicalCameraId;
          if (nextCam != prevCam) {
            // Whenever a camera boundary is crossed while pinching IN,
            // pre-switch setZoomFactor MUST precede selectPhysicalCamera!
            expect(cameraService.callLog.length, greaterThanOrEqualTo(3));
            expect(
              cameraService.callLog[0],
              startsWith('setZoomFactor:'),
              reason: 'Pinch IN to ${target.focalLabel} ($prevCam -> $nextCam)',
            );
            expect(
              cameraService.callLog[1],
              equals('selectPhysicalCamera:$nextCam'),
            );
            expect(
              cameraService.callLog[2],
              startsWith('setZoomFactor:'),
            );
          }
        }

        // Pinch OUT step by step:
        for (final target in stops.reversed.skip(1)) {
          final prevState = container.read(filmicStudioControllerProvider);
          final prevCam = prevState.focusExposureHud.activePhysicalCameraId;
          final prevCrop = prevState.activeFocalStop!.cropFactor;
          cameraService.callLog.clear();
          await controller.pinchStepFocalLens(0.75);
          final nextState = container.read(filmicStudioControllerProvider);
          expect(nextState.activeFocalStop, equals(target));
          final nextCam = nextState.focusExposureHud.activePhysicalCameraId;
          if (nextCam != prevCam && prevCrop > 1.0) {
            // Zooming out from a cropped inner camera un-crops to 1.000x first,
            // then switches to the wider camera, then applies the wider camera's crop.
            expect(
              cameraService.callLog[0],
              equals('setZoomFactor:1.000'),
              reason:
                  'Pinch OUT to ${target.focalLabel} ($prevCam -> $nextCam)',
            );
            expect(
              cameraService.callLog[1],
              equals('selectPhysicalCamera:$nextCam'),
            );
          }
        }
        await cameraService.previewFramesController.close();
      },
    );

    test(
      '10. toggleDoubleTapZoom and gpuViewfinderView.cropScale honor in-flight streaming camera during cross-lens transitions',
      () async {
        final cameraService = ControllableCameraService();
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        controller.setAvailablePhysicalCameras(flagshipThreeCameras);

        final mainNative = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera('cam_main')!;
        final main2x = container
            .read(filmicStudioControllerProvider)
            .focalStops
            .firstWhere(
              (s) => s.physicalCameraId == 'cam_main' && s.cropFactor > 1.0,
            );
        final teleNative = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera('cam_tele3x')!;

        // Start at native on 'cam_main':
        await controller.selectFocalStopWithRouting(mainNative);
        // Double-tap toggles native -> 2x (both on 'cam_main'):
        await controller.toggleDoubleTapZoom();
        expect(
          container.read(filmicStudioControllerProvider).activeFocalStop,
          equals(main2x),
        );
        // Double-tap again toggles 2x -> native:
        await controller.toggleDoubleTapZoom();
        expect(
          container.read(filmicStudioControllerProvider).activeFocalStop,
          equals(mainNative),
        );

        // Gate 'cam_tele3x' and switch to teleNative:
        final teleGate = Completer<bool>();
        cameraService.switchGatesByCameraId['cam_tele3x'] = teleGate;
        final switchTo85 = controller.selectFocalStopWithRouting(
          teleNative,
        );

        // While 'cam_tele3x' switch is in flight, WebGPU gpuViewfinderView.cropScale
        // must use the streaming 'cam_main' sensor (85 / ~24 > 2.8x), NOT 1.10x!
        final inFlightGpuView =
            container.read(filmicStudioControllerProvider).gpuViewfinderView;
        expect(inFlightGpuView.cropScale, greaterThan(2.5));

        teleGate.complete(true);
        cameraService.switchGatesByCameraId.remove('cam_tele3x');
        await switchTo85;

        final settledGpuView =
            container.read(filmicStudioControllerProvider).gpuViewfinderView;
        expect(settledGpuView.cropScale, closeTo(teleNative.cropFactor, 1e-4));

        // From teleNative ('cam_tele3x'), double-tap zoom returns to mainNative ('cam_main'):
        await controller.toggleDoubleTapZoom();
        expect(
          container.read(filmicStudioControllerProvider).activeFocalStop,
          equals(mainNative),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .activePhysicalCameraId,
          equals('cam_main'),
        );
        await cameraService.previewFramesController.close();
      },
    );
  });
}
