import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/focus_exposure_hud_state.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const List<PhysicalCameraSpec> _multiLensSpecs = <PhysicalCameraSpec>[
  PhysicalCameraSpec(
    cameraId: 'cam_main',
    lensFacing: CameraLensFacing.back,
    focalLengthMm: 6.8,
    sensorWidthMm: 9.8,
    sensorHeightMm: 7.35,
    pixelWidth: 8000,
    pixelHeight: 6000,
    equivalentFocalMm: 24.0,
    apertureFNumber: 1.78,
  ),
  PhysicalCameraSpec(
    cameraId: 'cam_tele',
    lensFacing: CameraLensFacing.back,
    focalLengthMm: 12.5,
    sensorWidthMm: 5.6,
    sensorHeightMm: 4.2,
    pixelWidth: 4000,
    pixelHeight: 3000,
    equivalentFocalMm: 77.0,
    apertureFNumber: 2.8,
  ),
  PhysicalCameraSpec(
    cameraId: 'cam_front',
    lensFacing: CameraLensFacing.front,
    focalLengthMm: 2.7,
    sensorWidthMm: 4.8,
    sensorHeightMm: 3.6,
    pixelWidth: 4000,
    pixelHeight: 3000,
    equivalentFocalMm: 24.0,
    apertureFNumber: 2.2,
  ),
];

class _CameraSwitchSyncFakeService extends CrossPlatformCameraService {
  final List<({int exposureTimeNs, int iso})> manualExposureCalls =
      <({int exposureTimeNs, int iso})>[];
  final List<double> exposureBiasCalls = <double>[];
  final List<double> manualFocusCalls = <double>[];
  final List<bool> aeAfLockCalls = <bool>[];
  final List<bool> whiteBalanceLockCalls = <bool>[];
  int autoFocusCallCount = 0;

  final Map<String, HardwareCameraCapabilities>
  capabilitiesByCameraId = <String, HardwareCameraCapabilities>{
    'cam_main': const HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: true,
      cameraId: 'cam_main',
      deviceMake: 'Filmic',
      deviceModel: 'Multi-Lens Rig',
      cfaPattern: 'RGGB',
      sensorWidth: 8000,
      sensorHeight: 6000,
      lensFacing: CameraLensFacing.back,
      sensorOrientation: SensorMountOrientation.deg90,
      rawResolutionMode: RawResolutionMode.maximumResolution,
      physicalCameras: _multiLensSpecs,
      supportsFocusRegions: true,
      supportsExposureRegions: true,
      supportsAeLock: true,
      supportsAfLock: true,
      supportsManualFocus: true,
      focusDistanceCalibration: FocusScaleCalibration.calibrated,
      minFocusDistanceDiopters: 10.0,
      exposureCompensationRangeStops: ExposureCompensationRange(
        minEv: -3.0,
        maxEv: 3.0,
        stepEv: 1.0 / 3.0,
      ),
      exposureTimeRangeNs: ExposureTimeRange(minNs: 125000, maxNs: 1000000000),
      isoRange: IsoRange(minIso: 25, maxIso: 12800),
    ),
    'cam_tele': const HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: true,
      cameraId: 'cam_tele',
      deviceMake: 'Filmic',
      deviceModel: 'Multi-Lens Rig',
      cfaPattern: 'RGGB',
      sensorWidth: 4000,
      sensorHeight: 3000,
      lensFacing: CameraLensFacing.back,
      sensorOrientation: SensorMountOrientation.deg90,
      rawResolutionMode: RawResolutionMode.standard,
      physicalCameras: _multiLensSpecs,
      supportsFocusRegions: true,
      supportsExposureRegions: true,
      supportsAeLock: true,
      supportsAfLock: true,
      supportsManualFocus: true,
      focusDistanceCalibration: FocusScaleCalibration.approximate,
      minFocusDistanceDiopters: 1.5,
      exposureCompensationRangeStops: ExposureCompensationRange(
        minEv: -2.0,
        maxEv: 2.0,
        stepEv: 1.0 / 3.0,
      ),
      exposureTimeRangeNs: ExposureTimeRange(minNs: 500000, maxNs: 500000000),
      isoRange: IsoRange(minIso: 50, maxIso: 3200),
    ),
    'cam_front': const HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: false,
      cameraId: 'cam_front',
      deviceMake: 'Filmic',
      deviceModel: 'Multi-Lens Rig',
      cfaPattern: HardwareCameraCapabilities.noCfaPattern,
      sensorWidth: 4000,
      sensorHeight: 3000,
      lensFacing: CameraLensFacing.front,
      sensorOrientation: SensorMountOrientation.deg270,
      rawResolutionMode: RawResolutionMode.none,
      physicalCameras: _multiLensSpecs,
      supportsFocusRegions: true,
      supportsExposureRegions: true,
      supportsAeLock: true,
      supportsAfLock: false,
      supportsManualFocus: false,
      focusDistanceCalibration: FocusScaleCalibration.uncalibrated,
      minFocusDistanceDiopters: 0.0,
      exposureCompensationRangeStops: ExposureCompensationRange(
        minEv: -1.0,
        maxEv: 1.0,
        stepEv: 1.0 / 3.0,
      ),
      exposureTimeRangeNs: ExposureTimeRange(minNs: 1000000, maxNs: 250000000),
      isoRange: IsoRange(minIso: 64, maxIso: 1600),
    ),
  };

  String activeCameraId = 'cam_main';

  @override
  HardwareCameraCapabilities get capabilities =>
      capabilitiesByCameraId[activeCameraId]!;

  @override
  bool get isLiveCameraStreaming => true;

  @override
  LiveStreamState get liveStreamState => const LiveStreamState(
    started: true,
    previewRenderMode: PreviewRenderMode.engineFrameStream,
  );

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => capabilities;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    activeCameraId = lensFacing == CameraLensFacing.front
        ? 'cam_front'
        : 'cam_main';
    return true;
  }

  @override
  Future<bool> switchCamera() async {
    activeCameraId = activeCameraId == 'cam_front' ? 'cam_main' : 'cam_front';
    return true;
  }

  @override
  Future<bool> selectPhysicalCamera(String cameraId) async {
    if (!capabilitiesByCameraId.containsKey(cameraId)) {
      return false;
    }
    activeCameraId = cameraId;
    return true;
  }

  @override
  Future<bool> setManualExposure({
    required int exposureTimeNs,
    required int iso,
  }) async {
    manualExposureCalls.add((exposureTimeNs: exposureTimeNs, iso: iso));
    return true;
  }

  @override
  Future<bool> setExposureBias(double ev) async {
    exposureBiasCalls.add(ev);
    return true;
  }

  @override
  Future<bool> setManualFocus({required double focusDioptersOrNorm}) async {
    manualFocusCalls.add(focusDioptersOrNorm);
    return true;
  }

  @override
  Future<bool> setAutoFocus() async {
    autoFocusCallCount += 1;
    return true;
  }

  @override
  Future<bool> setAeAfLock({required bool locked}) async {
    aeAfLockCalls.add(locked);
    return true;
  }

  @override
  Future<bool> setWhiteBalanceLock({required bool locked}) async {
    whiteBalanceLockCalls.add(locked);
    return true;
  }
}

/// Shared (all-platform) lens behaviour on a camera flip: the front camera opens at its native
/// field of view and the rear framing comes back unchanged.
void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(installDefaultMockCameraChannel);

  test(
    'front flip zooms out to the native field of view and restores the rear preset',
    () async {
      final container = createTestContainer();
      addTearDown(container.dispose);
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      await controller.selectFeedSourceMode(
        CameraFeedSourceMode.calibrationBench,
      );

      var state = container.read(filmicStudioControllerProvider);
      final rearCropStop = state.focalStops.firstWhere(
        (s) => s.cropFactor > 1.0,
        orElse: () => state.focalStops.last,
      );
      await controller.selectFocalStopWithRouting(rearCropStop);
      state = container.read(filmicStudioControllerProvider);
      expect(state.activeFocalStop, rearCropStop);
      expect(state.effectiveViewfinderCropFactor, greaterThan(1.0));

      await controller.flipCameraLensFacing();
      state = container.read(filmicStudioControllerProvider);
      expect(state.hardwareCapabilities.lensFacing, CameraLensFacing.front);
      expect(state.activeFocalStop, state.focalStops.first);
      expect(state.activeFocalStop?.isNativeStop, isTrue);
      expect(
        state.effectiveViewfinderCropFactor,
        LayoutConstants.unscaledCropFactor,
      );

      await controller.flipCameraLensFacing();
      state = container.read(filmicStudioControllerProvider);
      expect(state.hardwareCapabilities.lensFacing, CameraLensFacing.back);
      expect(state.activeFocalStop, rearCropStop);
      expect(state.activeFocalStop?.isNativeStop, isFalse);
      expect(state.effectiveViewfinderCropFactor, greaterThan(1.0));
    },
  );

  test('pinching wider from a crop stop reaches the native stop', () async {
    final container = createTestContainer();
    addTearDown(container.dispose);
    final controller = container.read(filmicStudioControllerProvider.notifier);
    await controller.selectFeedSourceMode(
      CameraFeedSourceMode.calibrationBench,
    );

    final state = container.read(filmicStudioControllerProvider);
    final cropStop = state.focalStops.firstWhere(
      (s) => s.cropFactor > 1.0,
      orElse: () => state.focalStops.last,
    );
    final nativeStop = state.focalStops.firstWhere((s) => s.isNativeStop);
    await controller.selectFocalStopWithRouting(cropStop);

    await controller.pinchStepFocalLens(0.5);
    final zoomedOut = container.read(filmicStudioControllerProvider);
    expect(zoomedOut.activeFocalStop, nativeStop);
    expect(
      zoomedOut.effectiveViewfinderCropFactor,
      LayoutConstants.unscaledCropFactor,
    );

    await controller.pinchStepFocalLens(2.0);
    expect(
      container.read(filmicStudioControllerProvider).activeFocalStop,
      cropStop,
    );
  });

  test(
    'manual exposure SS and ISO are clamped to the new sensor range and re-dispatched across camera switches',
    () async {
      final fakeCamera = _CameraSwitchSyncFakeService();
      final container = createTestContainer(
        extraOverrides: [
          crossPlatformCameraServiceProvider.overrideWithValue(fakeCamera),
        ],
      );
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      await controller.connectLiveCamera();

      await controller.setManualSensorExposure(
        shutterDenominator: 8000,
        iso: 12800,
      );
      var state = container.read(filmicStudioControllerProvider);
      expect(state.isAutoExposure, isFalse);
      expect(state.activeRecipe.iso, 12800);
      expect(state.shutterSpeedS, closeTo(1.0 / 8000.0, 1e-7));

      fakeCamera.manualExposureCalls.clear();
      final teleStop = state.focalStops.firstWhere(
        (s) => s.physicalCameraId == 'cam_tele',
      );
      await controller.selectFocalStopWithRouting(teleStop);

      state = container.read(filmicStudioControllerProvider);
      expect(state.isAutoExposure, isFalse);
      expect(state.activeRecipe.iso, 3200);
      expect(state.shutterSpeedS, closeTo(0.0005, 1e-7));
      expect(fakeCamera.manualExposureCalls, isNotEmpty);
      expect(fakeCamera.manualExposureCalls.last.iso, 3200);
      expect(fakeCamera.manualExposureCalls.last.exposureTimeNs, 500000);

      fakeCamera.manualExposureCalls.clear();
      await controller.flipCameraLensFacing();
      state = container.read(filmicStudioControllerProvider);
      expect(state.hardwareCapabilities.lensFacing, CameraLensFacing.front);
      expect(state.isAutoExposure, isFalse);
      expect(state.activeRecipe.iso, 1600);
      expect(state.shutterSpeedS, closeTo(0.001, 1e-7));
      expect(fakeCamera.manualExposureCalls, isNotEmpty);
      expect(fakeCamera.manualExposureCalls.last.iso, 1600);
      expect(fakeCamera.manualExposureCalls.last.exposureTimeNs, 1000000);
    },
  );

  test(
    'exposure compensation is preserved, clamped to new sensor EV bounds, and re-dispatched on lens switch and flip',
    () async {
      final fakeCamera = _CameraSwitchSyncFakeService();
      final container = createTestContainer(
        extraOverrides: [
          crossPlatformCameraServiceProvider.overrideWithValue(fakeCamera),
        ],
      );
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      await controller.connectLiveCamera();

      controller.setExposureCompensation(1.5);
      await Future<void>.delayed(Duration.zero);
      fakeCamera.exposureBiasCalls.clear();

      await controller.selectPhysicalCameraDevice('cam_tele');
      await Future<void>.delayed(Duration.zero);
      var state = container.read(filmicStudioControllerProvider);
      expect(state.focusExposureHud.exposureBiasEv, closeTo(1.5, 1e-4));
      expect(fakeCamera.exposureBiasCalls, isNotEmpty);
      expect(fakeCamera.exposureBiasCalls.last, closeTo(1.5, 1e-4));

      fakeCamera.exposureBiasCalls.clear();
      await controller.flipCameraLensFacing();
      await Future<void>.delayed(Duration.zero);
      state = container.read(filmicStudioControllerProvider);
      // Front camera EV range is [-1.0, +1.0], so +1.5 EV clamps to +1.0 EV.
      expect(state.focusExposureHud.exposureBiasEv, closeTo(1.0, 1e-4));
      expect(state.activeRecipe.exposureCompensation, closeTo(1.0, 1e-4));
      expect(fakeCamera.exposureBiasCalls, isNotEmpty);
      expect(fakeCamera.exposureBiasCalls.last, closeTo(1.0, 1e-4));
    },
  );

  test(
    'manual focus re-dispatches clamped diopters on MF-capable lens switch and falls back to AF on fixed-focus front flip',
    () async {
      final fakeCamera = _CameraSwitchSyncFakeService();
      final container = createTestContainer(
        extraOverrides: [
          crossPlatformCameraServiceProvider.overrideWithValue(fakeCamera),
        ],
      );
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      await controller.connectLiveCamera();

      controller.selectManualDial(ManualDialParameter.focusDistance);
      await controller.setManualFocusWithLoupe(0.5);
      var state = container.read(filmicStudioControllerProvider);
      expect(state.isAutoFocus, isFalse);
      expect(state.focusExposureHud.isMfDialActive, isTrue);
      expect(fakeCamera.manualFocusCalls.last, closeTo(2.0, 1e-4));

      fakeCamera.manualFocusCalls.clear();
      final teleStop = state.focalStops.firstWhere(
        (s) => s.physicalCameraId == 'cam_tele',
      );
      await controller.selectFocalStopWithRouting(teleStop);
      state = container.read(filmicStudioControllerProvider);
      expect(state.isAutoFocus, isFalse);
      // Telephoto minFocusDistanceDiopters is 1.5 D (0.67 m), so 2.0 D is clamped to 1.5 D.
      expect(fakeCamera.manualFocusCalls, isNotEmpty);
      expect(fakeCamera.manualFocusCalls.last, closeTo(1.5, 1e-4));

      final prevAfCount = fakeCamera.autoFocusCallCount;
      await controller.flipCameraLensFacing();
      state = container.read(filmicStudioControllerProvider);
      // Front camera has supportsManualFocus == false -> falls back to AF and closes MF loupe.
      expect(state.isAutoFocus, isTrue);
      expect(state.focusExposureHud.isMfDialActive, isFalse);
      expect(state.focusExposureHud.activeLoupe, FocusLoupeMagnification.off);
      expect(state.focusExposureHud.focusScale, FocusScaleMode.relative);
      expect(state.activeDial, isNot(ManualDialParameter.focusDistance));
      expect(fakeCamera.autoFocusCallCount, greaterThan(prevAfCount));
    },
  );

  test(
    'AE/AF lock is re-applied when switching rear physical lenses and cleared when flipping front/back',
    () async {
      final fakeCamera = _CameraSwitchSyncFakeService();
      final container = createTestContainer(
        extraOverrides: [
          crossPlatformCameraServiceProvider.overrideWithValue(fakeCamera),
        ],
      );
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      await controller.connectLiveCamera();

      await controller.toggleAeAfLock(atPoint: const Offset(0.4, 0.6));
      var state = container.read(filmicStudioControllerProvider);
      expect(state.focusExposureHud.aeAfLocked, isTrue);

      fakeCamera.aeAfLockCalls.clear();
      final teleStop = state.focalStops.firstWhere(
        (s) => s.physicalCameraId == 'cam_tele',
      );
      await controller.selectFocalStopWithRouting(teleStop);
      state = container.read(filmicStudioControllerProvider);
      expect(state.focusExposureHud.aeAfLocked, isTrue);
      expect(fakeCamera.aeAfLockCalls, contains(true));

      await controller.flipCameraLensFacing();
      state = container.read(filmicStudioControllerProvider);
      expect(state.focusExposureHud.aeAfLocked, isFalse);
      expect(state.focusExposureHud.focusReticleNormalized, isNull);
      expect(state.focusExposureHud.lastMappedSensorRegion, isNull);

      // Explicit hardware WB lock (`smartAwb == false`) is re-synced across lens switches.
      controller.setSmartAwb(false);
      expect(fakeCamera.whiteBalanceLockCalls, equals(<bool>[true]));
      fakeCamera.whiteBalanceLockCalls.clear();
      await controller.flipCameraLensFacing();
      expect(fakeCamera.whiteBalanceLockCalls, contains(true));
    },
  );
}
