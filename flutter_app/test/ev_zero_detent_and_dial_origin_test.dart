import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/features/dials/filmic_dial_physics.dart';
import 'package:filmic/src/features/dials/rotary_dial_wheel.dart';
import 'package:filmic/src/features/viewfinder/focus_exposure_hud_overlay.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  const stepPx = LayoutConstants.focusReticleEvThirdStopStep;
  const detentPx =
      stepPx * LayoutConstants.focusReticleEvZeroDetentStepMultiplier;
  const tolerance = 1e-9;

  group('resolveEvDragThirdStops', () {
    test('holds 0 EV until the detent travel is exceeded', () {
      final held = resolveEvDragThirdStops(
        accumulatedPx: detentPx - 1.0,
        currentThirdStops: 0,
      );
      expect(held.thirdStops, 0);
      expect(held.remainderPx, closeTo(detentPx - 1.0, tolerance));

      final released = resolveEvDragThirdStops(
        accumulatedPx: detentPx + 1.0,
        currentThirdStops: 0,
      );
      expect(released.thirdStops, 1);
      expect(released.remainderPx, closeTo(1.0, tolerance));
    });

    test('leaves 0 EV downward with the same travel', () {
      final released = resolveEvDragThirdStops(
        accumulatedPx: -(detentPx + stepPx + 2.0),
        currentThirdStops: 0,
      );
      expect(released.thirdStops, -2);
      expect(released.remainderPx, closeTo(-2.0, tolerance));
    });

    test('steps normally away from 0 EV', () {
      final stepped = resolveEvDragThirdStops(
        accumulatedPx: stepPx * 2.0 + 3.0,
        currentThirdStops: 3,
      );
      expect(stepped.thirdStops, 2);
      expect(stepped.remainderPx, closeTo(3.0, tolerance));

      final below = resolveEvDragThirdStops(
        accumulatedPx: stepPx - 1.0,
        currentThirdStops: -2,
      );
      expect(below.thirdStops, 0);
      expect(below.remainderPx, closeTo(stepPx - 1.0, tolerance));
    });

    test(
      'a drag that would cross 0 EV stops on it and drops the overshoot',
      () {
        final fromAbove = resolveEvDragThirdStops(
          accumulatedPx: -stepPx * 5.0,
          currentThirdStops: 2,
        );
        expect(fromAbove.thirdStops, -2);
        expect(fromAbove.remainderPx, 0.0);

        final fromBelow = resolveEvDragThirdStops(
          accumulatedPx: stepPx * 1.5,
          currentThirdStops: -1,
        );
        expect(fromBelow.thirdStops, 1);
        expect(fromBelow.remainderPx, 0.0);
      },
    );

    test('a drag toward 0 EV that stops short keeps stepping', () {
      final partial = resolveEvDragThirdStops(
        accumulatedPx: -stepPx * 1.5,
        currentThirdStops: 3,
      );
      expect(partial.thirdStops, -1);
      expect(partial.remainderPx, closeTo(-stepPx * 0.5, tolerance));
    });

    test('evBiasToThirdStops rounds exposure bias to whole thirds', () {
      expect(evBiasToThirdStops(0.0), 0);
      expect(evBiasToThirdStops(1.0), 3);
      expect(evBiasToThirdStops(-0.6667), -2);
    });
  });

  group('FilmicDialPhysics.applyOriginDetent', () {
    const origin = 0.5;
    const hold = FilmicDialPhysics.originDetentHoldNorm;

    test('rests on the origin until the hold travel accumulates', () {
      final first = FilmicDialPhysics.applyOriginDetent(
        currentNorm: origin,
        deltaNorm: hold * 0.6,
        originNorm: origin,
        holdNorm: 0.0,
      );
      expect(first.nextNorm, origin);
      expect(first.holdNorm, closeTo(hold * 0.6, tolerance));

      final second = FilmicDialPhysics.applyOriginDetent(
        currentNorm: origin,
        deltaNorm: hold * 0.6,
        originNorm: origin,
        holdNorm: first.holdNorm,
      );
      expect(second.nextNorm, closeTo(origin + hold * 0.2, tolerance));
      expect(second.holdNorm, 0.0);
    });

    test('reversing direction on the origin cancels accumulated travel', () {
      final back = FilmicDialPhysics.applyOriginDetent(
        currentNorm: origin,
        deltaNorm: -hold * 0.5,
        originNorm: origin,
        holdNorm: hold * 0.8,
      );
      expect(back.nextNorm, origin);
      expect(back.holdNorm, closeTo(hold * 0.3, tolerance));
    });

    test('a drag reaching or crossing the origin stops on it', () {
      final crossing = FilmicDialPhysics.applyOriginDetent(
        currentNorm: 0.46,
        deltaNorm: 0.2,
        originNorm: origin,
        holdNorm: 0.0,
      );
      expect(crossing.nextNorm, origin);
      expect(crossing.holdNorm, 0.0);
    });

    test('moves freely away from the origin', () {
      final free = FilmicDialPhysics.applyOriginDetent(
        currentNorm: 0.7,
        deltaNorm: 0.1,
        originNorm: origin,
        holdNorm: 0.0,
      );
      expect(free.nextNorm, closeTo(0.8, tolerance));

      final toward = FilmicDialPhysics.applyOriginDetent(
        currentNorm: 0.7,
        deltaNorm: -0.1,
        originNorm: origin,
        holdNorm: 0.0,
      );
      expect(toward.nextNorm, closeTo(0.6, tolerance));
    });

    test('an origin at the range start still holds before leaving', () {
      final held = FilmicDialPhysics.applyOriginDetent(
        currentNorm: 0.0,
        deltaNorm: hold * 0.5,
        originNorm: 0.0,
        holdNorm: 0.0,
      );
      expect(held.nextNorm, 0.0);
    });
  });

  group('RotaryDialWheel origin detent integration', () {
    const double trackWidth = 240.0;
    const double wheelHeight = 44.0;
    const double centerOrigin = 0.5;
    const double stockOffsetOrigin = 0.54125;
    const double leftStartNorm = 0.38;
    const double sweepRightDx = 70.0;
    const double microHoldDx = 3.0;
    const double breakoutDx = 18.0;
    const int frameStepMs = 16;

    testWidgets(
      'stops on center 0.5 and calibrated Film Sim home detent during horizontal drag, while moving freely when defaultNormalizedPosition is null',
      (tester) async {
        for (final origin in <double>[centerOrigin, stockOffsetOrigin]) {
          var norm = leftStartNorm;
          await tester.pumpWidget(
            MaterialApp(
              home: Scaffold(
                body: Center(
                  child: SizedBox(
                    width: trackWidth,
                    height: wheelHeight,
                    child: StatefulBuilder(
                      builder: (context, setState) => RotaryDialWheel(
                        parameterCode: 'EV',
                        parameterLabel: 'Exposure Comp',
                        formattedValue: '0.0 EV',
                        normalizedPosition: norm,
                        defaultNormalizedPosition: origin,
                        onStepDelta: (_) {},
                        onChangedNormalized: (v) => setState(() => norm = v),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          );

          final area = find.byKey(const Key('rotary_dial_gesture_area'));
          final drag = await tester.startGesture(tester.getCenter(area));
          await tester.pump(const Duration(milliseconds: frameStepMs));

          await drag.moveBy(const Offset(sweepRightDx, 0.0));
          await tester.pump(const Duration(milliseconds: frameStepMs));
          expect(norm, closeTo(origin, 1e-5));

          await drag.moveBy(const Offset(microHoldDx, 0.0));
          await tester.pump(const Duration(milliseconds: frameStepMs));
          expect(norm, closeTo(origin, 1e-5));

          await drag.moveBy(const Offset(breakoutDx, 0.0));
          await tester.pump(const Duration(milliseconds: frameStepMs));
          expect(norm, greaterThan(origin + 0.01));
          await drag.up();
          await tester.pump(const Duration(milliseconds: 350));
        }

        // Unipolar dial with no `defaultNormalizedPosition` (`SS` / `ISO` / `MF`) sweeps freely past 0.5:
        var unipolarNorm = leftStartNorm;
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Center(
                child: SizedBox(
                  width: trackWidth,
                  height: wheelHeight,
                  child: StatefulBuilder(
                    builder: (context, setState) => RotaryDialWheel(
                      parameterCode: 'SS',
                      parameterLabel: 'Shutter Speed',
                      formattedValue: '1/125',
                      normalizedPosition: unipolarNorm,
                      onStepDelta: (_) {},
                      onChangedNormalized: (v) =>
                          setState(() => unipolarNorm = v),
                    ),
                  ),
                ),
              ),
            ),
          ),
        );

        final ssArea = find.byKey(const Key('rotary_dial_gesture_area'));
        final ssDrag = await tester.startGesture(tester.getCenter(ssArea));
        await tester.pump(const Duration(milliseconds: frameStepMs));
        await ssDrag.moveBy(const Offset(sweepRightDx, 0.0));
        await tester.pump(const Duration(milliseconds: frameStepMs));
        expect(unipolarNorm, greaterThan(centerOrigin + 0.05));
        await ssDrag.up();
        await tester.pump(const Duration(milliseconds: 350));
      },
    );
  });
}
