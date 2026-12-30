import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'smooth_lens_routing_and_frame_tag_test.dart' hide main;
import 'test_support.dart';

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Multi-Lens Frame Tagging, Capture Crop Parity & Optical AF Tracking', () {
    testWidgets(
      '11. FilmLabWorkspace forwards effectiveViewfinderCropFactor and streamingCameraEquivalentFocalMm into ViewfinderCanvas during cross-lens switches',
      (tester) async {
        final cameraService = ControllableCameraService();
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.setAvailablePhysicalCameras(flagshipThreeCameras);

        final labMain2x = container
            .read(filmicStudioControllerProvider)
            .focalStops
            .firstWhere(
              (s) => s.physicalCameraId == 'cam_main' && s.cropFactor > 1.0,
            );
        final labTeleNative = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera('cam_tele3x')!;

        await controller.selectFocalStopWithRouting(labMain2x);
        controller.selectWorkspace(WorkspaceTab.filmLab);

        final teleGate = Completer<bool>();
        cameraService.switchGatesByCameraId['cam_tele3x'] = teleGate;
        final switchFuture = controller.selectFocalStopWithRouting(
          labTeleNative,
        );

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: FilmLabWorkspace())),
          ),
        );
        await tester.pump();

        final inFlightCanvas = tester.widget<ViewfinderCanvas>(
          find.byType(ViewfinderCanvas),
        );
        final mainEquivMm = container
            .read(filmicStudioControllerProvider)
            .equivalentFocalMmForCamera('cam_main')!;
        expect(
          inFlightCanvas.streamingSensorEquivalentFocalMm,
          closeTo(mainEquivMm, 1e-3),
        );
        expect(inFlightCanvas.cropFactor, greaterThan(2.5));

        teleGate.complete(true);
        await switchFuture;
        await tester.pumpAndSettle();

        final settledCanvas = tester.widget<ViewfinderCanvas>(
          find.byType(ViewfinderCanvas),
        );
        final teleEquivMm = container
            .read(filmicStudioControllerProvider)
            .equivalentFocalMmForCamera('cam_tele3x')!;
        expect(
          settledCanvas.streamingSensorEquivalentFocalMm,
          closeTo(teleEquivMm, 1e-3),
        );
        expect(settledCanvas.cropFactor, lessThan(1.3));
        await cameraService.previewFramesController.close();
      },
    );

    test(
      '12. Hardware frame cameraId tagging holds displayedViewfinderSensorEquivalentFocalMm and displayedViewfinderCropFactor on outgoing sensor until new camera frame arrives',
      () async {
        final cameraService = ControllableCameraService();
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.setAvailablePhysicalCameras(flagshipThreeCameras);
        await controller.connectLiveCamera();
        controller.setAvailablePhysicalCameras(flagshipThreeCameras);

        final mainNative = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera('cam_main')!;
        final teleNative = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera('cam_tele3x')!;

        await controller.selectFocalStopWithRouting(mainNative);
        final brightRgb = Uint8List.fromList(
          List<int>.filled(16 * 12 * 3, 180),
        );
        cameraService.previewFramesController.add(
          CapturedRgbCameraFrame(
            width: 16,
            height: 12,
            rgbBytes: brightRgb,
            cameraId: 'cam_main',
          ),
        );
        await Future<void>.delayed(const Duration(milliseconds: 50));

        final onMain = container.read(filmicStudioControllerProvider);
        expect(onMain.liveFrameCameraId, equals('cam_main'));
        expect(
          onMain.displayedViewfinderSensorEquivalentFocalMm,
          closeTo(mainNative.equivalentFocalMm, 1e-3),
        );

        // Switch hardware to 'cam_tele3x' BEFORE 'cam_tele3x' emits its first frame:
        // displayedViewfinder* MUST remain anchored to 'cam_main' so 'cam_main' frame
        // zooms IN toward tele focal rather than un-zooming back to 1.0x!
        await controller.selectFocalStopWithRouting(teleNative);
        final postSwitchPreFrame = container.read(
          filmicStudioControllerProvider,
        );
        expect(
          postSwitchPreFrame.focusExposureHud.activePhysicalCameraId,
          equals('cam_tele3x'),
        );
        expect(postSwitchPreFrame.liveFrameCameraId, equals('cam_main'));
        expect(
          postSwitchPreFrame.displayedViewfinderSensorEquivalentFocalMm,
          closeTo(mainNative.equivalentFocalMm, 1e-3),
        );
        expect(
          postSwitchPreFrame.displayedViewfinderCropFactor,
          closeTo(
            teleNative.framedFocalMm / mainNative.equivalentFocalMm,
            1e-3,
          ),
        );

        // Now 'cam_tele3x' delivers its first frame: displayedViewfinder* rebases atomically!
        cameraService.previewFramesController.add(
          CapturedRgbCameraFrame(
            width: 16,
            height: 12,
            rgbBytes: brightRgb,
            cameraId: 'cam_tele3x',
          ),
        );
        await Future<void>.delayed(const Duration(milliseconds: 50));

        final postFirstTeleFrame = container.read(
          filmicStudioControllerProvider,
        );
        expect(postFirstTeleFrame.liveFrameCameraId, equals('cam_tele3x'));
        expect(
          postFirstTeleFrame.displayedViewfinderSensorEquivalentFocalMm,
          closeTo(teleNative.equivalentFocalMm, 1e-3),
        );
        expect(
          postFirstTeleFrame.displayedViewfinderCropFactor,
          closeTo(teleNative.cropFactor, 1e-3),
        );

        await cameraService.previewFramesController.close();
      },
    );

    test(
      '13. Hardware capture payload cameraId resolves matching cropFactor and apertureF across JPEG finishing and CapturedFrameRecord',
      () async {
        final tempDir = Directory.systemTemp.createTempSync(
          'filmic_mid_switch_capture_',
        );
        addTearDown(() => tempDir.deleteSync(recursive: true));
        final locations = createTestStorageLocations();
        final cameraService = ControllableCameraService()
          ..capabilitiesToReturn = const HardwareCameraCapabilities(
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
            physicalCameras: <PhysicalCameraSpec>[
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
                cameraId: 'cam_tele3x',
                lensFacing: CameraLensFacing.back,
                focalLengthMm: 12.5,
                sensorWidthMm: 5.6,
                sensorHeightMm: 4.2,
                pixelWidth: 4000,
                pixelHeight: 3000,
                equivalentFocalMm: 77.3,
                apertureFNumber: 2.8,
              ),
            ],
          );
        final container = createTestContainer(
          locations: locations,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        final bridge = container.read(filmicBridgeServiceProvider);

        await controller.connectLiveCamera();

        final mainNative = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera('cam_main')!;
        final teleNative = container
            .read(filmicStudioControllerProvider)
            .nativeStopForCamera('cam_tele3x')!;

        // Simulate user targeting teleNative (~77mm, 1.0x on cam_tele3x, f/2.8),
        // while the hardware capture payload actually comes from cam_main (~24mm, f/1.78)
        // during a fast mid-switch shutter release.
        await controller.selectFocalStopWithRouting(teleNative);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .effectiveViewfinderCropFactor,
          closeTo(1.0, 1e-3),
        );

        final dngBytes = bridge.exportSyntheticDng(
          scene: SyntheticScenePreset.colorCheckerStudio,
          width: 320,
          height: 240,
          iso: 200,
          shutterSpeedS: 1 / 125,
          focusDistanceM: 2.0,
        );
        final dngFile = File('${tempDir.path}/mid_switch.dng')
          ..writeAsBytesSync(dngBytes);

        cameraService.stillPayloadToReturn = HardwareCameraPhotoPayload(
          tier: HardwareCameraCaptureTier.hardwareRaw16Dng,
          width: 320,
          height: 240,
          deviceMake: 'Apple',
          deviceModel: 'iPhone 16 Pro',
          cameraId: 'cam_main',
          negatives: <CapturedNegative>[
            FileNegative(path: dngFile.path, kind: NegativeKind.dng),
          ],
          sensorOrientation: SensorMountOrientation.deg0,
          lensFacing: CameraLensFacing.back,
        );

        controller.selectCaptureMode(CaptureMode.singleRawDng);
        await controller.triggerShutterCapture();
        for (var i = 0; i < 60; i++) {
          final st = container.read(filmicStudioControllerProvider);
          if (st.inFlightCaptureFrameId == null &&
              st.captureStatus is! CaptureStatusInProgress) {
            break;
          }
          await Future<void>.delayed(const Duration(milliseconds: 15));
        }

        final stateAfter = container.read(filmicStudioControllerProvider);
        expect(stateAfter.capturedRoll, hasLength(1));
        final record = stateAfter.capturedRoll.first;
        final expectedResolvedCrop =
            (teleNative.framedFocalMm / mainNative.equivalentFocalMm).clamp(
              LayoutConstants.unscaledCropFactor,
              LayoutConstants.maxViewfinderCropScale,
            );
        expect(record.cropFactor, closeTo(expectedResolvedCrop, 1e-3));
        expect(record.lensFocalMm, closeTo(teleNative.framedFocalMm, 1e-2));
        expect(record.lensApertureF, closeTo(1.78, 1e-3));
        expect(
          record.developed.width,
          lessThan(320),
          reason: 'Developed JPEG must be cropped by resolvedCropFactor',
        );

        await cameraService.previewFramesController.close();
      },
    );

    test(
      '14. Optical transitions un-green an active tap reticle and re-lock it green; a tap holds focus with tracking off and hands over to continuous AF with tracking on',
      () async {
        final cameraService = ControllableCameraService();
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.connectLiveCamera();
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

        await controller.selectFocalStopWithRouting(mainNative);
        await controller.tapFocusAndMeterAt(const Offset(0.42, 0.38));

        var hud = container
            .read(filmicStudioControllerProvider)
            .focusExposureHud;
        expect(hud.afLocked, isTrue);
        expect(hud.hardwareAfState, equals(HardwareAfState.focusedLocked));

        // 1. Switch lens stop (24mm -> 48mm): immediately un-greens to activeScan,
        // then re-locks green after lensCropTransitionDurationMs (220ms).
        cameraService.callLog.clear();
        await controller.selectFocalStopWithRouting(main2x);
        hud = container.read(filmicStudioControllerProvider).focusExposureHud;
        expect(hud.afLocked, isFalse);
        expect(hud.hardwareAfState, equals(HardwareAfState.activeScan));
        expect(hud.focusReticleNormalized, equals(const Offset(0.42, 0.38)));

        await Future<void>.delayed(
          const Duration(
            milliseconds: LayoutConstants.lensCropTransitionDurationMs + 40,
          ),
        );
        hud = container.read(filmicStudioControllerProvider).focusExposureHud;
        expect(hud.afLocked, isTrue);
        expect(hud.hardwareAfState, equals(HardwareAfState.focusedLocked));
        expect(
          cameraService.callLog,
          contains('setFocusMeteringPoint:continuous=false'),
        );

        // With AfTrackingMode.off (default), optical re-convergence keeps discrete
        // single-shot AF & spot-AE locked past afTapSingleShotHoldMs (1800ms) (`Bug E2`).
        await Future<void>.delayed(
          const Duration(
            milliseconds: LayoutConstants.afTapSingleShotHoldMs + 40,
          ),
        );
        expect(
          cameraService.callLog,
          isNot(contains('setFocusMeteringPoint:continuous=true')),
        );
        expect(
          cameraService.callLog.last,
          equals('setFocusMeteringPoint:continuous=false'),
        );

        // 2. With subject tracking enabled (`AfTrackingMode.facePriority`), endPinchZoom
        // un-greens, re-locks green in single-shot mode at 220ms, and transitions to CAF at 1800ms:
        await controller.setAfTrackingMode(AfTrackingMode.facePriority);
        cameraService.callLog.clear();
        controller.beginPinchZoom();
        controller.updatePinchZoom(1.25);
        controller.endPinchZoom();
        hud = container.read(filmicStudioControllerProvider).focusExposureHud;
        expect(hud.afLocked, isFalse);
        expect(hud.hardwareAfState, equals(HardwareAfState.activeScan));

        await Future<void>.delayed(
          const Duration(
            milliseconds: LayoutConstants.lensCropTransitionDurationMs + 40,
          ),
        );
        hud = container.read(filmicStudioControllerProvider).focusExposureHud;
        expect(hud.afLocked, isTrue);
        expect(hud.hardwareAfState, equals(HardwareAfState.focusedLocked));
        expect(
          cameraService.callLog,
          contains('setFocusMeteringPoint:continuous=false'),
        );

        await Future<void>.delayed(
          const Duration(
            milliseconds: LayoutConstants.afTapSingleShotHoldMs + 40,
          ),
        );
        expect(
          cameraService.callLog.last,
          equals('setFocusMeteringPoint:continuous=true'),
        );

        // 3. With subject tracking on, a converged tap still hands over to
        // continuous AF so focus can follow the tracked subject.
        await controller.setAfTrackingMode(AfTrackingMode.facePriority);
        cameraService.callLog.clear();
        await controller.tapFocusAndMeterAt(const Offset(0.42, 0.38));
        await Future<void>.delayed(
          const Duration(
            milliseconds: LayoutConstants.afTapSingleShotHoldMs + 40,
          ),
        );
        expect(
          cameraService.callLog,
          contains('setFocusMeteringPoint:continuous=true'),
        );

        await cameraService.previewFramesController.close();
      },
    );

    test(
      '15. Tapping a small off-center foreground object locks onto 1.2m foreground depth, scales sensor AF box by 1/cropFactor, and preserves foreground distance under AF tracking',
      () async {
        final cameraService = ControllableCameraService();
        final container = createTestContainer(
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(cameraService),
          ],
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        controller.setAvailablePhysicalCameras(flagshipThreeCameras);
        await controller.setAfTrackingMode(AfTrackingMode.faceAndObject);
        controller.selectScenePreset(SyntheticScenePreset.neonNightStreet);

        // Tap on the small left foreground neon sign at (0.22, 0.30) at 1.0x zoom (24mm):
        await controller.tapFocusAndMeterAt(const Offset(0.22, 0.30));
        var state = container.read(filmicStudioControllerProvider);
        final unzoomedRegion = state.focusExposureHud.lastMappedSensorRegion!;
        final unzoomedWidthPx = unzoomedRegion.right - unzoomedRegion.left;
        expect(
          state.focusDistanceM,
          closeTo(1.2, 1e-3),
          reason:
              'Small foreground neon sign at (0.22, 0.30) must focus at 1.2m foreground plane, not 2.5m/4.5m background',
        );
        expect(state.focusExposureHud.halFocusDistanceM, closeTo(1.2, 1e-3));

        // Zoom to 48mm (2.0x cropFactor on 24mm main camera) and tap the foreground glass sphere in MonochromeStillLife:
        controller.selectScenePreset(SyntheticScenePreset.monochromeStillLife);
        final main2x = state.focalStops.firstWhere(
          (s) => s.physicalCameraId == 'cam_main' && s.cropFactor > 1.0,
        );
        await controller.selectFocalStopWithRouting(main2x);
        await controller.tapFocusAndMeterAt(const Offset(0.64, 0.58));
        state = container.read(filmicStudioControllerProvider);
        final zoomedRegion = state.focusExposureHud.lastMappedSensorRegion!;
        final zoomedWidthPx = zoomedRegion.right - zoomedRegion.left;
        expect(
          zoomedWidthPx,
          lessThan((unzoomedWidthPx * 0.65).round()),
          reason:
              'Zoomed 2x sensor AF metering box must shrink proportionally (1/cropFactor) to stay pinpoint on small foreground objects',
        );
        expect(state.focusDistanceM, closeTo(1.2, 1e-3));
        expect(state.focusExposureHud.halFocusDistanceM, closeTo(1.2, 1e-3));

        // Switch to live camera with hardware diopters (0.5 diopters = 2.0 m) and no tap reticle:
        // both smart default AF (AfTrackingMode.off) and untapped FacePriority must preserve
        // hardware diopter focus distance (2.0 m) rather than overwriting with heuristic distance.
        await controller.clearTapFocusReticle();
        await controller.connectLiveCamera();
        await controller.setAfTrackingMode(AfTrackingMode.off);
        final rgb16 = Uint8List(16 * 16 * 3)..fillRange(0, 16 * 16 * 3, 128);
        cameraService.previewFramesController.add(
          CapturedRgbCameraFrame(
            width: 16,
            height: 16,
            rgbBytes: rgb16,
            sensorFocusDistanceDiopters: 0.5,
            hardwareAfState: HardwareAfState.passiveFocused,
            detectedFaces: const <HardwareFaceRect>[
              HardwareFaceRect(
                centerXNorm: 0.50,
                centerYNorm: 0.44,
                widthNorm: 0.34,
                heightNorm: 0.34,
                confidence: 0.95,
              ),
            ],
          ),
        );
        await Future<void>.delayed(Duration.zero);
        state = container.read(filmicStudioControllerProvider);
        expect(state.focusExposureHud.focusReticleNormalized, isNull);
        expect(state.focusDistanceM, closeTo(2.0, 1e-3));
        expect(state.focusExposureHud.halFocusDistanceM, closeTo(2.0, 1e-3));

        await controller.setAfTrackingMode(AfTrackingMode.facePriority);
        cameraService.previewFramesController.add(
          CapturedRgbCameraFrame(
            width: 16,
            height: 16,
            rgbBytes: rgb16,
            sensorFocusDistanceDiopters: 0.5,
            hardwareAfState: HardwareAfState.passiveFocused,
            detectedFaces: const <HardwareFaceRect>[
              HardwareFaceRect(
                centerXNorm: 0.50,
                centerYNorm: 0.44,
                widthNorm: 0.34,
                heightNorm: 0.34,
                confidence: 0.95,
              ),
            ],
          ),
        );
        await Future<void>.delayed(Duration.zero);
        state = container.read(filmicStudioControllerProvider);
        expect(state.focusExposureHud.focusReticleNormalized, isNull);
        expect(state.focusExposureHud.trackedSubject?.trackingLocked, isTrue);
        expect(state.focusDistanceM, closeTo(2.0, 1e-3));
        expect(state.focusExposureHud.halFocusDistanceM, closeTo(2.0, 1e-3));

        await cameraService.previewFramesController.close();
      },
    );
  });
}
