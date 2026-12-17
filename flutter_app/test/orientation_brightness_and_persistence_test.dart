import 'dart:typed_data';

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_overlay.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

const Size _hudTestViewport = Size(400, 500);

const double _swipeTravelPx = 96.0;

const double _longSwipeTravelPx = 320.0;

const double _fastFlingVelocityPxPerSec = 3200.0;

const Duration _postFlingSettle = Duration(milliseconds: 600);

const double orientTestEpsilon = 1e-4;

/// A deliberate pinch: both fingers rest longer than the long-press deadline
/// (`kLongPressTimeout`), then spread in small moves.
const Duration _slowPinchRest = Duration(milliseconds: 700);

const double _slowPinchStartHalfSpan = 30.0;

const double _slowPinchStepPx = 6.0;

const int _slowPinchSteps = 14;

const Duration _slowPinchMoveInterval = Duration(milliseconds: 16);

const double _slowPinchMinScale = 1.2;

/// Returns the screen-space drag vector in a portrait-locked window that
/// corresponds to a photographer's world-UP swipe for [orientation].
Offset _worldUpScreenDragFor(CaptureOrientation orientation, double distance) =>
    switch (orientation) {
      CaptureOrientation.deg0 => Offset(0.0, -distance),
      CaptureOrientation.deg90 => Offset(-distance, 0.0),
      CaptureOrientation.deg180 => Offset(0.0, distance),
      CaptureOrientation.deg270 => Offset(distance, 0.0),
    };

/// Returns the screen-space drag vector in a portrait-locked window that
/// corresponds to a photographer's world-LEFT swipe for [orientation].
Offset _worldLeftScreenDragFor(
  CaptureOrientation orientation,
  double distance,
) =>
    switch (orientation) {
      CaptureOrientation.deg0 => Offset(-distance, 0.0),
      CaptureOrientation.deg90 => Offset(0.0, distance),
      CaptureOrientation.deg180 => Offset(distance, 0.0),
      CaptureOrientation.deg270 => Offset(0.0, -distance),
    };

Future<void> _pumpHud(
  WidgetTester tester, {
  required double counterRotationTurns,
  required ValueChanged<int> onDragEvThirdStops,
  ValueChanged<double>? onPinchScale,
  ValueChanged<Offset>? onLongPressAeAfLock,
  ValueChanged<int>? onSwipeStock,
  bool splitCompareEnabled = false,
  double splitCompareRatio = 0.5,
  ValueChanged<double>? onUpdateSplitRatio,
  FocusExposureHudState hudState = const FocusExposureHudState(),
}) async {
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: Center(
          child: SizedBox(
            width: _hudTestViewport.width,
            height: _hudTestViewport.height,
            child: FocusExposureHudOverlay(
              hudState: hudState,
              previewBmpBytes: Uint8List(0),
              counterRotationTurns: counterRotationTurns,
              splitCompareEnabled: splitCompareEnabled,
              splitCompareRatio: splitCompareRatio,
              onUpdateSplitRatio: onUpdateSplitRatio,
              onTapFocusAndMeter: (_, __) {},
              onDragEvThirdStops: onDragEvThirdStops,
              onLongPressAeAfLock: onLongPressAeAfLock ?? (_) {},
              onPinchScale: onPinchScale ?? (_) {},
              onSwipeStock: onSwipeStock,
              onToggleLoupeMagnification: () {},
              onSnapHyperfocal: () {},
            ),
          ),
        ),
      ),
    ),
  );
  await tester.pump();
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Rotation-aware world-upright brightness & horizontal swipes', () {
    test(
      'rotateScreenDeltaToUpright maps world-up/down/left/right accurately '
      'across deg0, deg90, deg180, and deg270',
      () {
        for (final orientation in CaptureOrientation.values) {
          final turns = orientation.counterRotationTurns;
          final up = rotateScreenDeltaToUpright(
            _worldUpScreenDragFor(orientation, _swipeTravelPx),
            turns,
          );
          expect(up.dx, closeTo(0.0, orientTestEpsilon),
              reason: '$orientation up.dx');
          expect(
            up.dy,
            closeTo(-_swipeTravelPx, orientTestEpsilon),
            reason: '$orientation up.dy',
          );

          final down = rotateScreenDeltaToUpright(
            -_worldUpScreenDragFor(orientation, _swipeTravelPx),
            turns,
          );
          expect(
            down.dx,
            closeTo(0.0, orientTestEpsilon),
            reason: '$orientation down.dx',
          );
          expect(
            down.dy,
            closeTo(_swipeTravelPx, orientTestEpsilon),
            reason: '$orientation down.dy',
          );

          final left = rotateScreenDeltaToUpright(
            _worldLeftScreenDragFor(orientation, _swipeTravelPx),
            turns,
          );
          expect(
            left.dx,
            closeTo(-_swipeTravelPx, orientTestEpsilon),
            reason: '$orientation left.dx',
          );
          expect(
            left.dy,
            closeTo(0.0, orientTestEpsilon),
            reason: '$orientation left.dy',
          );
        }
      },
    );

    testWidgets(
      'swiping up/down in world space always adjusts brightness (EV) across '
      'all 4 CaptureOrientations without triggering film stock swipes',
      (tester) async {
        for (final orientation in CaptureOrientation.values) {
          final evDeltas = <int>[];
          final stockSteps = <int>[];
          await _pumpHud(
            tester,
            counterRotationTurns: orientation.counterRotationTurns,
            onDragEvThirdStops: evDeltas.add,
            onSwipeStock: stockSteps.add,
          );

          final gestureArea = find.byKey(
            const Key('focus_exposure_hud_gesture_area'),
          );

          // World-UP swipe -> brighter (+EV), zero stock swipes.
          await tester.drag(
            gestureArea,
            _worldUpScreenDragFor(orientation, _swipeTravelPx),
          );
          await tester.pump();
          final upSum = evDeltas.fold<int>(0, (a, b) => a + b);
          expect(
            upSum,
            greaterThan(0),
            reason: 'World-up swipe in $orientation must increase brightness',
          );
          expect(
            stockSteps,
            isEmpty,
            reason: 'World-up swipe in $orientation must never switch stock',
          );

          // World-DOWN swipe -> darker (-EV), zero stock swipes.
          evDeltas.clear();
          await tester.drag(
            gestureArea,
            -_worldUpScreenDragFor(orientation, _swipeTravelPx),
          );
          await tester.pump();
          final downSum = evDeltas.fold<int>(0, (a, b) => a + b);
          expect(
            downSum,
            lessThan(0),
            reason: 'World-down swipe in $orientation must decrease brightness',
          );
          expect(
            stockSteps,
            isEmpty,
            reason: 'World-down swipe in $orientation must never switch stock',
          );

          // World-LEFT swipe -> next stock (+1), zero EV nudge.
          evDeltas.clear();
          await tester.drag(
            gestureArea,
            _worldLeftScreenDragFor(orientation, _swipeTravelPx),
          );
          await tester.pump();
          expect(
            stockSteps,
            equals(const <int>[1]),
            reason: 'World-left swipe in $orientation must step next stock',
          );
          expect(
            evDeltas,
            isEmpty,
            reason: 'World-left swipe in $orientation must not nudge EV',
          );
        }
      },
    );

    testWidgets(
      'long horizontal drags and fast flings step at most 1 film stock per gesture with zero momentum',
      (tester) async {
        final stockSteps = <int>[];
        await _pumpHud(
          tester,
          counterRotationTurns: CaptureOrientation.deg0.counterRotationTurns,
          onDragEvThirdStops: (_) {},
          onSwipeStock: stockSteps.add,
        );
        final gestureArea = find.byKey(
          const Key('focus_exposure_hud_gesture_area'),
        );

        // 1. Wide 320px drag (more than 4x step distance) advances by exactly +1.
        await tester.drag(
          gestureArea,
          const Offset(-_longSwipeTravelPx, 0.0),
        );
        await tester.pump(_postFlingSettle);
        expect(stockSteps, equals(const <int>[1]));

        // 2. High-velocity 3200 px/s rightwards flick rewinds by exactly -1 with zero momentum ticks.
        stockSteps.clear();
        await tester.fling(
          gestureArea,
          const Offset(_longSwipeTravelPx, 0.0),
          _fastFlingVelocityPxPerSec,
        );
        await tester.pump();
        await tester.pump(_postFlingSettle);
        expect(stockSteps, equals(const <int>[-1]));
      },
    );

    testWidgets(
      'swiping up/down adjusts brightness even when splitCompareEnabled is '
      'active in both portrait and landscape orientations',
      (tester) async {
        for (final orientation in <CaptureOrientation>[
          CaptureOrientation.deg0,
          CaptureOrientation.deg90,
          CaptureOrientation.deg270,
        ]) {
          final evDeltas = <int>[];
          var splitRatio = 0.5;
          await _pumpHud(
            tester,
            counterRotationTurns: orientation.counterRotationTurns,
            splitCompareEnabled: true,
            splitCompareRatio: splitRatio,
            onUpdateSplitRatio: (r) => splitRatio = r.clamp(0.05, 0.95),
            onDragEvThirdStops: evDeltas.add,
          );

          final gestureArea = find.byKey(
            const Key('focus_exposure_hud_gesture_area'),
          );
          await tester.drag(
            gestureArea,
            _worldUpScreenDragFor(orientation, _swipeTravelPx),
          );
          await tester.pump();

          expect(
            evDeltas.fold<int>(0, (a, b) => a + b),
            greaterThan(0),
            reason:
                'World-up swipe with splitCompare active in $orientation must increase EV',
          );
          expect(
            splitRatio,
            closeTo(0.5, orientTestEpsilon),
            reason:
                'World-up swipe in $orientation must not move split curtain',
          );
        }
      },
    );

    testWidgets(
      'swiping up/down on outer letterbox bars adjusts brightness in landscape '
      'rotation without breaking interactive chrome',
      (tester) async {
        final evDeltas = <int>[];
        var histogramMode = false;
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Center(
                child: SizedBox(
                  width: 400,
                  height: 700,
                  child: StatefulBuilder(
                    builder: (context, setLocalState) => ViewfinderCanvas(
                      gradedBmpBytes: Uint8List(0),
                      ungradedBmpBytes: Uint8List(0),
                      frameWidth: 300,
                      frameHeight: 400,
                      gridMode: ViewfinderGridMode.none,
                      framingAspectRatio: FramingAspectRatio.ratio16x9,
                      framingViewMode: FramingViewMode.cropView,
                      splitCompareEnabled: false,
                      splitCompareRatio: 0.5,
                      falseColorEnabled: false,
                      focusDistanceM: 2.0,
                      stockCode: 'P400',
                      counterRotationTurns:
                          CaptureOrientation.deg90.counterRotationTurns,
                      onUpdateSplitRatio: (_) {},
                      onDragEvThirdStops: evDeltas.add,
                      showRangefinderHistogram: histogramMode,
                      onToggleRangefinderHistogram: () =>
                          setLocalState(() => histogramMode = !histogramMode),
                    ),
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        // Drag world-UP in deg90 (screen -dx) on the outer letterbox region.
        final canvasBox = tester.getRect(find.byType(ViewfinderCanvas));
        await tester.dragFrom(
          Offset(canvasBox.center.dx + 40.0, canvasBox.top + 24.0),
          const Offset(-_swipeTravelPx, 0),
        );
        await tester.pump();
        expect(evDeltas.fold<int>(0, (a, b) => a + b), greaterThan(0));
      },
    );

    testWidgets(
      'a slow two-finger pinch (fingers resting past the long-press deadline) '
      'still zooms and never toggles the AE/AF lock',
      (tester) async {
        final scales = <double>[];
        var lockToggles = 0;
        await _pumpHud(
          tester,
          counterRotationTurns: CaptureOrientation.deg0.counterRotationTurns,
          onDragEvThirdStops: (_) {},
          onPinchScale: scales.add,
          onLongPressAeAfLock: (_) => lockToggles++,
        );
        final center = tester.getCenter(
          find.byKey(const Key('focus_exposure_hud_gesture_area')),
        );
        const startOffset = Offset(_slowPinchStartHalfSpan, 0.0);
        final first = await tester.startGesture(center - startOffset);
        final second = await tester.startGesture(center + startOffset);
        await tester.pump(_slowPinchRest);
        for (var i = 1; i <= _slowPinchSteps; i++) {
          final offset =
              Offset(_slowPinchStartHalfSpan + i * _slowPinchStepPx, 0.0);
          await first.moveTo(center - offset);
          await second.moveTo(center + offset);
          await tester.pump(_slowPinchMoveInterval);
        }
        await first.up();
        await second.up();
        await tester.pump();

        expect(lockToggles, 0);
        expect(scales, isNotEmpty);
        expect(scales.last, greaterThan(_slowPinchMinScale));
      },
    );

    testWidgets(
      'standalone HudExposureBiasBadge counter-rotates with CaptureOrientation',
      (tester) async {
        await _pumpHud(
          tester,
          counterRotationTurns: CaptureOrientation.deg90.counterRotationTurns,
          hudState: const FocusExposureHudState(exposureBiasEv: 1.0),
          onDragEvThirdStops: (_) {},
        );

        final rotation = tester.widget<AnimatedRotation>(
          find.byKey(const Key('viewfinder_ev_bias_badge_rotation')),
        );
        expect(
          rotation.turns,
          closeTo(
              CaptureOrientation.deg90.counterRotationTurns, orientTestEpsilon),
        );
      },
    );
  });
}
