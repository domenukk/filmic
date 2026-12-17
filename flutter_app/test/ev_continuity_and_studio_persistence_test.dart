import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/storage_locations_io.dart'
    show joinStoragePath;
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';
import 'orientation_brightness_and_persistence_test.dart' hide main;

const String _mainCameraId = 'cam_main';

const String _teleCameraId = 'cam_tele';

/// Live frames carrying AE metering (sensor exposure time / ISO) that the
/// controller folds into the active recipe on every frame.
const int _meteringFrameCount = 3;

const int _meteringFrameWidth = 16;

const int _meteringFrameHeight = 12;

const int _rgbChannels = 3;

const int _meteringBaseExposureNs = 1000000;

const int _meteringBaseIso = 100;

const Duration _ioSettle = Duration(milliseconds: 60);

const List<PhysicalCamera> _dualCameras = <PhysicalCamera>[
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

const List<PhysicalCameraSpec> _dualCameraSpecs = <PhysicalCameraSpec>[
  PhysicalCameraSpec(
    cameraId: _mainCameraId,
    lensFacing: CameraLensFacing.back,
    focalLengthMm: 6.8,
    sensorWidthMm: 9.8,
    sensorHeightMm: 7.35,
    pixelWidth: 8000,
    pixelHeight: 6000,
    equivalentFocalMm: 24.0,
    apertureFNumber: 1.8,
  ),
  PhysicalCameraSpec(
    cameraId: _teleCameraId,
    lensFacing: CameraLensFacing.back,
    focalLengthMm: 19.5,
    sensorWidthMm: 5.6,
    sensorHeightMm: 4.2,
    pixelWidth: 4000,
    pixelHeight: 3000,
    equivalentFocalMm: 120.0,
    apertureFNumber: 2.8,
  ),
];

class _RecordingBiasAndLogCameraService extends CrossPlatformCameraService {
  final List<(String, double)> cameraExposureBiasCalls = <(String, double)>[];
  Completer<void>? exposureBiasGate;
  final StreamController<CapturedRgbCameraFrame> previewFramesController =
      StreamController<CapturedRgbCameraFrame>.broadcast();
  String _activeCameraId = _mainCameraId;

  final HardwareCameraCapabilities _capabilities =
      const HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: true,
    cameraId: _mainCameraId,
    deviceMake: 'Apple',
    deviceModel: 'iPhone 16 Pro',
    cfaPattern: 'RGGB',
    sensorWidth: 8000,
    sensorHeight: 6000,
    lensFacing: CameraLensFacing.back,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: RawResolutionMode.maximumResolution,
    physicalCameras: _dualCameraSpecs,
    supportsExposureRegions: true,
    exposureCompensationRangeStops: ExposureCompensationRange(
      minEv: -3.0,
      maxEv: 3.0,
      stepEv: 1.0 / 3.0,
    ),
    supportedLogSource: HardwareLogSource.appleLog,
    supports10BitHdrEncode: true,
  );

  @override
  HardwareCameraCapabilities get capabilities => _capabilities;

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
      _capabilities;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      true;

  @override
  Future<LiveStreamState> startLiveStream({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      liveStreamState;

  @override
  Future<bool> selectPhysicalCamera(String cameraId) async {
    _activeCameraId = cameraId;
    return true;
  }

  @override
  Future<bool> setZoomFactor(double factor) async => true;

  @override
  Future<bool> setExposureBias(double ev) async {
    cameraExposureBiasCalls.add((_activeCameraId, ev));
    final gate = exposureBiasGate;
    if (gate != null && !gate.isCompleted) {
      await gate.future;
    }
    return true;
  }

  void disposeStreams() {
    unawaited(previewFramesController.close());
  }
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('EV continuity & comprehensive studio state persistence', () {
    test(
      'changing film stocks preserves swiped EV brightness while explicit '
      'recipe reset restores 0.0 EV, and camera switches re-apply hardware EV',
      () async {
        final cameraService = _RecordingBiasAndLogCameraService();
        addTearDown(cameraService.disposeStreams);
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        await selectCalibrationBench(container);
        final controller = container
            .read(filmicStudioControllerProvider.notifier)
          ..setAvailablePhysicalCameras(_dualCameras);

        await controller
            .dragExposureBiasByThirdStops(3); // -0.14 (0 notch) -> +1.0 EV
        final afterDrag = container.read(filmicStudioControllerProvider);
        expect(afterDrag.focusExposureHud.exposureBiasEv, closeTo(1.0, 0.02));
        expect(afterDrag.activeRecipe.exposureCompensation, closeTo(1.0, 0.02));

        // Switching film stock keeps the user's +1.0 EV brightness adjustment.
        controller.selectFilmStock(FilmStockId.tungsten800T);
        final afterStockChange = container.read(filmicStudioControllerProvider);
        expect(afterStockChange.activeStockId, FilmStockId.tungsten800T);
        expect(
          afterStockChange.focusExposureHud.exposureBiasEv,
          closeTo(1.0, 0.02),
        );
        expect(
          afterStockChange.activeRecipe.exposureCompensation,
          closeTo(1.0, 0.02),
        );

        // Switching physical cameras re-applies hardware exposure bias to tele.
        cameraService.cameraExposureBiasCalls.clear();
        final teleStop = afterStockChange.nativeStopForCamera(_teleCameraId)!;
        await controller.selectFocalStopWithRouting(teleStop);
        expect(
          cameraService.cameraExposureBiasCalls,
          contains(
            (_teleCameraId, afterStockChange.focusExposureHud.exposureBiasEv),
          ),
        );

        // Explicit recipe reset restores the active stock's default exposure bias.
        controller.resetRecipeToActiveStockDefault();
        final afterReset = container.read(filmicStudioControllerProvider);
        final expectedResetEv =
            afterReset.activeStockPreset.recipe.exposureCompensation;
        expect(
          afterReset.focusExposureHud.exposureBiasEv,
          closeTo(expectedResetEv, orientTestEpsilon),
        );
        expect(
          afterReset.activeRecipe.exposureCompensation,
          closeTo(expectedResetEv, orientTestEpsilon),
        );
      },
    );

    test(
      'persists camera, Film Lab, monitoring, and Settings state across '
      'workspace switches, Darkroom edits, and full cold restarts',
      () async {
        final locations = createTestStorageLocations();
        final camera1 = _RecordingBiasAndLogCameraService();
        addTearDown(camera1.disposeStreams);
        final container1 = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(camera1),
          ],
        );
        final controller1 =
            container1.read(filmicStudioControllerProvider.notifier);
        await controller1.connectLiveCamera();
        // Hardware supports Apple Log, so initial auto-connect defaults log on;
        // explicitly toggle it off to verify user preference survives reconnect.
        expect(
          container1.read(filmicStudioControllerProvider).logRecordingEnabled,
          isTrue,
        );
        controller1.toggleLogRecording();
        expect(
          container1.read(filmicStudioControllerProvider).logRecordingEnabled,
          isFalse,
        );

        await selectCalibrationBench(container1);
        controller1
          ..setAvailablePhysicalCameras(_dualCameras)
          ..selectFilmStock(FilmStockId.tungsten800T)
          ..setFramingAspectRatio(FramingAspectRatio.ratio16x9)
          ..setGrainAmount(0.72)
          ..setContrast(1.35)
          ..beginPinchZoom()
          ..updatePinchZoom(1.45)
          ..endPinchZoom()
          ..setPinchZoomMode(PinchZoomMode.steppedStops)
          ..selectCaptureMode(CaptureMode.singleRawDng)
          ..cycleGridMode() // ruleOfThirds -> goldenRatio
          ..setFramingViewMode(FramingViewMode.frameLines)
          ..setOutputResolution(OutputResolution.mp16)
          ..setTabletShutterPlacement(TabletShutterPlacement.leftSide)
          ..setAfTrackingMode(AfTrackingMode.facePriority)
          ..setGpsTaggingMode(GpsTaggingMode.off)
          ..toggleHorizonLevelIndicator()
          ..toggleMiniHistogram()
          ..toggleLiveScopes()
          ..toggleRangefinderHistogram()
          ..selectScopeDisplayMode(ScopeDisplayMode.rgbParadeHistogram)
          ..selectAwbAlgorithm(AwbAlgorithm.whitePatch)
          ..cycleSelfTimer() // off -> sec3
          ..toggleSplitCompare()
          ..setSplitCompareRatio(0.68);
        await controller1.dragExposureBiasByThirdStops(4); // +1.333 EV

        final expectedLevel =
            container1.read(filmicStudioControllerProvider).showLevelIndicator;
        final pinchedFocal =
            container1.read(filmicStudioControllerProvider).lensFocalMm!;
        expect(pinchedFocal, greaterThan(30.0));

        // Capture a photo (temporarily clear self-timer for instant bench capture,
        // then restore sec3), open it in Film Lab, and preview another stock on
        // that photo — the persisted CAMERA look must remain Cinestill 800T!
        controller1
          ..cycleSelfTimer() // sec3 -> sec10
          ..cycleSelfTimer(); // sec10 -> off
        await controller1.triggerShutterCapture();
        controller1
          ..cycleSelfTimer() // off -> sec3
          ..selectWorkspace(WorkspaceTab.darkroom)
          ..openSelectedPhotoInFilmLab();
        expect(
          container1
              .read(filmicStudioControllerProvider)
              .filmLabGradesSelectedPhoto,
          isTrue,
        );
        controller1.selectFilmStock(FilmStockId.classicBw);
        controller1.flushPersistedStudioSettings();
        container1.dispose();

        // Simulate a cold restart with a hardware camera that supports Log:
        // connectLiveCamera must NOT overwrite persisted logRecordingEnabled=false.
        final hardwareCamera = _RecordingBiasAndLogCameraService();
        addTearDown(hardwareCamera.disposeStreams);
        final container2 = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider
                .overrideWithValue(hardwareCamera),
          ],
        );
        addTearDown(container2.dispose);

        final restored = container2.read(filmicStudioControllerProvider);
        expect(restored.activeStockId, FilmStockId.tungsten800T);
        expect(
          restored.activeRecipe.typedFramingMask,
          FramingAspectRatio.ratio16x9,
        );
        expect(restored.activeRecipe.grainAmount, closeTo(0.72, 0.01));
        expect(restored.activeRecipe.contrast, closeTo(1.35, 0.01));
        expect(
          restored.focusExposureHud.exposureBiasEv,
          closeTo(4.0 / 3.0, 0.02),
        );
        expect(restored.lensFocalMm, closeTo(pinchedFocal, 0.05));
        expect(restored.pinchZoomMode, PinchZoomMode.continuous);
        expect(restored.captureMode, CaptureMode.singleRawDng);
        expect(restored.gridMode, ViewfinderGridMode.goldenRatio);
        expect(restored.framingViewMode, FramingViewMode.frameLines);
        expect(restored.outputResolution, OutputResolution.mp16);
        expect(
          restored.tabletShutterPlacement,
          TabletShutterPlacement.leftSide,
        );
        expect(
          restored.focusExposureHud.afTrackingMode,
          AfTrackingMode.facePriority,
        );
        expect(restored.gpsTaggingMode, GpsTaggingMode.off);
        expect(restored.logRecordingEnabled, isFalse);
        expect(restored.showLevelIndicator, expectedLevel);
        expect(restored.showMiniHistogram, isTrue);
        expect(restored.showLiveScopes, isTrue);
        expect(restored.showRangefinderHistogram, isTrue);
        expect(
          restored.scopeDisplayMode,
          ScopeDisplayMode.rgbParadeHistogram,
        );
        expect(restored.awbAlgorithm, AwbAlgorithm.whitePatch);
        expect(restored.selfTimer, SelfTimerDuration.sec3);
        expect(restored.splitCompareEnabled, isTrue);
        expect(restored.splitCompareRatio, closeTo(0.68, 0.01));

        // Connect hardware camera and verify logRecordingEnabled=false,
        // custom pinched lensFocalMm, and hardware exposure bias survive!
        final controller2 =
            container2.read(filmicStudioControllerProvider.notifier);
        await controller2.connectLiveCamera();
        final afterConnect = container2.read(filmicStudioControllerProvider);
        expect(afterConnect.logRecordingEnabled, isFalse);
        expect(afterConnect.lensFocalMm, closeTo(pinchedFocal, 0.05));
        expect(
          hardwareCamera.cameraExposureBiasCalls
              .any((call) => (call.$2 - (4.0 / 3.0)).abs() < 0.05),
          isTrue,
        );
      },
    );

    test(
      'per-frame AE metering folded into the recipe is not a settings change: '
      'streaming frames never rewrite studio_settings.json, real changes do',
      () async {
        final locations = createTestStorageLocations();
        final hardwareCamera = _RecordingBiasAndLogCameraService();
        addTearDown(hardwareCamera.disposeStreams);
        final container = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider
                .overrideWithValue(hardwareCamera),
          ],
        );
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        await controller.connectLiveCamera();
        await controller
            .dragExposureBiasByThirdStops(2); // -0.14 (0 notch) -> +2/3 EV
        await Future<void>.delayed(_ioSettle);
        final settingsFile = File(
          joinStoragePath(
            locations.rollDir,
            StorageConstants.studioSettingsFileName,
          ),
        );
        expect(settingsFile.existsSync(), isTrue);
        final persistedBeforeFrames = settingsFile.readAsStringSync();

        for (var i = 1; i <= _meteringFrameCount; i++) {
          hardwareCamera.previewFramesController.add(
            CapturedRgbCameraFrame(
              width: _meteringFrameWidth,
              height: _meteringFrameHeight,
              rgbBytes: Uint8List(
                _meteringFrameWidth * _meteringFrameHeight * _rgbChannels,
              ),
              sensorExposureTimeNs: _meteringBaseExposureNs * (i + 1),
              sensorIso: _meteringBaseIso * (i + 1),
            ),
          );
          await Future<void>.delayed(_ioSettle);
        }
        final metered = container.read(filmicStudioControllerProvider);
        // The frames really were metered into the live recipe ...
        expect(
          metered.activeRecipe.iso,
          _meteringBaseIso * (_meteringFrameCount + 1),
        );
        // ... without counting as a settings change (no rewrite, no debounce
        // reset, no dirty flag that would make a later restore skip the file).
        expect(settingsFile.readAsStringSync(), persistedBeforeFrames);

        await controller.dragExposureBiasByThirdStops(1);
        await Future<void>.delayed(_ioSettle);
        final persisted =
            jsonDecode(settingsFile.readAsStringSync()) as Map<String, Object?>;
        expect(
          (persisted[StorageConstants.exposureBiasEvKey]! as num).toDouble(),
          closeTo(1.0, orientTestEpsilon),
        );
      },
    );

    test(
      'live hardware AE streaming never double-applies EV in software, '
      'applies residual EV beyond hardware range, and isolates photo-edit EV',
      () async {
        final hardwareCamera = _RecordingBiasAndLogCameraService();
        addTearDown(hardwareCamera.disposeStreams);
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider
                .overrideWithValue(hardwareCamera),
          ],
        );
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        await controller.connectLiveCamera();

        // Swipe to +1.0 EV while live AE camera is streaming (hw range [-3, +3]):
        // activeRecipe & HUD hold +1.0 EV, while effectiveLiveOrCaptureRecipe
        // subtracts the +1.0 EV already applied by hardware AE -> 0.0 residual EV.
        await controller
            .dragExposureBiasByThirdStops(3); // -0.14 (0 notch) -> +1.0 EV
        final liveState = container.read(filmicStudioControllerProvider);
        expect(liveState.isAutoExposure, isTrue);
        expect(liveState.liveCameraStatus, isA<LiveCameraStreaming>());
        expect(liveState.focusExposureHud.exposureBiasEv, closeTo(1.0, 0.01));
        expect(liveState.activeRecipe.exposureCompensation, closeTo(1.0, 0.01));
        expect(
          liveState.effectiveLiveOrCaptureRecipe.exposureCompensation,
          closeTo(0.0, orientTestEpsilon),
        );

        // Beyond hardware max (+3.0 EV), e.g. +3.75 EV via Film Lab slider:
        // hardware takes +3.0 EV and software applies only the +0.75 EV residual.
        controller.setExposureCompensation(3.75);
        final beyondRangeState = container.read(filmicStudioControllerProvider);
        expect(
          beyondRangeState.effectiveLiveOrCaptureRecipe.exposureCompensation,
          closeTo(0.75, 0.01),
        );

        // On Calibration Bench or without hardware EV range, full software EV applies.
        final benchEquivalent = beyondRangeState.copyWith(
          feedSourceMode: CameraFeedSourceMode.calibrationBench,
        );
        expect(
          benchEquivalent.effectiveLiveOrCaptureRecipe.exposureCompensation,
          closeTo(3.75, 0.01),
        );
        final webcamEquivalent = beyondRangeState.copyWith(
          hardwareCapabilities: const HardwareCameraCapabilities(
            hasCameraHardware: true,
            supportsRawSensor: false,
            deviceMake: 'Generic',
            deviceModel: 'USB Webcam',
            cfaPattern: 'NONE',
            sensorWidth: 1920,
            sensorHeight: 1080,
            lensFacing: CameraLensFacing.front,
            sensorOrientation: SensorMountOrientation.deg0,
            rawResolutionMode: RawResolutionMode.none,
          ),
        );
        expect(
          webcamEquivalent.effectiveLiveOrCaptureRecipe.exposureCompensation,
          closeTo(3.75, 0.01),
        );

        // Editing a captured photo in Film Lab must NOT disturb live camera EV bias.
        await selectCalibrationBench(container);
        controller.setExposureCompensation(0.5);
        await controller.triggerShutterCapture();
        controller
          ..selectWorkspace(WorkspaceTab.darkroom)
          ..openSelectedPhotoInFilmLab();
        hardwareCamera.cameraExposureBiasCalls.clear();
        controller.setExposureCompensation(-1.5);
        final editingState = container.read(filmicStudioControllerProvider);
        expect(editingState.filmLabGradesSelectedPhoto, isTrue);
        expect(
          editingState.effectiveLiveOrCaptureRecipe.exposureCompensation,
          closeTo(-1.5, 0.01),
        );
        expect(
          editingState.focusExposureHud.exposureBiasEv,
          closeTo(0.5, 0.01),
        );
        expect(hardwareCamera.cameraExposureBiasCalls, isEmpty);
      },
    );

    test(
      'rapid EV drags coalesce in-flight hardware setExposureBias calls and '
      'no-op once clamped at the +/-3.0 EV rail',
      () async {
        final hardwareCamera = _RecordingBiasAndLogCameraService();
        addTearDown(hardwareCamera.disposeStreams);
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider
                .overrideWithValue(hardwareCamera),
          ],
        );
        final controller = container
            .read(filmicStudioControllerProvider.notifier)
          ..selectFilmStock(FilmStockId.standard);
        await controller.connectLiveCamera();
        await Future<void>.delayed(Duration.zero);
        hardwareCamera.cameraExposureBiasCalls.clear();

        // Hold the first native setExposureBias call in flight while 4 more arrive.
        final gate = Completer<void>();
        hardwareCamera.exposureBiasGate = gate;
        final f1 = controller.dragExposureBiasByThirdStops(1); // +1/3
        final f2 = controller.dragExposureBiasByThirdStops(1); // +2/3
        final f3 = controller.dragExposureBiasByThirdStops(1); // +1.0
        final f4 = controller.dragExposureBiasByThirdStops(2); // +5/3
        final f5 = controller.dragExposureBiasByThirdStops(4); // +3.0 (rail)
        expect(hardwareCamera.cameraExposureBiasCalls.length, 1);
        expect(hardwareCamera.cameraExposureBiasCalls.first.$2,
            closeTo(1.0 / 3.0, 0.01));

        hardwareCamera.exposureBiasGate = null;
        gate.complete();
        await Future.wait(<Future<void>>[f1, f2, f3, f4, f5]);

        // Only the initial call (+1/3) and the coalesced final target (+3.0) ran!
        expect(hardwareCamera.cameraExposureBiasCalls.length, 2);
        expect(
            hardwareCamera.cameraExposureBiasCalls.last.$2, closeTo(3.0, 0.01));

        // Dragging further past +3.0 EV is a clean no-op with zero channel calls.
        hardwareCamera.cameraExposureBiasCalls.clear();
        await controller.dragExposureBiasByThirdStops(3);
        expect(hardwareCamera.cameraExposureBiasCalls, isEmpty);
      },
    );
  });
}
