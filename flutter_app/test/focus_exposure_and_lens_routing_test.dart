import 'package:filmic_flutter/main.dart' hide GravitySource, GravityVector;
import 'package:filmic_flutter/src/services/cross_platform_camera_service.dart';
import 'package:filmic_flutter/src/services/haptic_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

/// Recording fake [CrossPlatformCameraService] for verifying S3 physical lens routing
/// and S5 focus/exposure HAL calls end-to-end.
class _RecordingCameraService extends CrossPlatformCameraService {
  final List<String> selectedCameraIds = <String>[];
  final List<Map<String, num>> focusMeteringCalls = <Map<String, num>>[];
  final List<double> exposureBiasCalls = <double>[];
  final List<bool> aeAfLockCalls = <bool>[];
  final List<double> manualFocusCalls = <double>[];
  final List<Map<String, int>> manualExposureCalls = <Map<String, int>>[];

  HardwareCameraCapabilities capabilitiesToReturn =
      const HardwareCameraCapabilities(
    hasCameraHardware: true,
    supportsRawSensor: true,
    cameraId: '0',
    deviceMake: 'Google',
    deviceModel: 'Pixel 9 Pro',
    cfaPattern: 'RGGB',
    sensorWidth: 4000,
    sensorHeight: 3000,
    lensFacing: CameraLensFacing.back,
    sensorOrientation: SensorMountOrientation.deg90,
    rawResolutionMode: RawResolutionMode.maximumResolution,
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
      stepEv: 0.333333,
    ),
    exposureTimeRangeNs: ExposureTimeRange(
      minNs: 125000,
      maxNs: 1000000000,
    ),
    isoRange: IsoRange(minIso: 50, maxIso: 6400),
  );

  @override
  HardwareCameraCapabilities get capabilities => capabilitiesToReturn;

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async =>
      capabilitiesToReturn;

  @override
  Future<bool> selectPhysicalCamera(String cameraId) async {
    selectedCameraIds.add(cameraId);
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
  }) async {
    focusMeteringCalls.add(<String, num>{
      'normX': normX,
      'normY': normY,
      'sensorLeft': sensorLeft,
      'sensorTop': sensorTop,
      'sensorRight': sensorRight,
      'sensorBottom': sensorBottom,
    });
    return true;
  }

  @override
  Future<bool> setExposureBias(double evStops) async {
    exposureBiasCalls.add(evStops);
    return true;
  }

  @override
  Future<bool> setAeAfLock({required bool locked}) async {
    aeAfLockCalls.add(locked);
    return true;
  }

  @override
  Future<bool> setManualFocus({required double focusDioptersOrNorm}) async {
    manualFocusCalls.add(focusDioptersOrNorm);
    return true;
  }

  @override
  Future<bool> setManualExposure({
    required int exposureTimeNs,
    required int iso,
  }) async {
    manualExposureCalls.add(<String, int>{
      'exposureTimeNs': exposureTimeNs,
      'iso': iso,
    });
    return true;
  }
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    FilmicHapticService.instance.clearHistory();
  });

  group('S3 Live Stream Physical Camera Routing & Pinch Step', () {
    testWidgets(
      'selecting or pinching across focal lengths calls selectPhysicalCamera with routed camera ID and steps through reachable focals',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(430, 932));
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final cameraService = _RecordingCameraService();
        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[
              storageOverride(locations),
              crossPlatformCameraServiceProvider.overrideWithValue(
                cameraService,
              ),
            ],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final element = tester.element(find.byType(FilmicCameraApp));
        final container = ProviderScope.containerOf(element);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        // Configure 3 physical cameras: ultrawide 14mm ('cam_uw'), main 24mm ('cam_main'), tele 85mm ('cam_tele').
        controller.setAvailablePhysicalCameras(const <PhysicalCamera>[
          PhysicalCamera(
            cameraId: 'cam_uw',
            focalLengthMm: 2.2,
            sensorWidthMm: 5.6,
            sensorHeightMm: 4.2,
            pixelWidth: 4000,
            pixelHeight: 3000,
          ),
          PhysicalCamera(
            cameraId: 'cam_main',
            focalLengthMm: 6.8,
            sensorWidthMm: 9.8,
            sensorHeightMm: 7.35,
            pixelWidth: 8000,
            pixelHeight: 6000,
          ),
          PhysicalCamera(
            cameraId: 'cam_tele',
            focalLengthMm: 14.0,
            sensorWidthMm: 5.6,
            sensorHeightMm: 4.2,
            pixelWidth: 4000,
            pixelHeight: 3000,
          ),
        ]);
        await tester.pump();

        await controller.selectLensPresetWithRouting(FocalLensPreset.street28mm);
        await tester.pump();
        expect(cameraService.selectedCameraIds, contains('cam_main'));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .activePhysicalCameraId,
          equals('cam_main'),
        );

        // Pinch in (scale > 1.15) steps from 28mm -> 35mm.
        await controller.pinchStepFocalLens(1.30);
        expect(
          container.read(filmicStudioControllerProvider).lensPreset,
          equals(FocalLensPreset.reportage35mm),
        );

        await controller.selectLensPresetWithRouting(
          FocalLensPreset.portrait85mm,
        );
        await tester.pump();
        expect(cameraService.selectedCameraIds.last, equals('cam_tele'));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .activePhysicalCameraId,
          equals('cam_tele'),
        );

        // Pinch out (scale < 0.85) steps from 85mm back down to 50mm ('cam_main').
        await controller.pinchStepFocalLens(0.75);
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).lensPreset,
          equals(FocalLensPreset.standard50mm),
        );
        expect(cameraService.selectedCameraIds.last, equals('cam_main'));
      },
    );
  });

  group('S5 Tap Focus+Meter Reticle, Vertical EV Drag, and Long-Press AE·AF L', () {
    testWidgets(
      'tapping viewfinder places reticle mapped via Rust mapViewPointToSensor, vertical drag steps EV in 1/3 stops within ±3 EV, and long-press engages AE·AF L badge',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(430, 932));
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final cameraService = _RecordingCameraService();
        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[
              storageOverride(locations),
              crossPlatformCameraServiceProvider.overrideWithValue(
                cameraService,
              ),
            ],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final element = tester.element(find.byType(FilmicCameraApp));
        final container = ProviderScope.containerOf(element);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        expect(
          find.byKey(const Key('focus_exposure_hud_overlay')),
          findsOneWidget,
        );
        expect(find.byKey(const Key('viewfinder_focus_reticle')), findsNothing);

        // Tap inside the viewfinder gesture area to place focus+meter reticle.
        final gestureArea = find.byKey(
          const Key('focus_exposure_hud_gesture_area'),
        );
        await tester.tapAt(tester.getCenter(gestureArea));
        await tester.pump();

        expect(
          find.byKey(const Key('viewfinder_focus_reticle')),
          findsOneWidget,
        );
        expect(cameraService.focusMeteringCalls, isNotEmpty);
        final mappedCall = cameraService.focusMeteringCalls.last;
        expect(mappedCall['normX'], closeTo(0.5, 0.05));
        expect(mappedCall['normY'], closeTo(0.5, 0.05));
        expect(
          mappedCall['sensorRight']!,
          greaterThan(mappedCall['sensorLeft']!),
        );
        expect(
          mappedCall['sensorBottom']!,
          greaterThan(mappedCall['sensorTop']!),
        );

        // Drag vertically to step EV in 1/3 stops and verify clamping at ±3.0 EV.
        await controller.dragExposureBiasByThirdStops(2);
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .exposureBiasEv,
          closeTo(2.0 / 3.0, 1e-3),
        );
        expect(cameraService.exposureBiasCalls.last, closeTo(2.0 / 3.0, 1e-3));

        await controller.dragExposureBiasByThirdStops(20);
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .exposureBiasEv,
          equals(3.0),
        );

        await controller.dragExposureBiasByThirdStops(-30);
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .exposureBiasEv,
          equals(-3.0),
        );

        // Long-press engages AE·AF L lock badge.
        expect(
          find.byKey(const Key('viewfinder_ae_af_lock_badge')),
          findsNothing,
        );
        await tester.longPressAt(tester.getCenter(gestureArea));
        await tester.pump();

        expect(
          find.byKey(const Key('viewfinder_ae_af_lock_badge')),
          findsOneWidget,
        );
        expect(find.text('AE·AF L'), findsOneWidget);
        expect(cameraService.aeAfLockCalls.last, isTrue);
      },
    );
  });

  group('S5 MF Dial Focus Loupe (5×/10×) & Zone Focusing (Hyperfocal)', () {
    testWidgets(
      'turning MF dial shows focus loupe (5×/10×) and zone focus DoF badge, releasing hides loupe, and double-tapping snaps to hyperfocal',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(430, 932));
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final cameraService = _RecordingCameraService();
        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[
              storageOverride(locations),
              crossPlatformCameraServiceProvider.overrideWithValue(
                cameraService,
              ),
            ],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final element = tester.element(find.byType(FilmicCameraApp));
        final container = ProviderScope.containerOf(element);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        expect(
          find.byKey(const Key('viewfinder_focus_loupe_overlay')),
          findsNothing,
        );

        // Turning MF dial shows 5× Focus Loupe and Zone Focus DoF badge.
        await controller.setManualFocusWithLoupe(1.5);
        await tester.pump();

        expect(
          find.byKey(const Key('viewfinder_focus_loupe_overlay')),
          findsOneWidget,
        );
        expect(find.text('5× PEAK'), findsOneWidget);
        expect(
          find.byKey(const Key('zone_focus_dof_badge')),
          findsOneWidget,
        );
        expect(
          find.textContaining('sharp '),
          findsOneWidget,
        );
        expect(cameraService.manualFocusCalls.last, closeTo(1.0 / 1.5, 1e-3));

        // Toggle 5× -> 10× loupe magnification.
        await tester.tap(
          find.byKey(const Key('toggle_focus_loupe_magnification_button')),
        );
        await tester.pump();
        expect(find.text('10× PEAK'), findsOneWidget);

        // Releasing MF gesture hides the focus loupe.
        controller.endManualFocusGesture();
        await tester.pump();
        expect(
          find.byKey(const Key('viewfinder_focus_loupe_overlay')),
          findsNothing,
        );

        // Double-tap on Zone Focus DoF badge snaps focus to hyperfocal distance.
        final dofBadge = find.byKey(const Key('zone_focus_dof_badge'));
        await tester.tap(dofBadge);
        await tester.pump(const Duration(milliseconds: 50));
        await tester.tap(dofBadge);
        await tester.pumpAndSettle();

        final stateAfterSnap = container.read(filmicStudioControllerProvider);
        expect(
          stateAfterSnap.focusDistanceM,
          closeTo(
            stateAfterSnap.focusExposureHud.dofZone.hyperfocalDistanceM,
            0.05,
          ),
        );
        expect(
          stateAfterSnap.focusExposureHud.dofZone.farLimitM.isInfinite,
          isTrue,
        );
      },
    );
  });

  group('S5 SS/ISO Sensor Control & Camera Shake Hint', () {
    testWidgets(
      'slow shutter (1/15 at 50mm) + gyro motion displays viewfinder_shake_hint_badge, and holding still hides it',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(430, 932));
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final cameraService = _RecordingCameraService();
        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[
              storageOverride(locations),
              crossPlatformCameraServiceProvider.overrideWithValue(
                cameraService,
              ),
            ],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final element = tester.element(find.byType(FilmicCameraApp));
        final container = ProviderScope.containerOf(element);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        await controller.selectLensPresetWithRouting(
          FocalLensPreset.standard50mm,
        );
        await controller.setManualSensorExposure(
          shutterDenominator: 15,
          iso: 400,
        );
        await tester.pump();

        expect(cameraService.manualExposureCalls, isNotEmpty);
        expect(cameraService.manualExposureCalls.last['iso'], equals(400));

        // Gyro still (0.0 rad/s) -> no shake warning badge.
        expect(
          find.byKey(const Key('viewfinder_shake_hint_badge')),
          findsNothing,
        );

        // Gyro motion active (0.35 rad/s) with 1/15s > 1/(2*50)=1/100s -> shows shake badge.
        controller.updateGyroMotion(0.35);
        await tester.pump();

        expect(
          find.byKey(const Key('viewfinder_shake_hint_badge')),
          findsOneWidget,
        );

        // Holding still (0.02 rad/s) hides the shake badge.
        controller.updateGyroMotion(0.02);
        await tester.pump();

        expect(
          find.byKey(const Key('viewfinder_shake_hint_badge')),
          findsNothing,
        );
      },
    );
  });

  group('S5 Darkroom 1:1 Loupe', () {
    testWidgets(
      'press-and-hold in Darkroom shows darkroom_one_to_one_loupe_overlay and releasing hides it',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(430, 932));
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[storageOverride(locations)],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final element = tester.element(find.byType(FilmicCameraApp));
        final container = ProviderScope.containerOf(element);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        await controller.triggerShutterCapture();
        await tester.pump();

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump();

        expect(
          find.byKey(const Key('darkroom_one_to_one_loupe_overlay')),
          findsNothing,
        );

        final darkroomDetector = find.byKey(
          const Key('darkroom_loupe_gesture_detector'),
        );
        expect(darkroomDetector, findsOneWidget);

        // Press and hold on the Darkroom preview canvas.
        final gesture = await tester.startGesture(
          tester.getCenter(darkroomDetector),
        );
        await tester.pump(const Duration(milliseconds: 600));

        expect(
          find.byKey(const Key('darkroom_one_to_one_loupe_overlay')),
          findsOneWidget,
        );
        expect(find.text('1:1 100%'), findsOneWidget);

        // Release finger -> hides the 1:1 loupe.
        await gesture.up();
        await tester.pump();

        expect(
          find.byKey(const Key('darkroom_one_to_one_loupe_overlay')),
          findsNothing,
        );
      },
    );
  });
}
