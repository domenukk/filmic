import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/features/dials/filmic_dial_physics.dart';
import 'package:filmic/src/features/dials/rotary_dial_wheel.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart'
    hide GravitySource, GravityVector;
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';
import 's60_tap_focus_macro_and_detent_test.dart' hide main;

const int _macroSensorW = 4032;

const int _macroSensorH = 3024;

const double _mainEquivMm = 24.0;

const double _fixedFocusDiopters = 0.0;

const double _closeMacroFocusM = 0.14;

const double _farExitFocusM = 0.50;

const double _expectedMacroCrop = 2.0;

const double _nostalgicDefaultEv = 0.34;

const double _manualEvOverride = 1.3333;

const double _evEps = 1e-2;

const double _dialTrackWidth = 240.0;

const double _dialHeight = 44.0;

const double _nostalgicHomeNorm = 0.53;

const double _startLeftOfHomeNorm = 0.42;

const double _sweepAcrossOriginDx = 60.0;

const double _microHoldMoveDx = 3.0;

const double _breakoutMoveDx = 18.0;

const int _dwellAdvanceSeconds = 3;

const int _sustainStepMs = 500;

const int _framePumpDelayMs = 20;

const Size _phoneSurface = Size(430.0, 932.0);

const String _camMacroId = '3';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel(HardwareCameraChannelName.methods);

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(installDefaultMockCameraChannel);

  group(
    '4. Problem D: Macro Auto-Handoff 24mm Crop, 2-Bounce Stop & Capability Guards',
    () {
      test(
        'preserves 24mm (2.0x crop) framing on macro ultrawide, ignores unfocused/passiveScan/wrong-camera frames, stops after 2 close/far bounces until manual lens pick, and blocks fixed-focus (0.0 D) ultrawides',
        () async {
          var now = DateTime.utc(2026, 11, 20, 19, 0, 0);
          var activeCamId = s60CamMainId;
          var macroMinDiopters = s60MacroCapableMinDiopters;
          final selectedCams = <String>[];
          final zoomCalls = <double>[];

          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(channel, (call) async {
                if (call.method ==
                        HardwareCameraMethod.probeCapabilities.wire ||
                    call.method ==
                        HardwareCameraMethod.selectPhysicalCamera.wire) {
                  if (call.method ==
                      HardwareCameraMethod.selectPhysicalCamera.wire) {
                    final args = call.arguments as Map<Object?, Object?>;
                    activeCamId = args[HardwareCameraArg.cameraId]! as String;
                    selectedCams.add(activeCamId);
                  }
                  final isMacroCam = activeCamId == _camMacroId;
                  return <String, Object?>{
                    HardwareCameraKey.hasCameraHardware: true,
                    HardwareCameraKey.supportsRawSensor: true,
                    HardwareCameraKey.cameraId: activeCamId,
                    HardwareCameraKey.activePhysicalCameraId: activeCamId,
                    HardwareCameraKey.deviceMake: 'Google',
                    HardwareCameraKey.deviceModel: 'Pixel 9 Pro',
                    HardwareCameraKey.cfaPattern: 'RGGB',
                    HardwareCameraKey.sensorWidth: isMacroCam
                        ? _macroSensorW
                        : s60Sensor4kW,
                    HardwareCameraKey.sensorHeight: isMacroCam
                        ? _macroSensorH
                        : s60Sensor4kH,
                    HardwareCameraKey.lensFacing: 'back',
                    HardwareCameraKey.sensorOrientationDegrees: s60Orient90,
                    HardwareCameraKey.rawResolutionMode: 'standard',
                    HardwareCameraKey.supportsFocusRegions: true,
                    HardwareCameraKey.supportsExposureRegions: true,
                    HardwareCameraKey.supportsAeLock: true,
                    HardwareCameraKey.supportsAfLock: true,
                    HardwareCameraKey.supportsManualFocus: true,
                    HardwareCameraKey.minFocusDistanceDiopters: isMacroCam
                        ? macroMinDiopters
                        : s60MainMinDiopters,
                    HardwareCameraKey.physicalCameras:
                        s60BuildPixelMultiCamSpecs(
                          macroMinDiopters: macroMinDiopters,
                        ),
                  };
                }
                if (call.method == HardwareCameraMethod.startLiveStream.wire) {
                  return <String, Object?>{
                    HardwareCameraKey.started: true,
                    HardwareCameraKey.previewRenderMode: 'engineFrameStream',
                  };
                }
                if (call.method == HardwareCameraMethod.setZoomFactor.wire) {
                  final args = call.arguments as Map<Object?, Object?>;
                  zoomCalls.add(
                    (args[HardwareCameraArg.zoomFactor]! as num).toDouble(),
                  );
                  return true;
                }
                return true;
              });

          final cam = PlatformWebCameraController(
            platformOverride: HostCameraPlatform.android,
          );
          addTearDown(cam.dispose);
          final container = createTestContainer(
            installCameraMock: false,
            extraOverrides: <Override>[
              crossPlatformCameraServiceProvider.overrideWithValue(
                CrossPlatformCameraService(controllerOverride: cam),
              ),
            ],
          );
          addTearDown(container.dispose);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          ctrl.debugClockNow = () => now;
          await ctrl.connectLiveCamera();
          final rgb = s60SyntheticRgb();

          Future<void> emitFrames({
            required String cameraId,
            required double meters,
            required HardwareAfState afState,
          }) async {
            now = now.add(const Duration(seconds: _dwellAdvanceSeconds));
            for (var i = 0; i < 2; i++) {
              cam.notifyDesktopFrameAvailable(
                CapturedRgbCameraFrame(
                  width: s60PreviewW,
                  height: s60PreviewH,
                  rgbBytes: rgb,
                  cameraId: cameraId,
                  activePhysicalCameraId: cameraId,
                  sensorFocusDistanceDiopters: meters <= 0.0
                      ? 0.0
                      : 1.0 / meters,
                  hardwareAfState: afState,
                ),
              );
              await Future<void>.delayed(
                const Duration(milliseconds: _framePumpDelayMs),
              );
              now = now.add(const Duration(milliseconds: _sustainStepMs));
            }
          }

          // 1. Unsettled frames (`inactive`, `passiveScan`, `passiveUnfocused`) or mismatched cameraId NEVER handoff!
          selectedCams.clear();
          for (final unsettled in <HardwareAfState>[
            HardwareAfState.inactive,
            HardwareAfState.passiveScan,
            HardwareAfState.passiveUnfocused,
          ]) {
            await emitFrames(
              cameraId: s60CamMainId,
              meters: _closeMacroFocusM,
              afState: unsettled,
            );
            expect(selectedCams, isEmpty);
          }
          await emitFrames(
            cameraId: _camMacroId,
            meters: _closeMacroFocusM,
            afState: HardwareAfState.passiveFocused,
          );
          expect(selectedCams, isEmpty);

          // 2. Bounce #1: Close settled focus on Camera 2 (`24mm`) switches to Camera 3 (`12mm`)
          //    WHILE PRESERVING `24mm` (`2.0x` crop) instead of jumping to uncropped `12mm`!
          final initialMainFocalMm = container
              .read(filmicStudioControllerProvider)
              .effectiveLensFocalMm;
          expect(initialMainFocalMm, closeTo(_mainEquivMm, 2e-3));
          zoomCalls.clear();
          await emitFrames(
            cameraId: s60CamMainId,
            meters: _closeMacroFocusM,
            afState: HardwareAfState.passiveFocused,
          );
          var state = container.read(filmicStudioControllerProvider);
          expect(
            state.focusExposureHud.activePhysicalCameraId,
            equals(_camMacroId),
          );
          expect(
            state.effectiveLensFocalMm,
            closeTo(initialMainFocalMm, s60Eps),
          );
          expect(
            state.effectiveViewfinderCropFactor,
            closeTo(_expectedMacroCrop, 2e-3),
          );
          expect(zoomCalls.last, closeTo(_expectedMacroCrop, 2e-3));

          // Startup `0.0 D` (`inactive`) frame arriving +100ms after opening Camera 3 must NOT cause false exit!
          now = now.add(const Duration(milliseconds: 100));
          cam.notifyDesktopFrameAvailable(
            CapturedRgbCameraFrame(
              width: s60PreviewW,
              height: s60PreviewH,
              rgbBytes: rgb,
              cameraId: _camMacroId,
              activePhysicalCameraId: _camMacroId,
              sensorFocusDistanceDiopters: 0.0,
              hardwareAfState: HardwareAfState.inactive,
            ),
          );
          await Future<void>.delayed(
            const Duration(milliseconds: _framePumpDelayMs),
          );
          expect(
            container
                .read(filmicStudioControllerProvider)
                .focusExposureHud
                .activePhysicalCameraId,
            equals(_camMacroId),
          );

          // Far focus (`0.50 m >= 0.38 m`) on Camera 3 returns to Camera 2 (`bounceCount == 1`):
          await emitFrames(
            cameraId: _camMacroId,
            meters: _farExitFocusM,
            afState: HardwareAfState.passiveFocused,
          );
          expect(
            container
                .read(filmicStudioControllerProvider)
                .focusExposureHud
                .activePhysicalCameraId,
            equals(s60CamMainId),
          );

          // 3. Bounce #2: Close on Camera 2 -> Camera 3, then Far on Camera 3 -> Camera 2 (`bounceCount == 2`):
          await emitFrames(
            cameraId: s60CamMainId,
            meters: _closeMacroFocusM,
            afState: HardwareAfState.passiveFocused,
          );
          expect(
            container
                .read(filmicStudioControllerProvider)
                .focusExposureHud
                .activePhysicalCameraId,
            equals(_camMacroId),
          );
          await emitFrames(
            cameraId: _camMacroId,
            meters: _farExitFocusM,
            afState: HardwareAfState.passiveFocused,
          );
          expect(
            container
                .read(filmicStudioControllerProvider)
                .focusExposureHud
                .activePhysicalCameraId,
            equals(s60CamMainId),
          );
          expect(
            selectedCams,
            equals(<String>[
              _camMacroId,
              s60CamMainId,
              _camMacroId,
              s60CamMainId,
            ]),
          );

          // 4. Circuit breaker engaged after 2 bounces: subsequent close readings stay on Camera 2!
          selectedCams.clear();
          await emitFrames(
            cameraId: s60CamMainId,
            meters: _closeMacroFocusM,
            afState: HardwareAfState.passiveFocused,
          );
          expect(selectedCams, isEmpty);
          expect(
            container
                .read(filmicStudioControllerProvider)
                .focusExposureHud
                .activePhysicalCameraId,
            equals(s60CamMainId),
          );

          // Picking main 1x stop manually resets the bounce breaker!
          final mainStop = container
              .read(filmicStudioControllerProvider)
              .focalStops
              .firstWhere(
                (s) => s.physicalCameraId == s60CamMainId && s.isNativeStop,
              );
          await ctrl.selectFocalStopWithRouting(mainStop);
          selectedCams.clear();
          await emitFrames(
            cameraId: s60CamMainId,
            meters: _closeMacroFocusM,
            afState: HardwareAfState.passiveFocused,
          );
          expect(selectedCams, equals(<String>[_camMacroId]));

          // 5. Pinch zoom resets macro handoff state and pins user lens!
          ctrl.beginPinchZoom();
          ctrl.updatePinchZoom(1.4);
          ctrl.endPinchZoom();
          await Future<void>.delayed(
            const Duration(milliseconds: _framePumpDelayMs),
          );
          selectedCams.clear();
          await emitFrames(
            cameraId: activeCamId,
            meters: _closeMacroFocusM,
            afState: HardwareAfState.passiveFocused,
          );
          expect(selectedCams, isEmpty);

          // 6. Fixed-focus ultrawide (`minFocusDistanceDiopters == 0.0`) NEVER triggers macro handoff!
          macroMinDiopters = _fixedFocusDiopters;
          activeCamId = s60CamMainId;
          await ctrl.connectLiveCamera();
          await ctrl.selectFocalStopWithRouting(mainStop);
          selectedCams.clear();
          await emitFrames(
            cameraId: s60CamMainId,
            meters: _closeMacroFocusM,
            afState: HardwareAfState.passiveFocused,
          );
          expect(selectedCams, isEmpty);
          expect(
            container
                .read(filmicStudioControllerProvider)
                .focusExposureHud
                .activePhysicalCameraId,
            equals(s60CamMainId),
          );
        },
      );
    },
  );

  group('5. Section 3 Merge Polish: RotaryDialWheel Detent & Film Sim Home EV Reset', () {
    testWidgets(
      'RotaryDialWheel stops and holds at non-zero Film Sim defaultNormalizedPosition before releasing',
      (tester) async {
        var currentNorm = _startLeftOfHomeNorm;
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Center(
                child: SizedBox(
                  width: _dialTrackWidth,
                  height: _dialHeight,
                  child: StatefulBuilder(
                    builder: (context, setState) => RotaryDialWheel(
                      parameterCode: 'EV',
                      parameterLabel: 'Exposure Comp',
                      formattedValue: '+0.2 EV',
                      normalizedPosition: currentNorm,
                      defaultNormalizedPosition: _nostalgicHomeNorm,
                      onStepDelta: (_) {},
                      onChangedNormalized: (next) =>
                          setState(() => currentNorm = next),
                    ),
                  ),
                ),
              ),
            ),
          ),
        );

        final track = find.byKey(const Key('rotary_dial_gesture_area'));
        final drag = await tester.startGesture(tester.getCenter(track));
        await tester.pump(const Duration(milliseconds: 16));

        // Sweeping right across `_nostalgicHomeNorm` snaps onto the brass home detent!
        await drag.moveBy(const Offset(_sweepAcrossOriginDx, 0.0));
        await tester.pump(const Duration(milliseconds: 16));
        expect(
          currentNorm,
          closeTo(
            _nostalgicHomeNorm,
            FilmicDialPhysics.originDetentEpsilonNorm * 10,
          ),
        );

        // Small micro-movement stays held on the brass home detent:
        await drag.moveBy(const Offset(_microHoldMoveDx, 0.0));
        await tester.pump(const Duration(milliseconds: 16));
        expect(
          currentNorm,
          closeTo(
            _nostalgicHomeNorm,
            FilmicDialPhysics.originDetentEpsilonNorm * 10,
          ),
        );

        // Larger movement breaks out cleanly past `_nostalgicHomeNorm`:
        await drag.moveBy(const Offset(_breakoutMoveDx, 0.0));
        await tester.pump(const Duration(milliseconds: 16));
        expect(currentNorm, greaterThan(_nostalgicHomeNorm + 0.01));
        await drag.up();
        await tester.pump();
      },
    );

    testWidgets(
      'tapping reset_exposure_bias_badge_button resets to Film Sim defaultExposureEv (+0.24 EV on NostalgicSun, 0.0 EV on Standard) and clears hasManualEvOverride',
      (tester) async {
        await tester.binding.setSurfaceSize(_phoneSurface);
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final cameraService = RecordingCameraService();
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

        final container = ProviderScope.containerOf(
          tester.element(find.byType(FilmicCameraApp)),
        );
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        await ctrl.selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
        ctrl
          ..selectFilmStock(FilmStockId.nostalgicSun)
          ..setExposureCompensation(_manualEvOverride);
        await tester.pump();

        expect(
          container.read(filmicStudioControllerProvider).hasManualEvOverride,
          isTrue,
        );
        await tester.tap(
          find.byKey(const Key('reset_exposure_bias_badge_button')),
        );
        await tester.pump();

        var state = container.read(filmicStudioControllerProvider);
        expect(
          state.activeRecipe.exposureCompensation,
          closeTo(_nostalgicDefaultEv, _evEps),
        );
        expect(
          state.focusExposureHud.exposureBiasEv,
          closeTo(_nostalgicDefaultEv, _evEps),
        );
        expect(state.hasManualEvOverride, isFalse);

        // Neutral 0.0 EV stock (`Standard`) resets to 0.0 EV and clears `hasManualEvOverride`:
        ctrl
          ..selectFilmStock(FilmStockId.standard)
          ..setExposureCompensation(_manualEvOverride);
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).hasManualEvOverride,
          isTrue,
        );
        await tester.tap(
          find.byKey(const Key('reset_exposure_bias_badge_button')),
        );
        await tester.pump();
        state = container.read(filmicStudioControllerProvider);
        expect(state.activeRecipe.exposureCompensation, closeTo(0.0, s60Eps));
        expect(state.hasManualEvOverride, isFalse);

        // Nostalgic Sun (+0.34 EV, within 0.01 EV of +1/3 stop): stepping +1/3 to +0.67 EV sets override,
        // stepping -1/3 snaps cleanly back to +0.34 EV and clears `hasManualEvOverride`; returning M -> AE re-syncs EV:
        const testManualIso = 400;
        ctrl.selectFilmStock(FilmStockId.nostalgicSun);
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).hasManualEvOverride,
          isFalse,
        );
        await ctrl.dragExposureBiasByThirdStops(1);
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).hasManualEvOverride,
          isTrue,
        );
        await ctrl.dragExposureBiasByThirdStops(-1);
        await tester.pump();
        state = container.read(filmicStudioControllerProvider);
        expect(
          state.activeRecipe.exposureCompensation,
          closeTo(_nostalgicDefaultEv, s60Eps),
        );
        expect(state.hasManualEvOverride, isFalse);

        await ctrl.setManualSensorExposure(iso: testManualIso);
        cameraService.exposureBiasCalls.clear();
        await ctrl.setAutoExposure(true);
        await tester.pump();
        expect(cameraService.exposureBiasCalls, isNotEmpty);
        expect(
          cameraService.exposureBiasCalls.last,
          closeTo(_nostalgicDefaultEv, s60Eps),
        );
      },
    );
  });
}
