import 'package:filmic/main.dart';
import 'package:filmic/src/services/haptic_service.dart';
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

  group('S2 OutputResolution selection', () {
    testWidgets(
      'selects OutputResolution pills in Settings CAPTURE & FRAMING',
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

        expect(
          container.read(filmicStudioControllerProvider).outputResolution,
          equals(OutputResolution.native),
        );

        controller.selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pump();

        final mp24Pill = find.byKey(const Key('output_resolution_mp24'));
        final mp16Pill = find.byKey(const Key('output_resolution_mp16'));
        final mp12Pill = find.byKey(const Key('output_resolution_mp12'));
        final nativePill = find.byKey(const Key('output_resolution_native'));

        expect(mp24Pill, findsOneWidget);
        expect(mp16Pill, findsOneWidget);
        expect(mp12Pill, findsOneWidget);
        expect(nativePill, findsOneWidget);

        await tester.tap(mp24Pill);
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).outputResolution,
          equals(OutputResolution.mp24),
        );

        await tester.tap(mp16Pill);
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).outputResolution,
          equals(OutputResolution.mp16),
        );

        await tester.tap(mp12Pill);
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).outputResolution,
          equals(OutputResolution.mp12),
        );

        await tester.tap(nativePill);
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).outputResolution,
          equals(OutputResolution.native),
        );
      },
    );
  });

  group('S3 Lens routing, FramingViewMode & Darkroom Full Negative', () {
    testWidgets(
      'hides unreachable 14mm pill, shows effective MP, toggles FramingViewMode and Full Negative',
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

        final state = container.read(filmicStudioControllerProvider);
        expect(state.focalStops, isNotEmpty);
        for (final stop in state.focalStops) {
          final pill = find.byKey(Key('lens_pill_${stop.focalLabel}'));
          expect(pill, findsOneWidget);
          final gesture = tester.widget<GestureDetector>(pill);
          expect(gesture.onTap, isNotNull);
        }
        expect(find.textContaining('MP'), findsNothing);

        // FramingViewMode lives in Camera Settings (not the core tools sheet).
        expect(
          container.read(filmicStudioControllerProvider).framingViewMode,
          equals(FramingViewMode.cropView),
        );
        await tester.tap(
          find.byKey(const Key('toggle_viewfinder_tools_button')),
        );
        await tester.pump();
        expect(
          find.byKey(const Key('toggle_framing_view_mode_button')),
          findsNothing,
        );
        await tester.tap(
          find.byKey(const Key('toggle_viewfinder_tools_button')),
        );
        await tester.pump();
        controller.toggleFramingViewMode();
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).framingViewMode,
          equals(FramingViewMode.frameLines),
        );

        // Capture a frame and verify Darkroom Full Negative toggle.
        await controller.triggerShutterCapture();
        await tester.pump();

        // Show Outside Crop appears in More once a crop aspect is applied to the RAW photo.
        controller.setFramingAspectRatio(FramingAspectRatio.ratio16x9);
        await tester.runAsync(controller.triggerShutterCapture);
        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump();

        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .showFullNegative,
          isFalse,
        );

        await tester.tap(find.byKey(const Key('darkroom_more_button')));
        await tester.pumpAndSettle();
        final fullNegToggle = find.byKey(
          const Key('darkroom_show_full_negative_toggle'),
        );
        expect(fullNegToggle, findsOneWidget);
        await tester.tap(fullNegToggle);
        await tester.pump();

        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .showFullNegative,
          isTrue,
        );
      },
    );
  });

  group('S4 Orientation & electronic horizon level', () {
    testWidgets(
      'updateGravity resolves CaptureOrientation, computes horizonRollDegrees, and counter-rotates HUD',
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

        final rotFinder = find.byKey(
          const Key('viewfinder_orientation_counter_rotation'),
        );
        final flipRotFinder = find.byKey(
          const Key('viewfinder_flip_camera_counter_rotation'),
        );
        final thumbRotFinder = find.byKey(
          const Key('viewfinder_roll_thumb_counter_rotation'),
        );
        final dialsRotFinder = find.byKey(
          const Key('viewfinder_film_lab_counter_rotation'),
        );
        final shutterFinder = find.byKey(const Key('shutter_release_button'));
        final rollNavFinder = find.byKey(const Key('workspace_nav_darkroom'));
        final labNavFinder = find.byKey(const Key('workspace_nav_filmLab'));
        final topReadoutFinder = find.byKey(
          const Key('toggle_manual_dials_button'),
        );

        expect(rotFinder, findsOneWidget);
        expect(flipRotFinder, findsOneWidget);
        expect(thumbRotFinder, findsOneWidget);
        expect(dialsRotFinder, findsOneWidget);
        expect(tester.widget<AnimatedRotation>(rotFinder).turns, equals(0.0));
        expect(
          tester.widget<AnimatedRotation>(flipRotFinder).turns,
          equals(0.0),
        );
        expect(
          tester.widget<AnimatedRotation>(thumbRotFinder).turns,
          equals(0.0),
        );
        expect(
          tester.widget<AnimatedRotation>(dialsRotFinder).turns,
          equals(0.0),
        );

        final initialShutterCenter = tester.getCenter(shutterFinder);
        final initialRollCenter = tester.getCenter(rollNavFinder);
        final initialLabCenter = tester.getCenter(labNavFinder);
        final initialTopReadoutCenter = tester.getCenter(topReadoutFinder);

        // Rotate 90° clockwise: top edge points right (x = 1.0, y = 0.0).
        controller.updateGravity(
          const GravityVector(
            x: 1.0,
            y: 0.0,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();

        expect(
          container.read(filmicStudioControllerProvider).captureOrientation,
          equals(CaptureOrientation.deg90),
        );
        expect(tester.widget<AnimatedRotation>(rotFinder).turns, equals(-0.25));
        expect(
          tester.widget<AnimatedRotation>(flipRotFinder).turns,
          equals(-0.25),
        );
        expect(
          tester.widget<AnimatedRotation>(thumbRotFinder).turns,
          equals(-0.25),
        );
        expect(
          tester.widget<AnimatedRotation>(dialsRotFinder).turns,
          equals(-0.25),
        );
        expect(
          tester
              .widget<AnimatedRotation>(
                find.byKey(const Key('lens_pill_rotation_24')),
              )
              .turns,
          equals(-0.25),
        );
        expect(tester.getCenter(shutterFinder), equals(initialShutterCenter));
        expect(tester.getCenter(rollNavFinder), equals(initialRollCenter));
        expect(tester.getCenter(labNavFinder), equals(initialLabCenter));
        expect(
          tester.getCenter(topReadoutFinder),
          equals(initialTopReadoutCenter),
        );

        // Rotate to 180° upside-down portrait (x = 0.0, y = 1.0).
        controller.updateGravity(
          const GravityVector(
            x: 0.0,
            y: 1.0,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();

        expect(
          container.read(filmicStudioControllerProvider).captureOrientation,
          equals(CaptureOrientation.deg180),
        );
        expect(tester.widget<AnimatedRotation>(rotFinder).turns, equals(0.5));
        expect(
          tester.widget<AnimatedRotation>(flipRotFinder).turns,
          equals(0.5),
        );
        expect(
          tester.widget<AnimatedRotation>(thumbRotFinder).turns,
          equals(0.5),
        );
        expect(
          tester.widget<AnimatedRotation>(dialsRotFinder).turns,
          equals(0.5),
        );
        expect(tester.getCenter(shutterFinder), equals(initialShutterCenter));
        expect(tester.getCenter(rollNavFinder), equals(initialRollCenter));
        expect(tester.getCenter(labNavFinder), equals(initialLabCenter));

        // Rotate to 270° landscape (x = -1.0, y = 0.0).
        controller.updateGravity(
          const GravityVector(
            x: -1.0,
            y: 0.0,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();

        expect(
          container.read(filmicStudioControllerProvider).captureOrientation,
          equals(CaptureOrientation.deg270),
        );
        expect(tester.widget<AnimatedRotation>(rotFinder).turns, equals(0.25));
        expect(
          tester.widget<AnimatedRotation>(flipRotFinder).turns,
          equals(0.25),
        );
        expect(
          tester.widget<AnimatedRotation>(thumbRotFinder).turns,
          equals(0.25),
        );
        expect(
          tester.widget<AnimatedRotation>(dialsRotFinder).turns,
          equals(0.25),
        );
        expect(
          tester
              .widget<AnimatedRotation>(
                find.byKey(const Key('lens_pill_rotation_24')),
              )
              .turns,
          equals(0.25),
        );
        expect(tester.getCenter(shutterFinder), equals(initialShutterCenter));
        expect(tester.getCenter(rollNavFinder), equals(initialRollCenter));
        expect(tester.getCenter(labNavFinder), equals(initialLabCenter));

        // Return to upright portrait with ~10° roll tilt.
        controller.updateGravity(
          const GravityVector(
            x: 0.1736,
            y: -0.9848,
            z: 0.0,
            source: GravitySource.gravity,
          ),
        );
        await tester.pump();

        final tiltedState = container.read(filmicStudioControllerProvider);
        expect(tiltedState.captureOrientation, equals(CaptureOrientation.deg0));
        expect(tiltedState.horizonRollDegrees, closeTo(-10.0, 0.25));
      },
    );
  });

  group('S8 Tactile hardware keys & HapticPattern recordings', () {
    testWidgets(
      'Space / AudioVolumeUp trigger shutterThump, F triggers afLock, and dials/lever record haptics',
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
        final haptics = container.read(hapticServiceProvider);

        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        expect(
          find.byKey(const Key('viewfinder_hardware_key_listener')),
          findsOneWidget,
        );

        // Press F -> AF Lock + HapticPattern.afLock
        haptics.clearHistory();
        await tester.sendKeyDownEvent(LogicalKeyboardKey.keyF);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.keyF);
        await tester.pump();
        expect(haptics.history, contains(HapticPattern.afLock));

        // Press Space -> Shutter capture + HapticPattern.shutterThump
        final initialRollLen =
            container.read(filmicStudioControllerProvider).capturedRoll.length;
        haptics.clearHistory();
        await tester.sendKeyDownEvent(LogicalKeyboardKey.space);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.space);
        await tester.pump();
        expect(haptics.history, contains(HapticPattern.shutterThump));
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll.length,
          equals(initialRollLen + 1),
        );
        expect(
          container.read(filmicStudioControllerProvider).captureStatus,
          isA<CaptureStatusSucceeded>(),
        );

        // Press AudioVolumeUp -> Shutter capture + HapticPattern.shutterThump
        haptics.clearHistory();
        await tester.sendKeyDownEvent(LogicalKeyboardKey.audioVolumeUp);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.audioVolumeUp);
        await tester.pump();
        expect(haptics.history, contains(HapticPattern.shutterThump));
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll.length,
          equals(initialRollLen + 2),
        );

        // Step shutter dial -> HapticPattern.dialDetent; EV dial -> HapticPattern.evThird
        haptics.clearHistory();
        controller.selectManualDial(ManualDialParameter.shutterSpeed);
        controller.stepActiveManualDial(1);
        expect(haptics.history, contains(HapticPattern.dialDetent));

        haptics.clearHistory();
        controller.selectManualDial(ManualDialParameter.exposureComp);
        controller.stepActiveManualDial(1);
        expect(haptics.history, contains(HapticPattern.evThird));

        // Drag film advance lever -> HapticPattern.filmLeverTensionRamp
        haptics.clearHistory();
        await tester.drag(
          find.byKey(const Key('film_advance_lever')),
          const Offset(24.0, 0.0),
        );
        await tester.pump();
        expect(haptics.history, contains(HapticPattern.filmLeverTensionRamp));
      },
    );

    testWidgets(
      'isTextInputActive guards keyboard shortcuts when TextField or TextFormField has focus',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(430, 932));
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final textController = TextEditingController();
        final focusNode = FocusNode();

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: TextField(
                controller: textController,
                focusNode: focusNode,
              ),
            ),
          ),
        );
        await tester.pump();

        expect(FilmicCameraApp.isTextInputActive(), isFalse);

        focusNode.requestFocus();
        await tester.pump();

        expect(FilmicCameraApp.isTextInputActive(), isTrue);

        focusNode.unfocus();
        await tester.pump();

        expect(FilmicCameraApp.isTextInputActive(), isFalse);
      },
    );
  });
}
