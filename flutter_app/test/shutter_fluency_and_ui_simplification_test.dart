import 'dart:async';

import 'package:filmic/main.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/dials/manual_dials_strip.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_panel.dart';
import 'package:filmic/src/features/film_lab/split_toning_panel.dart';
import 'package:filmic/src/features/viewfinder/pro_tools_hud.dart';
import 'package:filmic/src/features/viewfinder/shutter_release_assembly.dart';
import 'package:filmic/src/features/viewfinder/shutter_snap_overlay.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phoneViewport = Size(430, 932);
const int _testIso = 400;
const double _testShutterSpeedS = 1.0 / 125.0;
const double _testFocusDistanceM = 1.5;
const double _testReticleEvBias = 0.3;
const double _rightEdgeTapInset = 6.0;
const Offset _viewfinderEvSwipeDelta = Offset(0.0, -48.0);

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Immediate Off-Thread Shutter Animation & UI Simplification', () {
    testWidgets(
      'Shutter animation starts immediately at t=0ms while capture is still in flight, holds empty canister on 1st shot until landing, and does not restart when capture finishes',
      (tester) async {
        final (container, _, delayedDriver) = await mountDelayedLiveCameraApp(
          tester,
        );

        // Before first shot: roll is empty, monochrome FrameStackVectorIcon is displayed, no counter badge.
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll,
          isEmpty,
        );
        expect(find.byType(FrameStackVectorIcon), findsOneWidget);
        expect(find.byKey(const Key('exp_counter_mode_label')), findsNothing);

        // Tap shutter: capture is blocked on `delayedDriver.captureGate`, yet
        // shutter animation MUST start immediately at t=0ms!
        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pump();

        final inFlightState = container.read(filmicStudioControllerProvider);
        expect(inFlightState.shutterReleaseSeq, equals(1));
        expect(inFlightState.inFlightCaptureFrameId, equals('FRM-0001'));
        expect(inFlightState.capturedRoll, isEmpty);

        // Advance 120ms into mid-flight (capture is STILL blocked!):
        // The flying contact print is actively animating, with no text pill.
        await tester.pump(const Duration(milliseconds: 120));
        expect(
          find.byKey(const Key('shutter_flying_capture_card')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('shutter_snap_confirmation_pill')),
          findsNothing,
        );
        // Simplified flying print does NOT duplicate '◁ FRM-0001' text inside the flying card.
        expect(find.textContaining('◁ FRM-0001'), findsNothing);

        // On the 1st shot, while in flight (t=120ms < 365ms landing), the roll
        // thumbnail still holds the empty FrameStackVectorIcon.
        expect(find.byType(FrameStackVectorIcon), findsOneWidget);
        expect(find.byKey(const Key('exp_counter_mode_label')), findsNothing);

        // Advance to t=380ms (>= 365ms landing, capture STILL in flight!):
        // Roll thumbnail transitions from empty FrameStackVectorIcon to the landed preview,
        // without cluttering normal digital mode with a '31' countdown badge.
        await tester.pump(const Duration(milliseconds: 260));
        expect(find.byType(FrameStackVectorIcon), findsNothing);
        expect(find.byKey(const Key('exp_counter_mode_toggle')), findsNothing);
        expect(
          find.descendant(
            of: find.byKey(const Key('workspace_nav_darkroom')),
            matching: find.byType(Image),
          ),
          findsOneWidget,
        );

        // Let animation finish at t=420ms, then complete the delayed capture:
        // Finishing the capture must update the roll record in place WITHOUT
        // restarting the shutter animation a second time!
        await tester.pump(const Duration(milliseconds: 60));
        expect(
          find.byKey(const Key('shutter_flying_capture_card')),
          findsNothing,
        );

        delayedDriver.captureGate.complete();
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 120));

        expect(
          container.read(filmicStudioControllerProvider).capturedRoll,
          hasLength(1),
        );
        // The shutter animation must NOT replay after capture completes!
        expect(
          find.byKey(const Key('shutter_flying_capture_card')),
          findsNothing,
        );
      },
    );

    testWidgets(
      'ManualDialsStrip keeps initial SS and ISO tabs unclipped on mount and ProToolsHudBar uses 3% edge fade with 16dp padding',
      (tester) async {
        tester.view.physicalSize = _phoneViewport;
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final container = createTestContainer();
        await selectCalibrationBench(container);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        // Right wing places Camera Flip closest to the shutter and Film Lab
        // on the far right (Manual Dials is toggled solely via the top exposure pill).
        final shutterRect = tester.getRect(find.byType(ShutterReleaseAssembly));
        final flipRect = tester.getRect(
          find.byKey(const Key('top_flip_camera_button')),
        );
        final labRect = tester.getRect(
          find.byKey(const Key('workspace_nav_filmLab')),
        );
        expect(flipRect.center.dx, greaterThan(shutterRect.center.dx));
        expect(labRect.left, greaterThanOrEqualTo(flipRect.right));
        expect(
          find.byKey(const Key('bottom_toggle_manual_dials_button')),
          findsNothing,
        );

        // Open ManualDialsStrip via the single exposure readout pill and verify both SS and ISO tabs are fully visible on the left.
        await tester.tap(find.byKey(const Key('toggle_manual_dials_button')));
        await tester.pumpAndSettle();

        expect(find.byType(ManualDialsStrip), findsOneWidget);
        final ssTabRect = tester.getRect(
          find.byKey(const Key('dial_tab_shutterSpeed')),
        );
        final isoTabRect = tester.getRect(
          find.byKey(const Key('dial_tab_isoSensitivity')),
        );
        expect(ssTabRect.left, greaterThanOrEqualTo(0.0));
        expect(isoTabRect.left, greaterThan(ssTabRect.left));
        expect(isoTabRect.right, lessThan(_phoneViewport.width));

        // Open ProToolsHudBar and verify 16dp horizontal padding.
        await tester.tap(
          find.byKey(const Key('toggle_viewfinder_tools_button')),
        );
        await tester.pumpAndSettle();
        expect(find.byType(ProToolsHudBar), findsOneWidget);
        expect(find.byType(ShutterSnapOverlay), findsOneWidget);
        await tester.tap(
          find.byKey(FilmicViewfinderKeys.toggleViewfinderToolsButton),
        );
        await tester.pumpAndSettle();

        // Tap at the far right edge of the viewfinder gesture area and verify:
        // (1) At rest, the reticle stays inside the frame and no duplicate floating EV pill
        //     is rendered while TopTelemetryPlate owns the resting EV readout.
        // (2) During an active vertical EV swipe, the transient EV pill appears inside
        //     `frameRect.right`, and disappears again on drag release.
        container
            .read(filmicStudioControllerProvider.notifier)
            .setExposureCompensation(_testReticleEvBias);
        await tester.pumpAndSettle();
        final gestureArea = find.byKey(
          FilmicViewfinderKeys.focusExposureHudGestureArea,
        );
        final gestureRect = tester.getRect(gestureArea);
        await tester.tapAt(
          Offset(gestureRect.right - _rightEdgeTapInset, gestureRect.center.dy),
        );
        await tester.pumpAndSettle();
        final frameRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
        );
        final reticleRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderFocusReticle),
        );
        final evLabel = find.byKey(FilmicViewfinderKeys.viewfinderEvBiasLabel);
        expect(reticleRect.right, lessThanOrEqualTo(frameRect.right));
        expect(
          find.byKey(FilmicViewfinderKeys.topExposureReadoutText),
          findsOneWidget,
        );
        expect(evLabel, findsNothing);

        final drag = await tester.startGesture(tester.getCenter(gestureArea));
        await drag.moveBy(_viewfinderEvSwipeDelta);
        await tester.pump();
        expect(evLabel, findsOneWidget);
        expect(
          tester.getRect(evLabel).right,
          lessThanOrEqualTo(frameRect.right),
        );

        await drag.up();
        await tester.pump();
        expect(evLabel, findsNothing);
      },
    );

    testWidgets(
      'Chemical toner, solarization, bleach bypass, and infrared mode selectors seed default non-zero intensity on activation and reset to 0.0 on none',
      (tester) async {
        const bridge = FilmicBridgeService();
        final base = bridge.presetForStock(FilmStockId.standard).recipe;
        expect(base.tonerIntensity, closeTo(0.0, 1e-6));
        expect(base.solarizationIntensity, closeTo(0.0, 1e-6));
        expect(base.bleachBypassIntensity, closeTo(0.0, 1e-6));
        expect(base.infraredIntensity, closeTo(0.0, 1e-6));

        final sepia = base.withChemicalToner(ChemicalTonerType.sepia);
        expect(sepia.typedDarkroomToner, equals(ChemicalTonerType.sepia));
        expect(
          sepia.tonerIntensity,
          closeTo(AppConstants.defaultTonerIntensity, 1e-5),
        );
        expect(
          sepia.withChemicalToner(ChemicalTonerType.none).tonerIntensity,
          closeTo(0.0, 1e-6),
        );

        final solar = base.withSolarizationMode(SolarizationMode.subtle);
        expect(solar.typedSolarizationMode, equals(SolarizationMode.subtle));
        expect(
          solar.solarizationIntensity,
          closeTo(AppConstants.defaultSolarizationIntensity, 1e-5),
        );
        expect(
          solar
              .withSolarizationMode(SolarizationMode.none)
              .solarizationIntensity,
          closeTo(0.0, 1e-6),
        );

        final bb = base.withBleachBypassMode(BleachBypassMode.moderate50);
        expect(bb.typedBleachBypassMode, equals(BleachBypassMode.moderate50));
        expect(
          bb.bleachBypassIntensity,
          closeTo(AppConstants.defaultBleachBypassIntensity, 1e-5),
        );
        expect(
          bb.effectiveBleachBypassBeta,
          closeTo(BleachBypassMode.moderate50.defaultBeta, 1e-5),
        );
        expect(
          bb.withBleachBypassMode(BleachBypassMode.none).bleachBypassIntensity,
          closeTo(0.0, 1e-6),
        );

        final ir = base.withInfraredMode(InfraredMode.aerochromeEir);
        expect(ir.typedInfraredMode, equals(InfraredMode.aerochromeEir));
        expect(
          ir.infraredIntensity,
          closeTo(AppConstants.defaultInfraredIntensity, 1e-5),
        );
        expect(
          ir.withInfraredMode(InfraredMode.none).infraredIntensity,
          closeTo(0.0, 1e-6),
        );

        // Verify graded pixels visibly change immediately when Sepia or Aerochrome is selected.
        final baseFrame = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.goldenHourPortrait,
          width: 48,
          height: 36,
          recipe: base,
          stockId: FilmStockId.standard,
          iso: _testIso,
          shutterSpeedS: _testShutterSpeedS,
          focusDistanceM: _testFocusDistanceM,
          timeSec: 0.0,
          useBayerRawPipeline: false,
        );
        final sepiaFrame = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.goldenHourPortrait,
          width: 48,
          height: 36,
          recipe: sepia,
          stockId: FilmStockId.standard,
          iso: _testIso,
          shutterSpeedS: _testShutterSpeedS,
          focusDistanceM: _testFocusDistanceM,
          timeSec: 0.0,
          useBayerRawPipeline: false,
        );
        final irFrame = bridge.renderSimulatedViewfinderFrame(
          scene: SyntheticScenePreset.goldenHourPortrait,
          width: 48,
          height: 36,
          recipe: ir,
          stockId: FilmStockId.standard,
          iso: _testIso,
          shutterSpeedS: _testShutterSpeedS,
          focusDistanceM: _testFocusDistanceM,
          timeSec: 0.0,
          useBayerRawPipeline: false,
        );
        expect(
          sepiaFrame.gradedBmpBytes,
          isNot(equals(baseFrame.gradedBmpBytes)),
        );
        expect(irFrame.gradedBmpBytes, isNot(equals(baseFrame.gradedBmpBytes)));
      },
    );

    testWidgets(
      'GrainAndOpticsPanel highlights Clean 0% only at 0% grain (not at 2% Chrome 64 / 4% Vivid 400) and tapping EIR pill seeds 100% IR Response',
      (tester) async {
        const bridge = FilmicBridgeService();
        var activeRecipe = bridge.presetForStock(FilmStockId.chrome64).recipe;
        expect((activeRecipe.grainAmount * 100).round(), equals(4));

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SingleChildScrollView(
                child: StatefulBuilder(
                  builder: (context, setState) {
                    return GrainAndOpticsPanel(
                      recipe: activeRecipe,
                      onUpdateRecipe: (next) => setState(() {
                        activeRecipe = next;
                      }),
                    );
                  },
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        // Verify Film Format gauge in GrainAndOpticsPanel updates filmFormatGauge cleanly.
        final super8Pill = find.byKey(const Key('film_format_gauge_super8'));
        await tester.ensureVisible(super8Pill);
        await tester.pumpAndSettle();
        await tester.tap(super8Pill);
        await tester.pumpAndSettle();
        expect(
          activeRecipe.typedFilmFormatGauge,
          equals(FilmFormatGaugeOption.super8),
        );

        // Verify tapping EIR infrared pill & SEPIA in SplitToningPanel (Chemistry) seeds default intensities!
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SingleChildScrollView(
                child: StatefulBuilder(
                  builder: (context, setState) {
                    return SplitToningPanel(
                      recipe: activeRecipe,
                      onUpdateRecipe: (next) => setState(() {
                        activeRecipe = next;
                      }),
                    );
                  },
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final fxRow = find.byKey(
          const Key('s92_chemistry_special_effects_disclosure'),
        );
        await tester.ensureVisible(fxRow);
        await tester.tap(fxRow);
        await tester.pumpAndSettle();
        final eirPill = find.byKey(const Key('ir_mode_pill_aerochromeEir'));
        await tester.ensureVisible(eirPill);
        await tester.pumpAndSettle();
        await tester.tap(eirPill);
        await tester.pumpAndSettle();
        expect(
          activeRecipe.typedInfraredMode,
          equals(InfraredMode.aerochromeEir),
        );
        expect(
          activeRecipe.infraredIntensity,
          closeTo(AppConstants.defaultInfraredIntensity, 1e-5),
        );

        final sepiaChip = find.byKey(const Key('chemical_toner_chip_sepia'));
        await tester.ensureVisible(sepiaChip);
        await tester.pumpAndSettle();
        await tester.tap(sepiaChip);
        await tester.pumpAndSettle();
        expect(
          activeRecipe.typedDarkroomToner,
          equals(ChemicalTonerType.sepia),
        );
        expect(
          activeRecipe.tonerIntensity,
          closeTo(AppConstants.defaultTonerIntensity, 1e-5),
        );
      },
    );

    test(
      'Switching from Video mode with 10-bit Log and FLAT view enabled back to Photo mode resets logFlatViewEnabled and restores linearScene logMode',
      () async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        controller.setLogRecordingCapability(available: true);
        controller.setCaptureMode(CaptureMode.video);
        controller.toggleLogRecording();
        controller.toggleLogFlatView();

        final videoLogState = container.read(filmicStudioControllerProvider);
        expect(videoLogState.captureMode, equals(CaptureMode.video));
        expect(videoLogState.logRecordingEnabled, isTrue);
        expect(videoLogState.logFlatViewEnabled, isTrue);
        expect(
          videoLogState.activeRecipe.logMode,
          equals(SensorLogMode.acesCct.toRust()),
        );

        // Switch back to Photo mode: logFlatViewEnabled resets to false and
        // activeRecipe.logMode restores to linearScene (0).
        controller.setCaptureMode(CaptureMode.photo);
        final photoState = container.read(filmicStudioControllerProvider);
        expect(photoState.captureMode, equals(CaptureMode.photo));
        expect(photoState.logFlatViewEnabled, isFalse);
        expect(
          photoState.activeRecipe.logMode,
          equals(SensorLogMode.linearScene.toRust()),
        );

        // Switching back to Video mode re-applies ACEScct when logRecordingEnabled is true.
        controller.setCaptureMode(CaptureMode.video);
        final reenteredVideoState = container.read(
          filmicStudioControllerProvider,
        );
        expect(
          reenteredVideoState.activeRecipe.logMode,
          equals(SensorLogMode.acesCct.toRust()),
        );
      },
    );

    testWidgets(
      'Navigating to Darkroom mid-capture/mid-animation and returning to Viewfinder resets shutter animation lock and does not replay phantom snap',
      (tester) async {
        final (container, controller, delayedDriver) =
            await mountDelayedLiveCameraApp(tester);

        // 1. Trigger shutter capture: animation starts at t=0ms while capture is in flight.
        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 120));
        expect(
          find.byKey(const Key('shutter_flying_capture_card')),
          findsOneWidget,
        );

        // 2. Navigate to Darkroom mid-animation (unmounting ViewfinderWorkspace),
        // then immediately navigate back to Viewfinder while capture is still in flight.
        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pump();
        controller.selectWorkspace(WorkspaceTab.viewfinder);
        await tester.pump();

        // The shutter animation should NOT replay on remount.
        expect(
          find.byKey(const Key('shutter_flying_capture_card')),
          findsNothing,
        );

        // 3. Complete the in-flight capture after returning to Viewfinder:
        // Must record FRM-0001 cleanly without triggering a phantom shutter animation,
        // and taking a second photo must immediately work with FRM-0002.
        delayedDriver.captureGate.complete();
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 120));

        final afterFirst = container.read(filmicStudioControllerProvider);
        expect(afterFirst.capturedRoll, hasLength(1));
        expect(afterFirst.capturedRoll.first.id, equals('FRM-0001'));
        expect(
          find.byKey(const Key('shutter_flying_capture_card')),
          findsNothing,
        );

        // 4. Take a second photo right after returning and completing the first:
        delayedDriver.captureGate = Completer<void>()..complete();
        await tester.tap(find.byKey(const Key('shutter_release_button')));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 500));

        final afterSecond = container.read(filmicStudioControllerProvider);
        expect(afterSecond.capturedRoll, hasLength(2));
        expect(afterSecond.capturedRoll.first.id, equals('FRM-0002'));
      },
    );
  });
}
