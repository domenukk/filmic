import 'dart:math' as math;

import 'package:filmic/main.dart' hide TiffOrientation;
import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/widgets/filmic_pro_tools_vector_icons.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _narrowPhoneViewport = Size(360, 640);
const Duration _pumpStep = Duration(milliseconds: 60);

Map<String, Object?> _rearCameraCapabilitiesPayload({
  bool supportsFlash = true,
  bool supportsTorch = true,
  bool supportsVariableTorchStrength = true,
}) => <String, Object?>{
  HardwareCameraKey.hasCameraHardware: true,
  HardwareCameraKey.supportsRawSensor: true,
  HardwareCameraKey.deviceMake: 'TestMake',
  HardwareCameraKey.deviceModel: 'Rangefinder Pro',
  HardwareCameraKey.cfaPattern: 'RGGB',
  HardwareCameraKey.sensorWidth: 4032,
  HardwareCameraKey.sensorHeight: 3024,
  HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
  HardwareCameraKey.sensorOrientationDegrees: 90,
  HardwareCameraKey.rawResolutionMode: RawResolutionMode.standard.wire,
  HardwareCameraKey.cameraId: '0',
  HardwareCameraKey.supportsFocusRegions: true,
  HardwareCameraKey.supportsExposureRegions: true,
  HardwareCameraKey.supportsManualFocus: true,
  HardwareCameraKey.supportsFlash: supportsFlash,
  HardwareCameraKey.supportsTorch: supportsTorch,
  HardwareCameraKey.supportsVariableTorchStrength:
      supportsVariableTorchStrength,
};

Map<String, Object?> _frontCameraNoFlashPayload() => <String, Object?>{
  HardwareCameraKey.hasCameraHardware: true,
  HardwareCameraKey.supportsRawSensor: false,
  HardwareCameraKey.deviceMake: 'TestMake',
  HardwareCameraKey.deviceModel: 'Rangefinder Pro Front',
  HardwareCameraKey.cfaPattern: 'RGGB',
  HardwareCameraKey.sensorWidth: 2316,
  HardwareCameraKey.sensorHeight: 3088,
  HardwareCameraKey.lensFacing: CameraLensFacing.front.wire,
  HardwareCameraKey.sensorOrientationDegrees: 270,
  HardwareCameraKey.rawResolutionMode: RawResolutionMode.none.wire,
  HardwareCameraKey.cameraId: '1',
  HardwareCameraKey.supportsFocusRegions: true,
  HardwareCameraKey.supportsExposureRegions: true,
  HardwareCameraKey.supportsFlash: false,
  HardwareCameraKey.supportsTorch: false,
  HardwareCameraKey.supportsVariableTorchStrength: false,
};

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Flash & 20% AF-Assist default-off and strong-type invariants', () {
    test(
      'defaults to FlashMode.off and AfAssistLightMode.off on cold boot',
      () async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final state = container.read(filmicStudioControllerProvider);

        expect(state.flashMode, FlashMode.off);
        expect(state.flashMode.isActive, isFalse);
        expect(state.afAssistLightMode, AfAssistLightMode.off);
        expect(state.afAssistLightMode.isEnabled, isFalse);
        expect(state.afAssistLightMode.torchStrengthFraction, 0.0);
        expect(AfAssistLightMode.lowTorchFraction, 0.20);
        expect(
          AfAssistLightMode.low20Percent.torchStrengthFraction,
          AfAssistLightMode.lowTorchFraction,
        );
      },
    );

    test(
      'cycles only through hardware-supported modes and video constraints',
      () {
        // Full photo capabilities: off -> auto -> on -> torch -> off.
        expect(
          FlashMode.off.nextAvailable(
            isVideoMode: false,
            supportsFlash: true,
            supportsTorch: true,
          ),
          FlashMode.auto,
        );
        expect(
          FlashMode.auto.nextAvailable(
            isVideoMode: false,
            supportsFlash: true,
            supportsTorch: true,
          ),
          FlashMode.on,
        );
        expect(
          FlashMode.on.nextAvailable(
            isVideoMode: false,
            supportsFlash: true,
            supportsTorch: true,
          ),
          FlashMode.torch,
        );
        expect(
          FlashMode.torch.nextAvailable(
            isVideoMode: false,
            supportsFlash: true,
            supportsTorch: true,
          ),
          FlashMode.off,
        );

        // Torch-only hardware skips auto & on.
        expect(
          FlashMode.off.nextAvailable(
            isVideoMode: false,
            supportsFlash: false,
            supportsTorch: true,
          ),
          FlashMode.torch,
        );

        // Flash-only hardware skips torch.
        expect(
          FlashMode.on.nextAvailable(
            isVideoMode: false,
            supportsFlash: true,
            supportsTorch: false,
          ),
          FlashMode.off,
        );

        // Hardware lacking both stays off.
        expect(
          FlashMode.off.nextAvailable(
            isVideoMode: false,
            supportsFlash: false,
            supportsTorch: false,
          ),
          FlashMode.off,
        );

        // Cinema video mode only allows off <-> torch and masks still-strobe modes.
        expect(
          FlashMode.off.nextAvailable(
            isVideoMode: true,
            supportsFlash: true,
            supportsTorch: true,
          ),
          FlashMode.torch,
        );
        expect(
          FlashMode.auto.nextAvailable(
            isVideoMode: true,
            supportsFlash: true,
            supportsTorch: true,
          ),
          FlashMode.torch,
        );
        expect(
          FlashMode.auto.effectiveForMode(isVideoMode: true),
          FlashMode.off,
        );
        expect(
          FlashMode.torch.effectiveForMode(isVideoMode: true),
          FlashMode.torch,
        );
      },
    );
  });

  group('Persistence round-trip & unknown wire fallback', () {
    test(
      'PersistedStudioSettings round-trips flash & AF-assist and guards bad JSON',
      () {
        const empty = PersistedStudioSettings();
        expect(empty.flashMode, isNull);
        expect(empty.afAssistLightMode, isNull);

        for (final flash in FlashMode.values) {
          for (final afAssist in AfAssistLightMode.values) {
            final original = PersistedStudioSettings(
              flashMode: flash,
              afAssistLightMode: afAssist,
            );
            final restored = PersistedStudioSettings.fromJson(
              original.toJson(),
            );
            expect(restored.flashMode, flash);
            expect(restored.afAssistLightMode, afAssist);
          }
        }

        final corrupted = PersistedStudioSettings.fromJson(<String, Object?>{
          StorageConstants.flashModeKey: 'xenon_supernova_9000',
          StorageConstants.afAssistLightModeKey: 'laser_grid',
        });
        expect(corrupted.flashMode, isNull);
        expect(corrupted.afAssistLightMode, isNull);
        expect(FlashMode.fromWireOrOff('xenon_supernova_9000'), FlashMode.off);
        expect(
          AfAssistLightMode.fromWireOrOff('laser_grid'),
          AfAssistLightMode.off,
        );
      },
    );

    test(
      'restores FlashMode and AfAssistLightMode across controller restarts',
      () async {
        final sharedStorage = createTestStorageLocations();

        final firstContainer = createTestContainer(locations: sharedStorage);
        await selectCalibrationBench(firstContainer);
        await Future<void>.delayed(_pumpStep);

        firstContainer.read(filmicStudioControllerProvider.notifier)
          ..setFlashMode(FlashMode.auto)
          ..setAfAssistLightMode(AfAssistLightMode.low20Percent)
          ..flushPersistedStudioSettings();
        await Future<void>.delayed(_pumpStep);

        final secondContainer = createTestContainer(locations: sharedStorage);
        await selectCalibrationBench(secondContainer);
        await Future<void>.delayed(_pumpStep);

        final restoredState = secondContainer.read(
          filmicStudioControllerProvider,
        );
        expect(restoredState.flashMode, FlashMode.auto);
        expect(restoredState.afAssistLightMode, AfAssistLightMode.low20Percent);
      },
    );
  });

  group('Hardware camera MethodChannel wire contract', () {
    test(
      'decodes capabilities and encodes flash, still, and video requests',
      () {
        final decoded = decodeCapabilities(_rearCameraCapabilitiesPayload());
        expect(decoded.supportsFlash, isTrue);
        expect(decoded.supportsTorch, isTrue);
        expect(decoded.supportsVariableTorchStrength, isTrue);

        final flashConfigMap = encodeFlashConfiguration(
          flashMode: FlashMode.off,
          afAssistLight: AfAssistLightMode.low20Percent,
        );
        expect(flashConfigMap[HardwareCameraArg.flashMode], 'off');
        expect(flashConfigMap[HardwareCameraArg.afAssistLight], 'low20Percent');
        expect(flashConfigMap[HardwareCameraArg.afAssistTorchFraction], 0.20);

        final defaultStillMap = encodeCaptureRequest(
          const HardwareCaptureRequest(
            mode: CaptureMode.singleRawDng,
            iso: 400,
            shutterSpeedS: 1 / 125,
            tiffOrientation: TiffOrientation.normal,
          ),
        );
        expect(
          defaultStillMap.containsKey(HardwareCameraArg.flashMode),
          isFalse,
        );

        final strobeStillMap = encodeCaptureRequest(
          const HardwareCaptureRequest(
            mode: CaptureMode.singleRawDng,
            iso: 400,
            shutterSpeedS: 1 / 125,
            tiffOrientation: TiffOrientation.normal,
            flashMode: FlashMode.on,
          ),
        );
        expect(strobeStillMap[HardwareCameraArg.flashMode], 'on');

        final torchVideoMap = encodeStartVideoRecording(
          const VideoRecordingRequest(
            resolution: VideoResolutionPreset.uhd4k,
            fps: VideoFrameRate.fps24,
            orientationDegrees: 90,
            record10BitLog: false,
            logSource: HardwareLogSource.none,
            recipeJson: '{}',
            flashMode: FlashMode.torch,
          ),
        );
        expect(torchVideoMap[HardwareCameraArg.flashMode], 'torch');
      },
    );

    test(
      'pushes setFlashConfiguration to native camera, suppresses on front flip or bracket mode, and restores on rear return',
      () async {
        final calls = <MethodCall>[];
        var activeLensFacing = CameraLensFacing.back;
        final messenger =
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
        const channel = MethodChannel(HardwareCameraChannelName.methods);
        const controlChannel = MethodChannel(HardwareCameraChannelName.control);

        messenger.setMockMethodCallHandler(channel, (call) async {
          calls.add(call);
          if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
            final args = call.arguments;
            if (args is Map && args[HardwareCameraArg.lensFacing] == 'front') {
              activeLensFacing = CameraLensFacing.front;
            } else if (args is Map &&
                args[HardwareCameraArg.lensFacing] == 'back') {
              activeLensFacing = CameraLensFacing.back;
            }
            return activeLensFacing == CameraLensFacing.back
                ? _rearCameraCapabilitiesPayload()
                : _frontCameraNoFlashPayload();
          }
          if (call.method == HardwareCameraMethod.selectPhysicalCamera.wire) {
            final args = call.arguments;
            final cameraId = args is Map
                ? args[HardwareCameraArg.cameraId]
                : null;
            activeLensFacing = cameraId == '1'
                ? CameraLensFacing.front
                : CameraLensFacing.back;
            return activeLensFacing == CameraLensFacing.back
                ? _rearCameraCapabilitiesPayload()
                : _frontCameraNoFlashPayload();
          }
          if (call.method == HardwareCameraMethod.startLiveStream.wire) {
            return <String, Object?>{
              HardwareCameraKey.started: true,
              HardwareCameraKey.previewRenderMode:
                  PreviewRenderMode.engineFrameStream.wire,
            };
          }
          if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
            return null;
          }
          if (call.method == HardwareCameraMethod.configureVideoMode.wire) {
            return false;
          }
          return true;
        });
        messenger.setMockMethodCallHandler(controlChannel, (call) async {
          if (call.method == HardwareCameraMethod.queryGpsLocation.wire) {
            return <String, Object?>{
              HardwareCameraKey.status: HardwareGpsStatus.unavailable.wire,
            };
          }
          return false;
        });
        addTearDown(() {
          messenger.setMockMethodCallHandler(channel, null);
          messenger.setMockMethodCallHandler(controlChannel, null);
        });

        final container = createTestContainer(
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(
              CrossPlatformCameraService(
                controllerOverride: PlatformWebCameraController(
                  platformOverride: HostCameraPlatform.android,
                ),
              ),
            ),
          ],
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.connectLiveCamera();

        expect(
          container
              .read(filmicStudioControllerProvider)
              .hardwareCapabilities
              .supportsFlash,
          isTrue,
        );

        calls.clear();
        controller
          ..setFlashMode(FlashMode.on)
          ..toggleAfAssistLight();

        final flashCalls = calls
            .where(
              (c) =>
                  c.method == HardwareCameraMethod.setFlashConfiguration.wire,
            )
            .toList();
        expect(flashCalls, hasLength(2));
        final latestArgs = flashCalls.last.arguments as Map<Object?, Object?>;
        expect(latestArgs[HardwareCameraArg.flashMode], 'on');
        expect(latestArgs[HardwareCameraArg.afAssistLight], 'low20Percent');
        expect(latestArgs[HardwareCameraArg.afAssistTorchFraction], 0.20);

        // Flipping to front camera (supportsFlash=false, supportsTorch=false)
        // non-destructively preserves the photographer's flashMode/afAssistLightMode
        // while resolving effectiveFlashMode/effectiveAfAssistLightMode to off on the wire.
        calls.clear();
        await controller.flipCameraLensFacing();
        final frontState = container.read(filmicStudioControllerProvider);
        expect(frontState.hardwareCapabilities.supportsFlash, isFalse);
        expect(frontState.flashMode, FlashMode.on);
        expect(frontState.afAssistLightMode, AfAssistLightMode.low20Percent);
        expect(frontState.effectiveFlashMode, FlashMode.off);
        expect(frontState.effectiveAfAssistLightMode, AfAssistLightMode.off);
        final frontFlashArgs =
            calls
                    .where(
                      (c) =>
                          c.method ==
                          HardwareCameraMethod.setFlashConfiguration.wire,
                    )
                    .last
                    .arguments
                as Map<Object?, Object?>;
        expect(frontFlashArgs[HardwareCameraArg.flashMode], 'off');
        expect(frontFlashArgs[HardwareCameraArg.afAssistLight], 'off');
        expect(frontFlashArgs[HardwareCameraArg.afAssistTorchFraction], 0.0);

        // Flipping back to rear camera automatically restores effectiveFlashMode & AF-assist.
        calls.clear();
        await controller.flipCameraLensFacing();
        final rearRestored = container.read(filmicStudioControllerProvider);
        expect(rearRestored.hardwareCapabilities.supportsFlash, isTrue);
        expect(rearRestored.effectiveFlashMode, FlashMode.on);
        expect(
          rearRestored.effectiveAfAssistLightMode,
          AfAssistLightMode.low20Percent,
        );
        final rearFlashArgs =
            calls
                    .where(
                      (c) =>
                          c.method ==
                          HardwareCameraMethod.setFlashConfiguration.wire,
                    )
                    .last
                    .arguments
                as Map<Object?, Object?>;
        expect(rearFlashArgs[HardwareCameraArg.flashMode], 'on');
        expect(rearFlashArgs[HardwareCameraArg.afAssistLight], 'low20Percent');
        expect(rearFlashArgs[HardwareCameraArg.afAssistTorchFraction], 0.20);

        // Switching to HDR Bracket suppresses still strobe (FlashMode.on -> effective off),
        // and returning to single-photo mode restores FlashMode.on.
        calls.clear();
        controller.setCaptureMode(CaptureMode.bracketHdr3x);
        expect(
          container.read(filmicStudioControllerProvider).effectiveFlashMode,
          FlashMode.off,
        );
        final bracketArgs =
            calls
                    .where(
                      (c) =>
                          c.method ==
                          HardwareCameraMethod.setFlashConfiguration.wire,
                    )
                    .last
                    .arguments
                as Map<Object?, Object?>;
        expect(bracketArgs[HardwareCameraArg.flashMode], 'off');

        calls.clear();
        controller.setCaptureMode(CaptureMode.photo);
        expect(
          container.read(filmicStudioControllerProvider).effectiveFlashMode,
          FlashMode.on,
        );
        final photoArgs =
            calls
                    .where(
                      (c) =>
                          c.method ==
                          HardwareCameraMethod.setFlashConfiguration.wire,
                    )
                    .last
                    .arguments
                as Map<Object?, Object?>;
        expect(photoArgs[HardwareCameraArg.flashMode], 'on');
      },
    );

    test(
      'flipCameraLensFacing syncs and recomputes 1/f bounded auto-exposure for the new lens',
      () async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        controller
          ..selectScenePreset(SyntheticScenePreset.neonNightStreet)
          ..setMaxIsoPreset(MaxIsoPreset.iso400)
          ..setMinShutterPreset(MinShutterPreset.reciprocalFocal);
        final rearStops = container
            .read(filmicStudioControllerProvider)
            .focalStops;
        final teleStop = rearStops.lastWhere(
          (stop) => stop.framedFocalMm >= 70.0,
          orElse: () => rearStops.last,
        );
        await controller.selectFocalStopWithRouting(teleStop);

        final rearState = container.read(filmicStudioControllerProvider);
        expect(rearState.isAutoExposureShutterBounded, isTrue);
        expect(
          rearState.shutterSpeedS,
          closeTo(1.0 / teleStop.framedFocalMm, 1e-4),
        );

        // Flipping to the wide front camera (~24mm, 1/f ≈ 1/24s) recomputes
        // bounded AE and releases the telephoto 1/f clamp to metered 1/32s * 2^EV @ ISO 400.
        await controller.flipCameraLensFacing();
        final frontState = container.read(filmicStudioControllerProvider);
        expect(
          frontState.effectiveLensFocalMm,
          lessThan(teleStop.framedFocalMm),
        );
        expect(frontState.isAutoExposureShutterBounded, isFalse);
        final expectedMeteredShutterS =
            (1.0 / 32.0) *
            math.pow(2.0, frontState.activeRecipe.exposureCompensation);
        expect(
          frontState.shutterSpeedS,
          closeTo(expectedMeteredShutterS, 1e-4),
        );

        // Flipping back to the rear telephoto lens re-engages the 1/f shutter clamp.
        await controller.flipCameraLensFacing();
        final rearRestored = container.read(filmicStudioControllerProvider);
        expect(rearRestored.isAutoExposureShutterBounded, isTrue);
        expect(
          rearRestored.shutterSpeedS,
          closeTo(1.0 / teleStop.framedFocalMm, 1e-4),
        );
      },
    );
  });

  group('Viewfinder HUD, Camera Settings & 360dp layout audit', () {
    testWidgets(
      'TopTelemetryPlate & ProToolsHudBar cycle and reset flash/AF-assist cleanly',
      (tester) async {
        final container = createTestContainer();
        await selectCalibrationBench(container);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: Consumer(
                  builder: (context, ref, _) {
                    final studioState = ref.watch(
                      filmicStudioControllerProvider,
                    );
                    return TopTelemetryPlate(
                      studioState: studioState,
                      showManualDials: false,
                      showToolsBar: true,
                      showLiveScopes: false,
                      onToggleManualDials: () {},
                      onToggleToolsBar: () {},
                      onToggleLiveScopes: () {},
                      onToggleZebra: () {},
                      onToggleFocusPeaking: () {},
                      onCycleCaptureMode: () {},
                    );
                  },
                ),
              ),
            ),
          ),
        );
        await tester.pump(_pumpStep);

        // Default off: top badge is hidden, HUD capsules are present.
        expect(find.byKey(const Key('top_flash_mode_badge')), findsNothing);
        final flashPill = find.byKey(const Key('assist_cycle_flash_mode'));
        expect(flashPill, findsOneWidget);
        // The AF-assist light moved to Camera Settings (see the Settings test).
        expect(
          find.byKey(const Key('assist_toggle_af_assist_light')),
          findsNothing,
        );

        await tester.ensureVisible(flashPill);
        await tester.pump(_pumpStep);
        await tester.tap(flashPill);
        await tester.pump(_pumpStep);

        expect(
          container.read(filmicStudioControllerProvider).flashMode,
          FlashMode.auto,
        );
        expect(find.byKey(const Key('top_flash_mode_badge')), findsOneWidget);

        // Long-press top badge resets FlashMode to off.
        await tester.longPress(find.byKey(const Key('top_flash_mode_badge')));
        await tester.pump(_pumpStep);
        expect(
          container.read(filmicStudioControllerProvider).flashMode,
          FlashMode.off,
        );
        expect(find.byKey(const Key('top_flash_mode_badge')), findsNothing);

        // Custom vector icons paint without error.
        expect(ProToolVectorKind.values, contains(ProToolVectorKind.flash));
        expect(ProToolVectorKind.values, contains(ProToolVectorKind.afAssist));
      },
    );

    testWidgets(
      'DiagnosticsWorkspace omits Flash row and exposes AF-Assist Light settings row',
      (tester) async {
        final container = createTestContainer();
        await selectCalibrationBench(container);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(
              home: Scaffold(body: DiagnosticsWorkspace()),
            ),
          ),
        );
        await tester.pump(_pumpStep);

        // Flash lives exclusively in Viewfinder Pro Tools HUD (removed from Settings).
        expect(
          find.byKey(const Key('settings_flash_mode_torch')),
          findsNothing,
        );
        final af20Pill = find.byKey(
          const Key('settings_af_assist_low20Percent'),
        );

        await tester.ensureVisible(af20Pill);
        await tester.pump(_pumpStep);
        await tester.tap(af20Pill);
        await tester.pump(_pumpStep);
        expect(
          container.read(filmicStudioControllerProvider).afAssistLightMode,
          AfAssistLightMode.low20Percent,
        );
      },
    );

    testWidgets(
      'renders on narrow 360x780 and 360x640 phones with self-timer + torch + 20% AF-assist without overflow',
      (tester) async {
        addTearDown(tester.view.reset);
        tester.view.devicePixelRatio = 1.0;
        tester.view.physicalSize = const Size(360, 780);

        final container = createTestContainer();
        await selectCalibrationBench(container);
        container.read(filmicStudioControllerProvider.notifier)
          ..cycleSelfTimer()
          ..setFlashMode(FlashMode.torch)
          ..setAfAssistLightMode(AfAssistLightMode.low20Percent);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_pumpStep);

        await tester.tap(
          find.byKey(const Key('toggle_viewfinder_tools_button')),
        );
        await tester.pump(_pumpStep);

        expect(find.byKey(const Key('top_self_timer_badge')), findsOneWidget);
        expect(find.byKey(const Key('top_flash_mode_badge')), findsOneWidget);
        expect(tester.takeException(), isNull);

        // Also verify ultra-short 360x640 viewport where inline dials toggle appears.
        tester.view.physicalSize = _narrowPhoneViewport;
        await tester.pump(_pumpStep);
        expect(find.byKey(const Key('top_self_timer_badge')), findsOneWidget);
        expect(tester.takeException(), isNull);
      },
    );
  });
}
