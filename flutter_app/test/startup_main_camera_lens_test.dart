import 'dart:async';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _ultraWideId = 'cam_uw';
const String _mainId = 'cam_main';
const String _teleId = 'cam_tele';

PhysicalCameraSpec _backSpec({
  required String cameraId,
  required double focalLengthMm,
  required double sensorWidthMm,
  required double sensorHeightMm,
  required double equivalentFocalMm,
}) {
  return PhysicalCameraSpec(
    cameraId: cameraId,
    lensFacing: CameraLensFacing.back,
    focalLengthMm: focalLengthMm,
    sensorWidthMm: sensorWidthMm,
    sensorHeightMm: sensorHeightMm,
    pixelWidth: 4000,
    pixelHeight: 3000,
    equivalentFocalMm: equivalentFocalMm,
  );
}

/// Pixel 9 Pro-like rear array: ~12mm ultrawide, ~24mm main, ~113mm 5x tele.
final List<PhysicalCameraSpec> _pixelLikeRearArray = <PhysicalCameraSpec>[
  _backSpec(
    cameraId: _ultraWideId,
    focalLengthMm: 1.95,
    sensorWidthMm: 5.6,
    sensorHeightMm: 4.2,
    equivalentFocalMm: 12.0,
  ),
  _backSpec(
    cameraId: _mainId,
    focalLengthMm: 6.9,
    sensorWidthMm: 9.8,
    sensorHeightMm: 7.35,
    equivalentFocalMm: 24.0,
  ),
  _backSpec(
    cameraId: _teleId,
    focalLengthMm: 18.3,
    sensorWidthMm: 5.6,
    sensorHeightMm: 4.2,
    equivalentFocalMm: 113.0,
  ),
];

class _StartupCameraService extends CrossPlatformCameraService {
  final List<String> selectedCameraIds = <String>[];
  final StreamController<CapturedRgbCameraFrame> previewFramesController =
      StreamController<CapturedRgbCameraFrame>.broadcast();

  HardwareCameraCapabilities capabilitiesToReturn = HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: true,
    cameraId: _mainId,
    deviceMake: 'Google',
    deviceModel: 'Pixel 9 Pro',
    cfaPattern: 'RGGB',
    sensorWidth: 4000,
    sensorHeight: 3000,
    lensFacing: CameraLensFacing.back,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: RawResolutionMode.maximumResolution,
    physicalCameras: _pixelLikeRearArray,
  );

  @override
  HardwareCameraCapabilities get capabilities => capabilitiesToReturn;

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
    return true;
  }

  @override
  Future<bool> setZoomFactor(double factor) async => true;
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  testWidgets(
    'opening the app starts on the main camera at its least-cropped lens slot and later '
    'reconnects keep the lens the user picked',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(430, 932));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final cameraService = _StartupCameraService();
      addTearDown(cameraService.previewFramesController.close);
      await tester.pumpWidget(
        ProviderScope(
          overrides: <Override>[
            storageOverride(createTestStorageLocations()),
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pump();

      final container = ProviderScope.containerOf(
        tester.element(find.byType(FilmicCameraApp)),
      );
      final controller =
          container.read(filmicStudioControllerProvider.notifier);

      await controller.connectLiveCamera();
      await tester.pump();

      final started = container.read(filmicStudioControllerProvider);
      final defaultStop = started.defaultFocalStop!;
      expect(defaultStop.physicalCameraId, _mainId);
      expect(defaultStop.isNativeStop, isTrue);
      expect(started.activeFocalStop, defaultStop);
      expect(started.focusExposureHud.activePhysicalCameraId, _mainId);
      expect(started.activeLensRoute?.physicalCamera, _mainId);
      expect(started.nativeStopForCamera(_mainId)?.framedFocalMm.round(), 24);
      expect(
        started.nativeStopForCamera(_ultraWideId)?.framedFocalMm.round(),
        12,
      );
      expect(started.nativeStopForCamera(null), isNull);
      expect(started.nativeStopForCamera('cam_unknown'), isNull);

      final teleStop = started.nativeStopForCamera(_teleId)!;
      await controller.selectFocalStopWithRouting(teleStop);
      await controller.connectLiveCamera();
      await tester.pump();

      expect(
        container.read(filmicStudioControllerProvider).activeFocalStop,
        teleStop,
      );
      expect(controller.sessionDefaultFocalStop, defaultStop);

      // Double-tap from telephoto and from ultra-wide always returns to the 1x
      // main camera native stop, never getting trapped on the active sub-camera.
      await controller.toggleDoubleTapZoom();
      await tester.pump();
      expect(
        container.read(filmicStudioControllerProvider).activeFocalStop,
        defaultStop,
      );

      final ultraWideStop = started.nativeStopForCamera(_ultraWideId)!;
      await controller.selectFocalStopWithRouting(ultraWideStop);
      await tester.pump();
      expect(controller.sessionDefaultFocalStop, defaultStop);
      await controller.toggleDoubleTapZoom();
      await tester.pump();
      expect(
        container.read(filmicStudioControllerProvider).activeFocalStop,
        defaultStop,
      );
    },
  );
}
