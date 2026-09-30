import 'package:filmic_flutter/main.dart';
import 'package:filmic_flutter/src/services/haptic_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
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
      'disables unreachable 14mm pill, shows effective MP, toggles FramingViewMode and Full Negative',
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
        expect(state.routeForPreset(FocalLensPreset.ultraWide14mm), isNull);
        final route85 = state.routeForPreset(FocalLensPreset.portrait85mm);
        expect(route85, isNotNull);
        expect(route85!.effectiveMp.round(), greaterThan(0));

        // 14mm pill is disabled (onTap == null) when only 24mm main camera exists.
        final pill14 = tester.widget<GestureDetector>(
          find.byKey(const Key('lens_pill_14')),
        );
        expect(pill14.onTap, isNull);

        // 85mm pill is enabled and displays effective MP label.
        final pill85Finder = find.byKey(const Key('lens_pill_85'));
        final pill85 = tester.widget<GestureDetector>(pill85Finder);
        expect(pill85.onTap, isNotNull);
        expect(
          find.text('85 · ${route85.effectiveMp.round()}MP'),
          findsOneWidget,
        );

        // Toggle FramingViewMode via HUD button.
        expect(
          container.read(filmicStudioControllerProvider).framingViewMode,
          equals(FramingViewMode.cropView),
        );
        final framingBtn = find.byKey(
          const Key('toggle_framing_view_mode_button'),
        );
        expect(framingBtn, findsOneWidget);
        await tester.tap(framingBtn);
        await tester.pump();
        expect(
          container.read(filmicStudioControllerProvider).framingViewMode,
          equals(FramingViewMode.frameLines),
        );

        // Capture a frame and verify Darkroom Full Negative toggle.
        await controller.triggerShutterCapture();
        await tester.pump();

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump();

        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .showFullNegative,
          isFalse,
        );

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
        expect(rotFinder, findsOneWidget);
        expect(tester.widget<AnimatedRotation>(rotFinder).turns, equals(0.0));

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
        expect(tester.widget<AnimatedRotation>(rotFinder).turns, equals(0.25));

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
        expect(tester.widget<AnimatedRotation>(rotFinder).turns, equals(-0.25));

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
  });
}
