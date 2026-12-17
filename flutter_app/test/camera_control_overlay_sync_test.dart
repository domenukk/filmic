import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const String _uwCameraId = 'cam_uw';
const String _mainCameraId = 'cam_main';
const String _teleCameraId = 'cam_tele';

const double _focalMatchEpsilon = 0.05;
const double _ratioEpsilon = 1e-6;
const double _doubleMainZoom = 2.0;
const double _mainZoom = 1.0;
const double _controlEvStops = 2.0 / 3.0;
const int _pickedStockIndex = 2;

const List<PhysicalCamera> _flagshipThreeCameraArray = <PhysicalCamera>[
  PhysicalCamera(
    cameraId: _uwCameraId,
    focalLengthMm: 2.2,
    sensorWidthMm: 5.6,
    sensorHeightMm: 4.2,
    pixelWidth: 4000,
    pixelHeight: 3000,
  ),
  PhysicalCamera(
    cameraId: _mainCameraId,
    focalLengthMm: 6.8,
    sensorWidthMm: 9.8,
    sensorHeightMm: 7.35,
    pixelWidth: 8000,
    pixelHeight: 6000,
  ),
  PhysicalCamera(
    cameraId: _teleCameraId,
    focalLengthMm: 19.5,
    sensorWidthMm: 5.6,
    sensorHeightMm: 4.2,
    pixelWidth: 4000,
    pixelHeight: 3000,
  ),
];

class _CameraControlRecordingService extends CrossPlatformCameraService {
  final List<CameraControlsConfig> syncedControls = <CameraControlsConfig>[];
  final List<String> selectedCameraIds = <String>[];

  @override
  Future<bool> syncCameraControls(CameraControlsConfig config) async {
    syncedControls.add(config);
    return true;
  }

  @override
  Future<bool> selectPhysicalCamera(String cameraId) async {
    selectedCameraIds.add(cameraId);
    return true;
  }

  @override
  Future<bool> setZoomFactor(double factor) async => true;
}

Future<
    (
      ProviderContainer,
      FilmicStudioController,
      _CameraControlRecordingService,
    )> _mountThreeCameraBench() async {
  final cameraService = _CameraControlRecordingService();
  final container = createTestContainer(
    extraOverrides: <Override>[
      crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
    ],
  );
  await selectCalibrationBench(container);
  final controller = container.read(filmicStudioControllerProvider.notifier)
    ..setAvailablePhysicalCameras(_flagshipThreeCameraArray);
  await pumpEventQueue();
  return (container, controller, cameraService);
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('iOS Camera Control overlay (zoom, exposure, film picker)', () {
    test(
      'zoom slider values are relative to the main camera, so the same value '
      'frames the same focal length from any streaming lens (no compounding)',
      () async {
        final (container, controller, cameraService) =
            await _mountThreeCameraBench();
        final initial = container.read(filmicStudioControllerProvider);
        final uwNative = initial.nativeStopForCamera(_uwCameraId)!;
        final mainNative = initial.nativeStopForCamera(_mainCameraId)!;
        final teleNative = initial.nativeStopForCamera(_teleCameraId)!;
        final mainEquivMm = mainNative.equivalentFocalMm;
        expect(initial.defaultFocalStop, equals(mainNative));

        // Start on the telephoto so a streaming-lens-relative zoom would be 2× tele.
        await controller.selectFocalStopWithRouting(teleNative);
        await pumpEventQueue();

        for (var repeat = 0; repeat < 2; repeat++) {
          cameraService.emitHardwareShutterEventForTesting(
            const HardwareShutterEvent(
              action: HardwareShutterAction.zoomChanged,
              value: _doubleMainZoom,
            ),
          );
          await pumpEventQueue();
          final zoomed = container.read(filmicStudioControllerProvider);
          expect(
            zoomed.effectiveLensFocalMm,
            closeTo(mainEquivMm * _doubleMainZoom, _focalMatchEpsilon),
          );
          expect(
            zoomed.focusExposureHud.activePhysicalCameraId,
            equals(_mainCameraId),
          );
        }

        cameraService.emitHardwareShutterEventForTesting(
          const HardwareShutterEvent(
            action: HardwareShutterAction.zoomChanged,
            value: _mainZoom,
          ),
        );
        await pumpEventQueue();
        expect(
          container.read(filmicStudioControllerProvider).effectiveLensFocalMm,
          closeTo(mainEquivMm, _focalMatchEpsilon),
        );

        cameraService.emitHardwareShutterEventForTesting(
          HardwareShutterEvent(
            action: HardwareShutterAction.zoomChanged,
            value: uwNative.equivalentFocalMm / mainEquivMm,
          ),
        );
        await pumpEventQueue();
        final atUltraWide = container.read(filmicStudioControllerProvider);
        expect(
          atUltraWide.effectiveLensFocalMm,
          closeTo(uwNative.equivalentFocalMm, _focalMatchEpsilon),
        );
        expect(
          atUltraWide.focusExposureHud.activePhysicalCameraId,
          equals(_uwCameraId),
        );
      },
    );

    test(
      'overlay layout and values are mirrored to the native plugin and follow '
      'zoom, exposure and film stock changes',
      () async {
        final (container, controller, cameraService) =
            await _mountThreeCameraBench();
        final initial = container.read(filmicStudioControllerProvider);
        final uwNative = initial.nativeStopForCamera(_uwCameraId)!;
        final mainNative = initial.nativeStopForCamera(_mainCameraId)!;
        final teleNative = initial.nativeStopForCamera(_teleCameraId)!;
        final mainEquivMm = mainNative.equivalentFocalMm;
        final catalog = initial.filmStockCatalog;

        await controller.selectFocalStopWithRouting(mainNative);
        await pumpEventQueue();
        expect(cameraService.syncedControls, isNotEmpty);
        final synced = cameraService.syncedControls.last;
        expect(
          synced.zoomMin,
          closeTo(uwNative.equivalentFocalMm / mainEquivMm, _ratioEpsilon),
        );
        expect(
          synced.zoomMax,
          greaterThan(teleNative.equivalentFocalMm / mainEquivMm),
        );
        expect(synced.zoomStops, hasLength(_flagshipThreeCameraArray.length));
        expect(synced.zoomStops, contains(closeTo(_mainZoom, _ratioEpsilon)));
        expect(synced.zoomValue, closeTo(_mainZoom, _ratioEpsilon));
        expect(synced.evMin, equals(minHudExposureBiasEv));
        expect(synced.evMax, equals(maxHudExposureBiasEv));
        expect(
          synced.filmStockNames,
          equals(<String>[for (final preset in catalog) preset.name]),
        );
        expect(
          synced.filmStockIndex,
          equals(catalog.indexWhere((p) => p.id == initial.activeStockId)),
        );

        // Film picker: the index selects that catalog stock and is mirrored back.
        cameraService.emitHardwareShutterEventForTesting(
          const HardwareShutterEvent(
            action: HardwareShutterAction.filmStockSelected,
            value: _pickedStockIndex + 0.0,
          ),
        );
        await pumpEventQueue();
        expect(
          container.read(filmicStudioControllerProvider).activeStockId,
          equals(catalog[_pickedStockIndex].id),
        );
        expect(
          cameraService.syncedControls.last.filmStockIndex,
          equals(_pickedStockIndex),
        );

        // Out-of-range picker indices are ignored.
        cameraService.emitHardwareShutterEventForTesting(
          HardwareShutterEvent(
            action: HardwareShutterAction.filmStockSelected,
            value: catalog.length + 0.0,
          ),
        );
        await pumpEventQueue();
        expect(
          container.read(filmicStudioControllerProvider).activeStockId,
          equals(catalog[_pickedStockIndex].id),
        );

        // Exposure slider and on-screen zoom both reach the mirrored values.
        cameraService.emitHardwareShutterEventForTesting(
          const HardwareShutterEvent(
            action: HardwareShutterAction.exposureBiasChanged,
            value: _controlEvStops,
          ),
        );
        await pumpEventQueue();
        expect(
          cameraService.syncedControls.last.evValue,
          closeTo(_controlEvStops, _ratioEpsilon),
        );

        await controller.selectFocalStopWithRouting(teleNative);
        await pumpEventQueue();
        expect(
          cameraService.syncedControls.last.zoomValue,
          closeTo(teleNative.equivalentFocalMm / mainEquivMm, _ratioEpsilon),
        );

        // An unchanged state never re-sends the same configuration.
        final sentBefore = cameraService.syncedControls.length;
        await controller.selectFocalStopWithRouting(teleNative);
        await pumpEventQueue();
        expect(cameraService.syncedControls, hasLength(sentBefore));
      },
    );

    test('syncCameraControls wire map carries every overlay field', () {
      const config = CameraControlsConfig(
        zoomMin: 0.5,
        zoomMax: 25.0,
        zoomStops: <double>[0.5, 1.0, 5.0],
        zoomValue: 2.0,
        evMin: -3.0,
        evMax: 3.0,
        evValue: 1.0,
        filmStockNames: <String>['Standard', 'Chrome'],
        filmStockIndex: 1,
      );
      expect(
        encodeCameraControls(config),
        equals(<String, Object?>{
          HardwareCameraArg.zoomMin: 0.5,
          HardwareCameraArg.zoomMax: 25.0,
          HardwareCameraArg.zoomStops: <double>[0.5, 1.0, 5.0],
          HardwareCameraArg.zoomFactor: 2.0,
          HardwareCameraArg.evMin: -3.0,
          HardwareCameraArg.evMax: 3.0,
          HardwareCameraArg.evStops: 1.0,
          HardwareCameraArg.filmStockNames: <String>['Standard', 'Chrome'],
          HardwareCameraArg.filmStockIndex: 1,
        }),
      );
      expect(
        decodeHardwareShutterEvent(<Object?, Object?>{
          HardwareCameraArg.shutterAction:
              HardwareShutterAction.filmStockSelected.wire,
          HardwareCameraArg.filmStockIndex: 1,
        })?.value,
        equals(1.0),
      );
      expect(
        config,
        equals(
          const CameraControlsConfig(
            zoomMin: 0.5,
            zoomMax: 25.0,
            zoomStops: <double>[0.5, 1.0, 5.0],
            zoomValue: 2.0,
            evMin: -3.0,
            evMax: 3.0,
            evValue: 1.0,
            filmStockNames: <String>['Standard', 'Chrome'],
            filmStockIndex: 1,
          ),
        ),
      );
    });
  });
}
