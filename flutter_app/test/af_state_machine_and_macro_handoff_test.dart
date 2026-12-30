import 'dart:async';

import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/theme/filmic_colors.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_overlay.dart';
import 'package:filmic/src/rust/scopes.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  const channel = MethodChannel(HardwareCameraChannelName.methods);

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    installDefaultMockCameraChannel();
  });

  group('AF State Machine, Reticle Fade & Macro Multi-Camera Auto-Handoff', () {
    test(
      'AF state machine: scanning on tap down, green on convergence, amber on failure, un-green on scan/diopter shift/pan/lens switch',
      () async {
        var now = DateTime.utc(2026, 11, 7, 10, 0, 0);
        var focusCallShouldConverge = true;
        Completer<bool>? pendingFocusGate;
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(channel, (call) async {
              if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
                return <String, Object?>{
                  HardwareCameraKey.hasCameraHardware: true,
                  HardwareCameraKey.supportsRawSensor: true,
                  HardwareCameraKey.cameraId: '0',
                  HardwareCameraKey.deviceMake: 'Google',
                  HardwareCameraKey.deviceModel: 'Pixel 9 Pro',
                  HardwareCameraKey.cfaPattern: 'RGGB',
                  HardwareCameraKey.sensorWidth: 4000,
                  HardwareCameraKey.sensorHeight: 3000,
                  HardwareCameraKey.lensFacing: 'back',
                  HardwareCameraKey.sensorOrientationDegrees: 90,
                  HardwareCameraKey.rawResolutionMode: 'standard',
                  HardwareCameraKey.supportsFocusRegions: true,
                  HardwareCameraKey.supportsExposureRegions: true,
                  HardwareCameraKey.supportsAeLock: true,
                  HardwareCameraKey.supportsAfLock: true,
                };
              }
              if (call.method == HardwareCameraMethod.startLiveStream.wire) {
                return <String, Object?>{
                  HardwareCameraKey.started: true,
                  HardwareCameraKey.previewRenderMode: 'engineFrameStream',
                };
              }
              if (call.method ==
                  HardwareCameraMethod.setFocusMeteringPoint.wire) {
                final gate = pendingFocusGate;
                if (gate != null) {
                  return gate.future;
                }
                return focusCallShouldConverge;
              }
              return true;
            });

        final camController = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.android,
        );
        addTearDown(camController.dispose);
        final container = createTestContainer(
          installCameraMock: false,
          extraOverrides: [
            crossPlatformCameraServiceProvider.overrideWithValue(
              CrossPlatformCameraService(controllerOverride: camController),
            ),
          ],
        );
        addTearDown(container.dispose);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.debugClockNow = () => now;
        await controller.connectLiveCamera();
        expect(camController.isStreaming, isTrue);

        // 1. Tap starts in activeScan (afLocked: false, afFailed: false), then turns green (afLocked: true) when HAL converges:
        pendingFocusGate = Completer<bool>();
        final tapFuture = controller.tapFocusAndMeterAt(
          const Offset(0.45, 0.55),
        );
        var hud = container
            .read(filmicStudioControllerProvider)
            .focusExposureHud;
        expect(hud.focusReticleNormalized, const Offset(0.45, 0.55));
        expect(hud.afLocked, isFalse);
        expect(hud.afFailed, isFalse);
        expect(hud.hardwareAfState, HardwareAfState.activeScan);
        expect(hud.focusTapSequence, greaterThan(0));

        pendingFocusGate.complete(true);
        pendingFocusGate = null;
        await tapFuture;
        hud = container.read(filmicStudioControllerProvider).focusExposureHud;
        expect(hud.afLocked, isTrue);
        expect(hud.afFailed, isFalse);
        expect(hud.hardwareAfState, HardwareAfState.focusedLocked);

        // 2. When hardware AF fails to converge (NOT_FOCUSED_LOCKED), reticle stays un-green with afFailed: true:
        focusCallShouldConverge = false;
        await controller.tapFocusAndMeterAt(const Offset(0.30, 0.40));
        hud = container.read(filmicStudioControllerProvider).focusExposureHud;
        expect(hud.afLocked, isFalse);
        expect(hud.afFailed, isTrue);
        expect(hud.hardwareAfState, HardwareAfState.notFocusedLocked);

        // 3. Re-lock green, then verify live frame PASSIVE_SCAN un-greens and PASSIVE_FOCUSED re-greens:
        focusCallShouldConverge = true;
        await controller.tapFocusAndMeterAt(const Offset(0.50, 0.50));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .afLocked,
          isTrue,
        );
        final frameRgb = Uint8List(16 * 16 * 3)..fillRange(0, 16 * 16 * 3, 128);
        camController.notifyDesktopFrameAvailable(
          CapturedRgbCameraFrame(
            width: 16,
            height: 16,
            rgbBytes: frameRgb,
            sensorFocusDistanceDiopters: 0.833,
            hardwareAfState: HardwareAfState.passiveScan,
          ),
        );
        await Future<void>.delayed(Duration.zero);
        hud = container.read(filmicStudioControllerProvider).focusExposureHud;
        expect(hud.afLocked, isFalse);
        expect(hud.hardwareAfState, HardwareAfState.passiveScan);

        camController.notifyDesktopFrameAvailable(
          CapturedRgbCameraFrame(
            width: 16,
            height: 16,
            rgbBytes: frameRgb,
            sensorFocusDistanceDiopters: 0.833,
            hardwareAfState: HardwareAfState.passiveFocused,
          ),
        );
        await Future<void>.delayed(Duration.zero);
        hud = container.read(filmicStudioControllerProvider).focusExposureHud;
        expect(hud.afLocked, isTrue);
        expect(hud.hardwareAfState, HardwareAfState.passiveFocused);

        // 4. Camera pan (> 18 deg after 300 ms grace period) un-greens and releases tap reticle to smart default CAF:
        controller.updateGravity(
          const GravityVector(
            x: 0.0,
            y: -9.8,
            z: 0.0,
            source: GravitySource.accelerometer,
          ),
        );
        now = now.add(
          const Duration(
            milliseconds: LayoutConstants.afPanReleaseGracePeriodMs + 50,
          ),
        );
        controller.updateGravity(
          const GravityVector(
            x: 4.2,
            y: -8.8,
            z: 0.0,
            source: GravitySource.accelerometer,
          ),
        );
        await Future<void>.delayed(Duration.zero);
        hud = container.read(filmicStudioControllerProvider).focusExposureHud;
        expect(hud.focusReticleNormalized, isNull);
        expect(hud.afLocked, isFalse);
      },
    );

    testWidgets(
      'FocusExposureHudOverlay holds 1.0 opacity for 1200ms after AF lock then fades over 500ms to 0.65',
      (tester) async {
        const scanningHud = FocusExposureHudState(
          focusReticleNormalized: Offset(0.5, 0.5),
          afLocked: false,
          hardwareAfState: HardwareAfState.activeScan,
          focusTapSequence: 1,
        );

        Widget buildOverlay(FocusExposureHudState state) => MaterialApp(
          home: Scaffold(
            body: SizedBox(
              width: 360,
              height: 480,
              child: FocusExposureHudOverlay(
                hudState: state,
                previewBmpBytes: Uint8List(0),
                onTapFocusAndMeter: (_, _) {},
                onDragEvThirdStops: (_) {},
                onLongPressAeAfLock: (_) {},
                onPinchScale: (_) {},
                onToggleLoupeMagnification: () {},
                onSnapHyperfocal: () {},
              ),
            ),
          ),
        );

        await tester.pumpWidget(buildOverlay(scanningHud));
        await tester.pump();
        var fade = tester.widget<FadeTransition>(
          find
              .ancestor(
                of: find.byKey(const Key('viewfinder_focus_reticle')),
                matching: find.byType(FadeTransition),
              )
              .first,
        );
        expect(fade.opacity.value, closeTo(1.0, 1e-3));
        var pill = tester.widget<HudReticleReadoutPill>(
          find.byType(HudReticleReadoutPill),
        );
        expect(pill.textColor, FilmicColors.silverHalidePrimary);

        // Transition to afLocked (green): holds 1.0 at 1100ms, then the brackets fade out by
        // 1700ms and leave only the green held-distance pill:
        final lockedHud = scanningHud.copyWith(
          afLocked: true,
          hardwareAfState: HardwareAfState.focusedLocked,
        );
        await tester.pumpWidget(buildOverlay(lockedHud));
        await tester.pump(const Duration(milliseconds: 1100));
        fade = tester.widget<FadeTransition>(
          find
              .ancestor(
                of: find.byKey(const Key('viewfinder_focus_reticle')),
                matching: find.byType(FadeTransition),
              )
              .first,
        );
        expect(fade.opacity.value, closeTo(1.0, 1e-2));
        pill = tester.widget<HudReticleReadoutPill>(
          find.byType(HudReticleReadoutPill),
        );
        expect(pill.textColor, FilmicColors.rangefinderGreenOk);

        await tester.pump(const Duration(milliseconds: 1450));
        fade = tester.widget<FadeTransition>(
          find
              .ancestor(
                of: find.byKey(const Key('viewfinder_focus_reticle')),
                matching: find.byType(FadeTransition),
              )
              .first,
        );
        expect(
          fade.opacity.value,
          closeTo(LayoutConstants.focusReticleRestingOpacity, 1e-2),
        );
        pill = tester.widget<HudReticleReadoutPill>(
          find.byType(HudReticleReadoutPill),
        );
        expect(pill.textColor, FilmicColors.rangefinderGreenOk);
      },
    );

    test(
      'afSceneChanged auto-release, horizontal gyro pan unlock, latched Rust AfSubjectTracker, and Macro multi-camera auto-handoff with hysteresis',
      () async {
        var now = DateTime.utc(2026, 11, 16, 12, 0, 0);
        var activeCamId = 'main';
        final selectedCamCalls = <String>[];

        final multiCamSpecs = <Map<String, Object?>>[
          <String, Object?>{
            HardwareCameraKey.cameraId: 'macro_uw',
            HardwareCameraKey.lensFacing: 'back',
            HardwareCameraKey.focalLengthMm: 2.2,
            HardwareCameraKey.sensorWidthMm: 5.6,
            HardwareCameraKey.sensorHeightMm: 4.2,
            HardwareCameraKey.pixelWidth: 4000,
            HardwareCameraKey.pixelHeight: 3000,
            HardwareCameraKey.equivalentFocalMm: 13.0,
            HardwareCameraKey.apertureFNumber: 2.2,
            HardwareCameraKey.minFocusDistanceDiopters: 20.0,
          },
          <String, Object?>{
            HardwareCameraKey.cameraId: 'main',
            HardwareCameraKey.lensFacing: 'back',
            HardwareCameraKey.focalLengthMm: 6.9,
            HardwareCameraKey.sensorWidthMm: 9.8,
            HardwareCameraKey.sensorHeightMm: 7.35,
            HardwareCameraKey.pixelWidth: 4000,
            HardwareCameraKey.pixelHeight: 3000,
            HardwareCameraKey.equivalentFocalMm: 24.0,
            HardwareCameraKey.apertureFNumber: 1.68,
            HardwareCameraKey.minFocusDistanceDiopters: 4.5,
          },
          <String, Object?>{
            HardwareCameraKey.cameraId: 'tele',
            HardwareCameraKey.lensFacing: 'back',
            HardwareCameraKey.focalLengthMm: 18.0,
            HardwareCameraKey.sensorWidthMm: 6.4,
            HardwareCameraKey.sensorHeightMm: 4.8,
            HardwareCameraKey.pixelWidth: 4000,
            HardwareCameraKey.pixelHeight: 3000,
            HardwareCameraKey.equivalentFocalMm: 77.0,
            HardwareCameraKey.apertureFNumber: 2.8,
            HardwareCameraKey.minFocusDistanceDiopters: 1.5,
          },
        ];

        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(channel, (call) async {
              if (call.method == HardwareCameraMethod.probeCapabilities.wire ||
                  call.method ==
                      HardwareCameraMethod.selectPhysicalCamera.wire) {
                if (call.method ==
                    HardwareCameraMethod.selectPhysicalCamera.wire) {
                  final args = call.arguments as Map<Object?, Object?>;
                  activeCamId = args[HardwareCameraArg.cameraId]! as String;
                  selectedCamCalls.add(activeCamId);
                }
                return <String, Object?>{
                  HardwareCameraKey.hasCameraHardware: true,
                  HardwareCameraKey.supportsRawSensor: true,
                  HardwareCameraKey.cameraId: activeCamId,
                  HardwareCameraKey.activePhysicalCameraId: activeCamId,
                  HardwareCameraKey.deviceMake: 'Google',
                  HardwareCameraKey.deviceModel: 'Pixel 9 Pro',
                  HardwareCameraKey.cfaPattern: 'RGGB',
                  HardwareCameraKey.sensorWidth: 4000,
                  HardwareCameraKey.sensorHeight: 3000,
                  HardwareCameraKey.lensFacing: 'back',
                  HardwareCameraKey.sensorOrientationDegrees: 90,
                  HardwareCameraKey.rawResolutionMode: 'standard',
                  HardwareCameraKey.supportsFocusRegions: true,
                  HardwareCameraKey.supportsExposureRegions: true,
                  HardwareCameraKey.supportsAeLock: true,
                  HardwareCameraKey.supportsAfLock: true,
                  HardwareCameraKey.supportsManualFocus: true,
                  HardwareCameraKey.physicalCameras: multiCamSpecs,
                };
              }
              if (call.method == HardwareCameraMethod.startLiveStream.wire) {
                return <String, Object?>{
                  HardwareCameraKey.started: true,
                  HardwareCameraKey.previewRenderMode: 'engineFrameStream',
                };
              }
              return true;
            });

        final camController = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.android,
        );
        addTearDown(camController.dispose);
        final container = createTestContainer(
          installCameraMock: false,
          extraOverrides: [
            crossPlatformCameraServiceProvider.overrideWithValue(
              CrossPlatformCameraService(controllerOverride: camController),
            ),
          ],
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.debugClockNow = () => now;
        await controller.connectLiveCamera();

        // Enable Manual Exposure (1/500s, ISO 400) and verify afSceneChanged & pan release preserve it!
        await controller.setManualSensorExposure(
          shutterDenominator: 500,
          iso: 400,
        );
        expect(
          container.read(filmicStudioControllerProvider).isAutoExposure,
          isFalse,
        );

        // 1. Tap-AF lock + post-grace `afSceneChanged: true` releases reticle to CAF while preserving Manual Exposure:
        await controller.tapFocusAndMeterAt(const Offset(0.40, 0.60));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .focusReticleNormalized,
          equals(const Offset(0.40, 0.60)),
        );
        now = now.add(
          const Duration(
            milliseconds:
                LayoutConstants.afSceneChangeReleaseGracePeriodMs + 50,
          ),
        );
        final rgb = Uint8List(32 * 24 * 3);
        for (var i = 0; i < rgb.length; i += 3) {
          rgb[i] = (i * 7) & 0xFF;
          rgb[i + 1] = (i * 13) & 0xFF;
          rgb[i + 2] = (i * 19) & 0xFF;
        }
        camController.notifyDesktopFrameAvailable(
          CapturedRgbCameraFrame(
            width: 32,
            height: 24,
            rgbBytes: rgb,
            cameraId: 'main',
            afSceneChanged: true,
          ),
        );
        await Future<void>.delayed(Duration.zero);
        var state = container.read(filmicStudioControllerProvider);
        expect(state.focusExposureHud.focusReticleNormalized, isNull);
        expect(state.isAutoExposure, isFalse);
        expect(state.activeRecipe.iso, equals(400));

        // When `aeAfLocked == true`, `afSceneChanged: true` MUST NOT unlock!
        await controller.toggleAeAfLock(atPoint: const Offset(0.35, 0.45));
        camController.notifyDesktopFrameAvailable(
          CapturedRgbCameraFrame(
            width: 32,
            height: 24,
            rgbBytes: rgb,
            cameraId: 'main',
            afSceneChanged: true,
          ),
        );
        await Future<void>.delayed(Duration.zero);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .aeAfLocked,
          isTrue,
        );
        await controller.clearTapFocusReticle();
        expect(
          container.read(filmicStudioControllerProvider).isAutoExposure,
          isFalse,
        );

        // 2. Horizontal gyro pan (`updateGyroMotion`) unlocks pinned Tap-AF after 300 ms grace period:
        await controller.tapFocusAndMeterAt(const Offset(0.65, 0.50));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .focusReticleNormalized,
          isNotNull,
        );
        now = now.add(const Duration(milliseconds: 400));
        controller.updateGyroMotion(1.8);
        now = now.add(const Duration(milliseconds: 220));
        controller.updateGyroMotion(1.8);
        await Future<void>.delayed(Duration.zero);
        state = container.read(filmicStudioControllerProvider);
        expect(state.focusExposureHud.focusReticleNormalized, isNull);
        expect(state.isAutoExposure, isFalse);

        // 3. Macro multi-camera auto-handoff with Schmitt-trigger hysteresis:
        selectedCamCalls.clear();
        // Close focus at 0.14 m (7.14 D <= 0.20 m enter threshold) -> switches to `macro_uw` (13mm, f/2.2):
        // A handoff needs the threshold to hold past the sustain window, after the dwell time.
        Future<void> holdFocus(String cameraId, double meters) async {
          now = now.add(const Duration(seconds: 3));
          for (var i = 0; i < 2; i++) {
            camController.notifyDesktopFrameAvailable(
              CapturedRgbCameraFrame(
                width: 32,
                height: 24,
                rgbBytes: rgb,
                cameraId: cameraId,
                sensorFocusDistanceDiopters: 1.0 / meters,
                hardwareAfState: HardwareAfState.passiveFocused,
              ),
            );
            await Future<void>.delayed(const Duration(milliseconds: 20));
            if (i == 0) {
              // A single close reading must not switch cameras yet.
              expect(
                container
                    .read(filmicStudioControllerProvider)
                    .focusExposureHud
                    .activePhysicalCameraId,
                equals(cameraId),
              );
            }
            now = now.add(const Duration(milliseconds: 500));
          }
        }

        final mainFocalBeforeMacro = container
            .read(filmicStudioControllerProvider)
            .effectiveLensFocalMm;
        await holdFocus('main', 0.14);
        state = container.read(filmicStudioControllerProvider);
        expect(
          state.focusExposureHud.activePhysicalCameraId,
          equals('macro_uw'),
        );
        expect(state.effectiveLensFocalMm, closeTo(mainFocalBeforeMacro, 1e-3));
        expect(state.activeLensApertureF, closeTo(2.2, 1e-3));

        // Hysteresis band at 0.24 m (between 0.17 m enter and 0.38 m exit) -> stays on `macro_uw`:
        camController.notifyDesktopFrameAvailable(
          CapturedRgbCameraFrame(
            width: 32,
            height: 24,
            rgbBytes: rgb,
            cameraId: 'macro_uw',
            sensorFocusDistanceDiopters: 1.0 / 0.24,
            hardwareAfState: HardwareAfState.passiveFocused,
          ),
        );
        await Future<void>.delayed(const Duration(milliseconds: 20));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .activePhysicalCameraId,
          equals('macro_uw'),
        );

        // Farther focus at 0.50 m (>= 0.38 m exit) returns to `main` (bounce #1), and a 2nd bounce trips the breaker:
        await holdFocus('macro_uw', 0.50);
        state = container.read(filmicStudioControllerProvider);
        expect(state.focusExposureHud.activePhysicalCameraId, equals('main'));
        expect(state.activeLensApertureF, closeTo(1.68, 1e-3));
        await holdFocus('main', 0.14);
        await holdFocus('macro_uw', 0.50);
        await holdFocus('main', 0.14);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .activePhysicalCameraId,
          equals('main'),
        );

        // Manually pinning `tele` (77mm) inhibits macro auto-handoff even at 0.14 m:
        final teleStop = state.focalStops.firstWhere(
          (s) => s.physicalCameraId == 'tele' && s.isNativeStop,
        );
        await controller.selectFocalStopWithRouting(teleStop);
        camController.notifyDesktopFrameAvailable(
          CapturedRgbCameraFrame(
            width: 32,
            height: 24,
            rgbBytes: rgb,
            cameraId: 'tele',
            sensorFocusDistanceDiopters: 1.0 / 0.14,
          ),
        );
        await Future<void>.delayed(const Duration(milliseconds: 20));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .focusExposureHud
              .activePhysicalCameraId,
          equals('tele'),
        );

        // 4. Latched Rust AfSubjectTracker (`lockAfSubjectTracker` -> `updateAfSubjectTracker` -> `resetAfSubjectTracker`):
        const bridge = FilmicBridgeService();
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        controller.selectScenePreset(SyntheticScenePreset.monochromeStillLife);
        await controller.setAfTrackingMode(AfTrackingMode.objectTracking);
        await controller.tapFocusAndMeterAt(const Offset(0.38, 0.52));
        final lockedTrack = container
            .read(filmicStudioControllerProvider)
            .focusExposureHud
            .trackedSubject;
        expect(lockedTrack, isNotNull);
        expect(lockedTrack!.trackingLocked, isTrue);

        final benchFrame = container
            .read(filmicStudioControllerProvider)
            .liveFrame!;
        final advancedTrack = bridge.updateAfSubjectTracker(
          rgbBytes: benchFrame.ungradedBmpBytes,
          width: benchFrame.width,
          height: benchFrame.height,
        );
        expect(advancedTrack.trackingLocked, isTrue);

        await controller.clearTapFocusReticle();
        final afterReset = bridge.updateAfSubjectTracker(
          rgbBytes: benchFrame.ungradedBmpBytes,
          width: benchFrame.width,
          height: benchFrame.height,
        );
        expect(afterReset.trackingLocked, isFalse);
      },
    );
  });
}
