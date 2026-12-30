import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/features/darkroom/darkroom_composite_bar.dart';
import 'package:filmic/src/features/dials/filmic_dial_physics.dart';
import 'package:filmic/src/features/viewfinder/ghost_exposure_overlay.dart';
import 'package:filmic/src/features/viewfinder/multi_exposure_hud_bar.dart';
import 'package:filmic/src/services/haptic_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('FilmicDialPhysics Unit Tests', () {
    test(
      'scaleDisplacement scales fine scrubbing and fast flings accurately',
      () {
        const trackWidth = 200.0;

        // Zero track width guard
        expect(
          FilmicDialPhysics.scaleDisplacement(
            rawDeltaPx: 10.0,
            velocityPxPerSec: 100.0,
            trackWidth: 0.0,
          ),
          equals(0.0),
        );

        // Slow scrub (< 50 px/s): scaled by slowScrubScale (0.55)
        final slowDeltaNorm = FilmicDialPhysics.scaleDisplacement(
          rawDeltaPx: 10.0,
          velocityPxPerSec: 30.0,
          trackWidth: trackWidth,
        );
        expect(slowDeltaNorm, closeTo((10.0 * 0.55) / trackWidth, 1e-5));

        // Standard speed (50 <= v <= 300 px/s): 1.0x standard sensitivity
        final standardDeltaNorm = FilmicDialPhysics.scaleDisplacement(
          rawDeltaPx: 10.0,
          velocityPxPerSec: 150.0,
          trackWidth: trackWidth,
        );
        expect(standardDeltaNorm, closeTo(10.0 / trackWidth, 1e-5));

        // High velocity fling (> 300 px/s): accelerated up to maxFlingScale (2.4)
        final fastDeltaNorm = FilmicDialPhysics.scaleDisplacement(
          rawDeltaPx: 10.0,
          velocityPxPerSec: 1200.0,
          trackWidth: trackWidth,
        );
        expect(fastDeltaNorm, greaterThan(standardDeltaNorm));
        expect(fastDeltaNorm, lessThanOrEqualTo((10.0 * 2.4) / trackWidth));
      },
    );

    test('applyEndpointResistance dampens over-scroll at boundary limits', () {
      // Within [0.0, 1.0] bounds: no dampening
      expect(
        FilmicDialPhysics.applyEndpointResistance(
          currentNorm: 0.5,
          deltaNorm: 0.1,
        ),
        equals(0.1),
      );

      // Overshoot at min bound (current <= 0, pulling further negative)
      final dampedMin = FilmicDialPhysics.applyEndpointResistance(
        currentNorm: -0.2,
        deltaNorm: -0.1,
      );
      expect(dampedMin.abs(), lessThan(0.1));
      expect(dampedMin, isNegative);

      // Overshoot at max bound (current >= 1.0, pulling further positive)
      final dampedMax = FilmicDialPhysics.applyEndpointResistance(
        currentNorm: 1.2,
        deltaNorm: 0.1,
      );
      expect(dampedMax, lessThan(0.1));
      expect(dampedMax, isPositive);
    });

    test(
      'countDetentCrossings correctly counts positive and negative crossings',
      () {
        const totalDetents = 41;

        // No movement
        expect(
          FilmicDialPhysics.countDetentCrossings(
            previousNorm: 0.5,
            nextNorm: 0.5,
            totalDetents: totalDetents,
          ),
          equals(0),
        );

        // Exactly 1 detent step forward (1 / 40 = 0.025)
        expect(
          FilmicDialPhysics.countDetentCrossings(
            previousNorm: 0.0,
            nextNorm: 0.025,
            totalDetents: totalDetents,
          ),
          equals(1),
        );

        // 3 detent steps backward
        expect(
          FilmicDialPhysics.countDetentCrossings(
            previousNorm: 0.5,
            nextNorm: 0.425,
            totalDetents: totalDetents,
          ),
          equals(-3),
        );
      },
    );

    test('evaluateInertialVelocity models kinetic friction decay', () {
      const initialVelocity = 400.0;

      expect(
        FilmicDialPhysics.evaluateInertialVelocity(
          initialVelocity: initialVelocity,
          elapsedSeconds: 0.0,
        ),
        equals(initialVelocity),
      );

      final decayed1 = FilmicDialPhysics.evaluateInertialVelocity(
        initialVelocity: initialVelocity,
        elapsedSeconds: 0.2,
      );
      expect(decayed1, lessThan(initialVelocity));
      expect(decayed1, isPositive);

      final halted = FilmicDialPhysics.evaluateInertialVelocity(
        initialVelocity: initialVelocity,
        elapsedSeconds: 2.0,
      );
      expect(halted, equals(0.0));
    });
  });

  group('FilmicHapticService Throttling Tests', () {
    test(
      'triggerDetent throttles events within 28ms debounce window',
      () async {
        final haptic = FilmicHapticService.instance;
        haptic.clearHistory();

        await haptic.triggerDetent();
        expect(haptic.history.length, equals(1));
        expect(haptic.lastPattern, equals(HapticPattern.dialDetent));

        // Immediate subsequent trigger within 28ms should be skipped
        await haptic.triggerDetent();
        expect(haptic.history.length, equals(1));

        // Other patterns like evThird or shutterThump bypass detent throttle
        await haptic.trigger(HapticPattern.evThird);
        expect(haptic.history.length, equals(2));
        expect(haptic.lastPattern, equals(HapticPattern.evThird));

        haptic.clearHistory();
        expect(haptic.history, isEmpty);
      },
    );
  });

  group('Multi-Exposure Capture & Composite Tests', () {
    testWidgets(
      '2-Pass MultiExposure sequence stores latent frame 1 and composites on pass 2',
      (tester) async {
        installDefaultMockCameraChannel();
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        addTearDown(container.dispose);

        await selectCalibrationBench(container);

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        // Select 2x Multi-Exposure mode
        controller.selectCaptureMode(CaptureMode.multiExposure2x);
        var state = container.read(filmicStudioControllerProvider);
        expect(state.isMultiExposureMode, isTrue);
        expect(state.multiExposureSession.hasLatentFrames, isFalse);

        // Cycle blend modes
        controller.cycleMultiExposureBlendMode();
        state = container.read(filmicStudioControllerProvider);
        expect(
          state.multiExposureSession.blendMode,
          equals(CompositeBlendMode.average),
        );

        controller.setMultiExposureBlendMode(CompositeBlendMode.additive);
        state = container.read(filmicStudioControllerProvider);
        expect(
          state.multiExposureSession.blendMode,
          equals(CompositeBlendMode.additive),
        );

        // Pass 1: Shutter release stores latent frame 1
        await controller.triggerShutterCapture();
        state = container.read(filmicStudioControllerProvider);
        expect(state.captureStatus, isA<CaptureStatusSucceeded>());
        expect(state.multiExposureSession.hasLatentFrames, isTrue);
        expect(state.multiExposureSession.currentFrameCount, equals(1));
        expect(state.multiExposureSession.showGhostOverlay, isTrue);
        expect(state.multiExposureSession.latestFrame, isNotNull);
        expect(state.multiExposureSession.latestFrame!.frameIndex, equals(1));

        // Ghost overlay toggle
        controller.toggleMultiExposureGhostOverlay();
        state = container.read(filmicStudioControllerProvider);
        expect(state.multiExposureSession.showGhostOverlay, isFalse);
        controller.toggleMultiExposureGhostOverlay();
        state = container.read(filmicStudioControllerProvider);
        expect(state.multiExposureSession.showGhostOverlay, isTrue);

        // Pass 2: Shutter release composites frames 1 & 2
        await controller.triggerShutterCapture();
        state = container.read(filmicStudioControllerProvider);
        expect(state.captureStatus, isA<CaptureStatusSucceeded>());
        expect(state.multiExposureSession.hasLatentFrames, isFalse);
        expect(state.capturedRoll, hasLength(1));

        final compositeRecord = state.selectedCapture!;
        expect(
          compositeRecord.captureMode,
          equals(CaptureMode.multiExposure2x),
        );
        expect(compositeRecord.summary.hasNegative, isTrue);
      },
    );

    testWidgets('Darkroom multi-frame composite develops stacked negative', (
      tester,
    ) async {
      installDefaultMockCameraChannel();
      final locations = createTestStorageLocations();
      final container = createTestContainer(locations: locations);
      addTearDown(container.dispose);

      await selectCalibrationBench(container);

      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );

      // Capture 2 standard RAW frames
      controller.selectCaptureMode(CaptureMode.singleRawDng);
      await controller.triggerShutterCapture();
      await controller.triggerShutterCapture();

      var state = container.read(filmicStudioControllerProvider);
      expect(state.capturedRoll, hasLength(2));

      // Composite the 2 captures via Darkroom action
      await controller.developDarkroomComposite(
        selectedFrames: state.capturedRoll,
        blendMode: CompositeBlendMode.screen,
        autoEv: true,
      );

      state = container.read(filmicStudioControllerProvider);
      expect(state.captureStatus, isA<CaptureStatusSucceeded>());
      expect(state.capturedRoll, hasLength(3));
      expect(
        state.selectedCapture!.captureMode,
        equals(CaptureMode.multiExposure2x),
      );
    });

    testWidgets(
      'GhostExposureOverlay and MultiExposureHudBar render correctly',
      (tester) async {
        final session = MultiExposureSession(
          targetFrames: 2,
          latentFrames: <LatentExposureFrame>[
            LatentExposureFrame(
              frameIndex: 1,
              previewJpegBytes: Uint8List.fromList(<int>[
                0xFF,
                0xD8,
                0xFF,
                0xD9,
              ]),
              exposureTimeSec: 1.0 / 125.0,
              iso: 100,
              evCompensation: 0.0,
              capturedAt: DateTime.now(),
            ),
          ],
          blendMode: CompositeBlendMode.additive,
          autoEvCompensation: true,
          showGhostOverlay: true,
        );

        var blendCycled = false;
        var ghostToggled = false;
        var autoEvToggled = false;
        var sessionCanceled = false;

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Stack(
                children: <Widget>[
                  GhostExposureOverlay(
                    ghostBytes: session.latestFrame?.previewJpegBytes,
                    opacity: session.ghostOpacity,
                    blendMode: session.blendMode,
                    frameIndex: session.currentFrameCount,
                    targetFrames: session.targetFrames,
                    isVisible: session.showGhostOverlay,
                  ),
                  MultiExposureHudBar(
                    session: session,
                    onCycleBlendMode: () => blendCycled = true,
                    onToggleGhost: () => ghostToggled = true,
                    onToggleAutoEv: () => autoEvToggled = true,
                    onCancelSession: () => sessionCanceled = true,
                  ),
                ],
              ),
            ),
          ),
        );

        expect(find.byType(MultiExposureHudBar), findsOneWidget);
        expect(find.text('2/2'), findsOneWidget);
        expect(find.text('ADD'), findsNothing);
        expect(find.text('PASS 2/2'), findsNothing);

        await tester.tap(
          find.byKey(const Key('multi_exposure_blend_mode_button')),
        );
        expect(blendCycled, isTrue);

        await tester.tap(
          find.byKey(const Key('multi_exposure_ghost_toggle_button')),
        );
        expect(ghostToggled, isTrue);

        await tester.tap(
          find.byKey(const Key('multi_exposure_auto_ev_button')),
        );
        expect(autoEvToggled, isTrue);

        await tester.tap(find.byKey(const Key('multi_exposure_cancel_button')));
        expect(sessionCanceled, isTrue);
      },
    );

    testWidgets(
      'DarkroomCompositeBar renders controls and triggers callbacks',
      (tester) async {
        CompositeBlendMode? selectedBlend;
        var autoEvToggled = false;
        var developed = false;
        var selectionCleared = false;

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              bottomNavigationBar: DarkroomCompositeBar(
                selectedFrameCount: 3,
                blendMode: CompositeBlendMode.lighten,
                autoEv: true,
                isProcessing: false,
                onSelectBlendMode: (m) => selectedBlend = m,
                onToggleAutoEv: () => autoEvToggled = true,
                onDevelopComposite: () => developed = true,
                onClearSelection: () => selectionCleared = true,
              ),
            ),
          ),
        );

        expect(find.text('3 frames'), findsOneWidget);
        expect(find.text('3 FRAMES'), findsNothing);
        final blendBtn = find.byKey(
          const Key('darkroom_composite_blend_mode_button'),
        );
        expect(blendBtn, findsOneWidget);

        // Open blend mode MenuAnchor menu and select Screen
        await tester.tap(blendBtn);
        await tester.pumpAndSettle();
        await tester.tap(find.text(CompositeBlendMode.screen.label).last);
        await tester.pumpAndSettle();
        expect(selectedBlend, equals(CompositeBlendMode.screen));

        await tester.tap(
          find.byKey(const Key('darkroom_composite_auto_ev_chip')),
        );
        expect(autoEvToggled, isTrue);

        await tester.tap(
          find.byKey(const Key('darkroom_composite_develop_button')),
        );
        expect(developed, isTrue);

        await tester.tap(
          find.byKey(const Key('darkroom_composite_clear_selection_button')),
        );
        expect(selectionCleared, isTrue);
      },
    );

    testWidgets(
      'MultiExposureViewfinderOverlays renders conditionally based on session state',
      (tester) async {
        final container = createTestContainer();
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        final idleState = container.read(filmicStudioControllerProvider);

        // Inactive session: renders empty widget (SizedBox.shrink)
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: MultiExposureViewfinderOverlays(
                studioState: idleState,
                controller: controller,
              ),
            ),
          ),
        );

        expect(find.byType(GhostExposureOverlay), findsNothing);
        expect(find.byType(MultiExposureHudBar), findsNothing);

        // Active session with latent frames: renders overlays
        final activeSession = idleState.multiExposureSession.copyWith(
          targetFrames: 2,
          blendMode: CompositeBlendMode.screen,
          ghostOpacity: 0.5,
          showGhostOverlay: true,
          latentFrames: <LatentExposureFrame>[
            LatentExposureFrame(
              frameIndex: 1,
              previewJpegBytes: Uint8List.fromList(<int>[
                0xFF,
                0xD8,
                0xFF,
                0xD9,
              ]),
              exposureTimeSec: 0.01,
              iso: 100,
              evCompensation: 0.0,
              capturedAt: DateTime.now(),
            ),
          ],
        );
        final activeState = idleState.copyWith(
          captureMode: CaptureMode.multiExposure2x,
          multiExposureSession: activeSession,
        );

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: MultiExposureViewfinderOverlays(
                studioState: activeState,
                controller: controller,
              ),
            ),
          ),
        );

        expect(find.byType(GhostExposureOverlay), findsOneWidget);
        expect(find.byType(MultiExposureHudBar), findsOneWidget);
      },
    );
  });
}
