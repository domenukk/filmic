import 'dart:async';
import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/haptic_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    FilmicHapticService.instance.clearHistory();
  });

  group('Touch-to-Focus Depth, 32-Countdown Drum & Thumb-Reachable Camera UI', () {
    testWidgets(
      'tapping viewfinder regions updates focus depth & reticle, 32-countdown toggles, and bottom AE/M button opens ISO/SS quick chips',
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

        // 1. Touch-to-focus at background corner (0.08, 0.08) -> 4.5m depth
        await controller.tapFocusAndMeterAt(const Offset(0.08, 0.08));
        await tester.pump();
        var state = container.read(filmicStudioControllerProvider);
        expect(state.focusDistanceM, closeTo(4.5, 1e-3));
        expect(state.focusExposureHud.halFocusDistanceM, closeTo(4.5, 1e-3));
        expect(state.focusExposureHud.afLocked, isTrue);
        expect(
          find.byKey(const Key('viewfinder_focus_reticle')),
          findsOneWidget,
        );
        expect(find.text('4.5 m'), findsOneWidget);

        // Touch-to-focus at midground (0.22, 0.22) -> 2.5m depth
        await controller.tapFocusAndMeterAt(const Offset(0.22, 0.22));
        await tester.pump();
        state = container.read(filmicStudioControllerProvider);
        expect(state.focusDistanceM, closeTo(2.5, 1e-3));
        expect(find.text('2.5 m'), findsOneWidget);

        // Touch-to-focus at center subject (0.50, 0.50) -> 1.2m depth
        await controller.tapFocusAndMeterAt(const Offset(0.50, 0.50));
        await tester.pump();
        state = container.read(filmicStudioControllerProvider);
        expect(state.focusDistanceM, closeTo(1.2, 1e-3));
        expect(find.text('1.2 m'), findsOneWidget);

        // 2. Capture a frame in digital mode: gallery thumbnail stays clean without
        // a '31' countdown badge; loading a 24-exp Film Roll displays '0/24' -> '1/24'
        // exposures taken matching Settings & Rewind.
        await controller.triggerShutterCapture();
        await tester.pump(const Duration(milliseconds: 600));
        expect(find.byKey(const Key('exp_counter_mode_toggle')), findsNothing);
        expect(find.byKey(const Key('exp_counter_mode_label')), findsNothing);
        await controller.loadFilmRoll(capacity: FilmRollCapacity.exp24);
        await tester.pump();
        expect(
          tester
              .widget<Text>(
                find.byKey(const Key('roll_remaining_counter_drum')),
              )
              .data,
          equals('0'),
        );
        expect(
          tester
              .widget<Text>(
                find.byKey(const Key('roll_capacity_denominator_label')),
              )
              .data,
          equals('/24'),
        );
        await controller.triggerShutterCapture();
        await tester.pump(const Duration(milliseconds: 600));
        expect(
          tester
              .widget<Text>(
                find.byKey(const Key('roll_remaining_counter_drum')),
              )
              .data,
          equals('1'),
        );
        expect(
          tester
              .widget<Text>(
                find.byKey(const Key('roll_capacity_denominator_label')),
              )
              .data,
          equals('/24'),
        );
        await controller.unloadFilmRoll();
        await tester.pump();

        // 3. Thumb-reachable exposure readout pill opens ManualDialsStrip with ISO/SS quick chips
        final manualDialsBtn = find.byKey(
          const Key('toggle_manual_dials_button'),
        );
        expect(manualDialsBtn, findsOneWidget);
        await tester.tap(manualDialsBtn);
        await tester.pump();

        await tester.tap(find.byKey(const Key('dial_tab_isoSensitivity')));
        await tester.pump();
        // One control per value: the vernier wheel's step button (no
        // duplicate preset-pill row).
        expect(find.byKey(const Key('iso_quick_chip_800')), findsNothing);
        final isoBefore = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .iso;
        await tester.tap(find.byKey(const Key('dial_step_up_button')));
        await tester.pump();

        state = container.read(filmicStudioControllerProvider);
        expect(state.isAutoExposure, isFalse);
        expect(state.activeRecipe.iso, greaterThan(isoBefore));
        expect(
          find.descendant(
            of: find.byKey(const Key('toggle_manual_dials_button')),
            matching: find.textContaining('M'),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: find.byKey(const Key('dial_tab_isoSensitivity')),
            matching: find.textContaining('${state.activeRecipe.iso}'),
          ),
          findsOneWidget,
        );

        // Tap AE AUTO badge in ManualDialsStrip to restore Auto Exposure/ISO
        await tester.tap(find.byKey(const Key('toggle_auto_exposure_button')));
        await tester.pump();
        state = container.read(filmicStudioControllerProvider);
        expect(state.isAutoExposure, isTrue);
        expect(find.textContaining('AE'), findsWidgets);

        // 4. Open tools bar and verify Self-Timer and Drive controls (no fake Flash pill)
        await tester.tap(
          find.byKey(const Key('toggle_viewfinder_tools_button')),
        );
        await tester.pump();
        final timerBtn = find.byKey(const Key('cycle_self_timer_button'));
        await tester.ensureVisible(timerBtn);
        await tester.tap(timerBtn);
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).selfTimer,
          equals(SelfTimerDuration.sec3),
        );
        expect(find.byKey(const Key('top_self_timer_badge')), findsOneWidget);

        expect(find.byKey(const Key('cycle_flash_mode_button')), findsNothing);
      },
    );
  });

  group(
    'Hardware Shutter Keys (Volume/Camera/iOS Camera Control) & Zero-Lag Capture',
    () {
      testWidgets(
        'Volume Up, Volume Down, Camera, and Native HardwareShutterEvents fire only in Viewfinder and sync setHardwareShutterEnabled',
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
          final cameraService = container.read(
            crossPlatformCameraServiceProvider,
          );
          final haptics = container.read(hapticServiceProvider);

          await controller.selectFeedSourceMode(
            CameraFeedSourceMode.calibrationBench,
          );
          await tester.pump();

          var expectedCaptures = container
              .read(filmicStudioControllerProvider)
              .capturedRoll
              .length;

          // 1. Volume Down triggers shutter in Viewfinder (and key repeat is ignored)
          await tester.sendKeyDownEvent(LogicalKeyboardKey.audioVolumeDown);
          await tester.sendKeyRepeatEvent(LogicalKeyboardKey.audioVolumeDown);
          await tester.sendKeyUpEvent(LogicalKeyboardKey.audioVolumeDown);
          await tester.pump();
          expectedCaptures += 1;
          expect(
            container.read(filmicStudioControllerProvider).capturedRoll.length,
            equals(expectedCaptures),
          );

          // 2. Physical Camera key triggers shutter in Viewfinder
          await tester.sendKeyDownEvent(
            LogicalKeyboardKey.camera,
            physicalKey: PhysicalKeyboardKey.audioVolumeUp,
          );
          await tester.sendKeyUpEvent(
            LogicalKeyboardKey.camera,
            physicalKey: PhysicalKeyboardKey.audioVolumeUp,
          );
          await tester.pump();
          expectedCaptures += 1;
          expect(
            container.read(filmicStudioControllerProvider).capturedRoll.length,
            equals(expectedCaptures),
          );

          // 3. Physical Camera Focus key triggers half-press focus lock
          haptics.clearHistory();
          await tester.sendKeyDownEvent(
            LogicalKeyboardKey.cameraFocus,
            physicalKey: PhysicalKeyboardKey.audioVolumeUp,
          );
          await tester.sendKeyUpEvent(
            LogicalKeyboardKey.cameraFocus,
            physicalKey: PhysicalKeyboardKey.audioVolumeUp,
          );
          await tester.pump();
          expect(haptics.history, contains(HapticPattern.afLock));

          // 4. Native Android/iOS HardwareShutterEvents (iOS Camera Control / Photo button)
          cameraService.emitHardwareShutterEventForTesting(
            const HardwareShutterEvent(
              action: HardwareShutterAction.triggerShutter,
            ),
          );
          await tester.pump();
          expectedCaptures += 1;
          expect(
            container.read(filmicStudioControllerProvider).capturedRoll.length,
            equals(expectedCaptures),
          );

          haptics.clearHistory();
          cameraService.emitHardwareShutterEventForTesting(
            const HardwareShutterEvent(
              action: HardwareShutterAction.halfPressFocus,
            ),
          );
          await tester.pump();
          expect(haptics.history, contains(HapticPattern.afLock));

          cameraService.emitHardwareShutterEventForTesting(
            const HardwareShutterEvent(
              action: HardwareShutterAction.exposureBiasChanged,
              value: 1.0,
            ),
          );
          await tester.pump();
          expect(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .exposureCompensation,
            closeTo(1.0, 1e-3),
          );

          cameraService.emitHardwareShutterEventForTesting(
            const HardwareShutterEvent(
              action: HardwareShutterAction.zoomChanged,
              value: 2.0,
            ),
          );
          await tester.pump();
          expect(
            container.read(filmicStudioControllerProvider).effectiveLensFocalMm,
            greaterThan(35.0),
          );

          // 5. Switching away from Viewfinder disables volume-key shutter interception
          controller.selectWorkspace(WorkspaceTab.darkroom);
          await tester.pump();

          await tester.sendKeyDownEvent(LogicalKeyboardKey.audioVolumeUp);
          await tester.sendKeyUpEvent(LogicalKeyboardKey.audioVolumeUp);
          await tester.sendKeyDownEvent(LogicalKeyboardKey.audioVolumeDown);
          await tester.sendKeyUpEvent(LogicalKeyboardKey.audioVolumeDown);
          cameraService.emitHardwareShutterEventForTesting(
            const HardwareShutterEvent(
              action: HardwareShutterAction.triggerShutter,
            ),
          );
          await tester.pump();
          expect(
            container.read(filmicStudioControllerProvider).capturedRoll.length,
            equals(expectedCaptures),
          );
        },
      );

      testWidgets(
        'Shutter touch-down pre-locks AF/AE and captureStillPhoto dispatches with 0ms lag without waiting on GPS',
        (tester) async {
          await tester.binding.setSurfaceSize(const Size(430, 932));
          addTearDown(() => tester.binding.setSurfaceSize(null));

          final locations = createTestStorageLocations();
          var halfPressCalls = 0;
          var captureStillDispatchedSynchronously = false;
          var gpsResolvedBeforeCaptureStill = false;
          final gpsCompleter = Completer<void>();

          final messenger =
              TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
          const methodsChannel = MethodChannel(
            HardwareCameraChannelName.methods,
          );
          const controlChannel = MethodChannel(
            HardwareCameraChannelName.control,
          );

          final tempJpgFile =
              File('${locations.exportsDir}/zero_lag_test_capture.jpg')
                ..createSync(recursive: true)
                ..writeAsBytesSync(<int>[0xFF, 0xD8, 0xFF, 0xD9]);

          messenger.setMockMethodCallHandler(methodsChannel, (call) async {
            switch (call.method) {
              case 'probeCapabilities':
                return <Object?, Object?>{
                  HardwareCameraKey.hasCameraHardware: true,
                  HardwareCameraKey.supportsRawSensor: false,
                  HardwareCameraKey.cameraId: '0',
                  HardwareCameraKey.deviceMake: 'TestMake',
                  HardwareCameraKey.deviceModel: 'TestCam',
                  HardwareCameraKey.cfaPattern: 'RGGB',
                  HardwareCameraKey.sensorWidth: 64,
                  HardwareCameraKey.sensorHeight: 48,
                  HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
                  HardwareCameraKey.sensorOrientationDegrees: 90,
                  HardwareCameraKey.rawResolutionMode:
                      RawResolutionMode.standard.wire,
                  HardwareCameraKey.supportsFocusRegions: true,
                  HardwareCameraKey.supportsExposureRegions: true,
                  HardwareCameraKey.supportsAeLock: true,
                  HardwareCameraKey.supportsAfLock: true,
                };
              case 'startLiveStream':
                return <Object?, Object?>{
                  HardwareCameraKey.started: true,
                  HardwareCameraKey.previewRenderMode:
                      PreviewRenderMode.engineFrameStream.wire,
                };
              case 'pollPreviewFrame':
                return <Object?, Object?>{
                  HardwareCameraKey.rgbBytes: Uint8List(64 * 48 * 3),
                  HardwareCameraKey.width: 64,
                  HardwareCameraKey.height: 48,
                };
              case 'prepareShutterHalfPress':
                halfPressCalls += 1;
                return true;
              case 'captureStillPhoto':
                captureStillDispatchedSynchronously = true;
                if (!gpsCompleter.isCompleted) {
                  gpsCompleter.complete();
                }
                return <Object?, Object?>{
                  HardwareCameraKey.tier:
                      HardwareCameraCaptureTier.hardwareJpegFallback.wire,
                  HardwareCameraKey.width: 64,
                  HardwareCameraKey.height: 48,
                  HardwareCameraKey.deviceMake: 'TestMake',
                  HardwareCameraKey.deviceModel: 'TestCam',
                  HardwareCameraKey.lensFacing: CameraLensFacing.back.wire,
                  HardwareCameraKey.sensorOrientationDegrees: 90,
                  HardwareCameraKey.negatives: <Object?>[
                    <Object?, Object?>{
                      HardwareCameraKey.path: tempJpgFile.path,
                      HardwareCameraKey.kind: NegativeKind.jpeg.wire,
                    },
                  ],
                  HardwareCameraKey.rgbBytes: Uint8List(64 * 48 * 3),
                };
              default:
                return true;
            }
          });

          messenger.setMockMethodCallHandler(controlChannel, (call) async {
            if (call.method == HardwareCameraMethod.queryGpsLocation.wire) {
              await gpsCompleter.future;
              if (!captureStillDispatchedSynchronously) {
                gpsResolvedBeforeCaptureStill = true;
              }
              return <Object?, Object?>{
                HardwareCameraKey.status: HardwareGpsStatus.unavailable.wire,
              };
            }
            return true;
          });

          final cameraService = CrossPlatformCameraService(
            controllerOverride: PlatformWebCameraController(
              platformOverride: HostCameraPlatform.android,
            ),
          );
          addTearDown(cameraService.dispose);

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
          await tester.pump(const Duration(milliseconds: 50));

          final element = tester.element(find.byType(FilmicCameraApp));
          final container = ProviderScope.containerOf(element);
          final controller = container.read(
            filmicStudioControllerProvider.notifier,
          );
          await controller.connectLiveCamera(width: 64, height: 48);
          await tester.pump();

          // Touching down on the shutter button immediately invokes prepareShutterHalfPress
          final shutterFinder = find.byKey(const Key('shutter_release_button'));
          expect(shutterFinder, findsOneWidget);
          final gesture = await tester.startGesture(
            tester.getCenter(shutterFinder),
          );
          await tester.pump();
          expect(halfPressCalls, greaterThanOrEqualTo(1));

          // Releasing the shutter dispatches captureStillPhoto immediately without waiting for GPS
          await gesture.up();
          await tester.pump();
          expect(captureStillDispatchedSynchronously, isTrue);
          expect(gpsResolvedBeforeCaptureStill, isFalse);

          cameraService.dispose();
          await tester.pumpWidget(const SizedBox.shrink());
          await tester.pump(const Duration(milliseconds: 50));
        },
      );
    },
  );
}
