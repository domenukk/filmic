import 'dart:math' as math;

import 'package:filmic/main.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_grid_painter.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _portraitViewport = Size(430.0, 932.0);
const Size _landscapeViewport = Size(844.0, 390.0);
const double _coordTolerancePx = 0.25;
const double _zeroTurns = 0.0;
const double _quarterCcwTurns = -0.25;
const double _quarterCwTurns = 0.25;
const double _halfTurns = 0.5;
const double _physicalTiltRightNorm = 0.60;
const double _physicalTiltBottomNorm = 0.35;
const double _tilt10DegSin = 0.173648;
const double _tilt10DegCos = 0.984808;
// sin(10°) / sin(25°) = 0.4109, quantized to 0.41 by Rust `evaluate_plumb_level`.
const double _expectedTilt10DegNorm = 0.41;
const int _singleCrosshairSegments = 2;
const int _dualCrosshairSegments = 4;

class _RecordedSegment {
  const _RecordedSegment(this.p1, this.p2, this.color, this.strokeWidth);

  final Offset p1;
  final Offset p2;
  final Color color;
  final double strokeWidth;

  Offset get midpoint => Offset((p1.dx + p2.dx) * 0.5, (p1.dy + p2.dy) * 0.5);
}

class _PlumbRecorderCanvas extends Fake implements Canvas {
  final List<_RecordedSegment> segments = <_RecordedSegment>[];
  final List<(double, double, double)> _stack = <(double, double, double)>[];
  double _tx = 0.0;
  double _ty = 0.0;
  double _rad = 0.0;

  Offset _world(Offset p) => Offset(
    _tx + p.dx * math.cos(_rad) - p.dy * math.sin(_rad),
    _ty + p.dx * math.sin(_rad) + p.dy * math.cos(_rad),
  );

  @override
  void save() => _stack.add((_tx, _ty, _rad));

  @override
  void restore() {
    final (tx, ty, rad) = _stack.removeLast();
    _tx = tx;
    _ty = ty;
    _rad = rad;
  }

  @override
  void translate(double dx, double dy) {
    final mapped = _world(Offset(dx, dy));
    _tx = mapped.dx;
    _ty = mapped.dy;
  }

  @override
  void rotate(double radians) => _rad += radians;

  @override
  void drawLine(Offset p1, Offset p2, Paint paint) {
    segments.add(
      _RecordedSegment(_world(p1), _world(p2), paint.color, paint.strokeWidth),
    );
  }
}

ViewfinderGridPainter _plumbPainter({
  required double plumbXNorm,
  required double plumbYNorm,
  required double baseTurns,
  bool isLevel = false,
  bool isSettled = false,
}) => ViewfinderGridPainter(
  gridMode: ViewfinderGridMode.none,
  framingViewMode: FramingViewMode.cropView,
  cropFactor: 1.0,
  focusDistanceM: 1.5,
  splitCompareEnabled: false,
  splitCompareRatio: 0.5,
  showLevel: true,
  horizonLevelMode: HorizonLevelMode.plumb,
  isHorizonLevel: isLevel,
  isHorizonLevelSettled: isSettled,
  plumbXNorm: plumbXNorm,
  plumbYNorm: plumbYNorm,
  baseOrientationTurns: baseTurns,
);

ViewfinderGridPainter _mountedGridPainter(WidgetTester tester) {
  final painters = tester
      .widgetList<CustomPaint>(
        find.descendant(
          of: find.byType(ViewfinderCanvas),
          matching: find.byWidgetPredicate(
            (w) => w is CustomPaint && w.painter is ViewfinderGridPainter,
          ),
        ),
      )
      .map((w) => w.painter! as ViewfinderGridPainter)
      .toList(growable: false);
  final horizonPainters = painters
      .where((p) => p.paintHorizonOnly)
      .toList(growable: false);
  if (horizonPainters.isNotEmpty) {
    return horizonPainters.single;
  }
  return painters.single;
}

Offset _movingCrosshairCenter(
  _PlumbRecorderCanvas recorder, {
  bool exactDualSegments = true,
}) {
  if (exactDualSegments) {
    expect(recorder.segments.length, equals(_dualCrosshairSegments));
  } else {
    expect(
      recorder.segments.length,
      greaterThanOrEqualTo(_dualCrosshairSegments),
    );
  }
  final count = recorder.segments.length;
  final hMid = recorder.segments[count - 2].midpoint;
  final vMid = recorder.segments[count - 1].midpoint;
  expect(hMid.dx, closeTo(vMid.dx, _coordTolerancePx));
  expect(hMid.dy, closeTo(vMid.dy, _coordTolerancePx));
  return hMid;
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('2D Plumb Spirit Level Painter Coordinate Frame', () {
    test(
      'portrait-locked viewport maps rotated Rust plumb offsets back to the exact physical glass direction across Deg0, Deg90, Deg180, and Deg270',
      () {
        final center = Offset(
          _portraitViewport.width * 0.5,
          _portraitViewport.height * 0.5,
        );
        final expectedPhysicalOffset = const Offset(
          _physicalTiltRightNorm * LayoutConstants.plumbMaxOffsetPx,
          _physicalTiltBottomNorm * LayoutConstants.plumbMaxOffsetPx,
        );

        // Mirrors Rust `rotate_portrait_plumb_to_orientation(px, py, orientation)`
        // paired with `CaptureOrientation::counter_rotation_turns`.
        final orientationCases = <(String, double, double, double)>[
          ('Deg0', _physicalTiltRightNorm, _physicalTiltBottomNorm, _zeroTurns),
          (
            'Deg90',
            -_physicalTiltBottomNorm,
            _physicalTiltRightNorm,
            _quarterCcwTurns,
          ),
          (
            'Deg180',
            -_physicalTiltRightNorm,
            -_physicalTiltBottomNorm,
            _halfTurns,
          ),
          (
            'Deg270',
            _physicalTiltBottomNorm,
            -_physicalTiltRightNorm,
            _quarterCwTurns,
          ),
        ];

        for (final (label, plumbX, plumbY, baseTurns) in orientationCases) {
          final recorder = _PlumbRecorderCanvas();
          _plumbPainter(
            plumbXNorm: plumbX,
            plumbYNorm: plumbY,
            baseTurns: baseTurns,
          ).paint(recorder, _portraitViewport);

          final refMid = recorder.segments[0].midpoint;
          expect(
            refMid.dx,
            closeTo(center.dx, _coordTolerancePx),
            reason: '$label reference X',
          );
          expect(
            refMid.dy,
            closeTo(center.dy, _coordTolerancePx),
            reason: '$label reference Y',
          );

          final movingCenter = _movingCrosshairCenter(recorder);
          final actualDelta = movingCenter - center;
          expect(
            actualDelta.dx,
            closeTo(expectedPhysicalOffset.dx, _coordTolerancePx),
            reason: '$label physical glass X mismatch',
          );
          expect(
            actualDelta.dy,
            closeTo(expectedPhysicalOffset.dy, _coordTolerancePx),
            reason: '$label physical glass Y mismatch',
          );
        }
      },
    );

    test(
      'auto-rotated landscape viewport suppresses quarter-turn double rotation so plumb offsets move directly on screen',
      () {
        final center = Offset(
          _landscapeViewport.width * 0.5,
          _landscapeViewport.height * 0.5,
        );
        for (final baseTurns in const <double>[
          _quarterCcwTurns,
          _quarterCwTurns,
        ]) {
          final recorder = _PlumbRecorderCanvas();
          _plumbPainter(
            plumbXNorm: _physicalTiltRightNorm,
            plumbYNorm: _physicalTiltBottomNorm,
            baseTurns: baseTurns,
          ).paint(recorder, _landscapeViewport);

          final movingCenter = _movingCrosshairCenter(recorder);
          final delta = movingCenter - center;
          expect(
            delta.dx,
            closeTo(
              _physicalTiltRightNorm * LayoutConstants.plumbMaxOffsetPx,
              _coordTolerancePx,
            ),
          );
          expect(
            delta.dy,
            closeTo(
              _physicalTiltBottomNorm * LayoutConstants.plumbMaxOffsetPx,
              _coordTolerancePx,
            ),
          );
        }
      },
    );

    test(
      'level lock collapses to one green crosshair at viewport center and dims when settled',
      () {
        final center = Offset(
          _portraitViewport.width * 0.5,
          _portraitViewport.height * 0.5,
        );
        final activeRecorder = _PlumbRecorderCanvas();
        _plumbPainter(
          plumbXNorm: _physicalTiltRightNorm,
          plumbYNorm: _physicalTiltBottomNorm,
          baseTurns: _quarterCcwTurns,
          isLevel: true,
        ).paint(activeRecorder, _portraitViewport);

        expect(
          activeRecorder.segments.length,
          equals(_singleCrosshairSegments),
        );
        expect(
          activeRecorder.segments.first.midpoint.dx,
          closeTo(center.dx, _coordTolerancePx),
        );
        expect(
          activeRecorder.segments.first.midpoint.dy,
          closeTo(center.dy, _coordTolerancePx),
        );
        expect(
          activeRecorder.segments.first.color.toARGB32(),
          equals(
            FilmicColors.rangefinderGreenOk
                .withValues(alpha: LayoutConstants.plumbOkAlpha)
                .toARGB32(),
          ),
        );

        final settledRecorder = _PlumbRecorderCanvas();
        _plumbPainter(
          plumbXNorm: 0.0,
          plumbYNorm: 0.0,
          baseTurns: _quarterCcwTurns,
          isLevel: true,
          isSettled: true,
        ).paint(settledRecorder, _portraitViewport);
        expect(
          settledRecorder.segments.first.color.a,
          lessThan(activeRecorder.segments.first.color.a),
        );
      },
    );

    testWidgets(
      'sideways-to-flat transition on a portrait-locked phone moves the rendered plumb crosshair along the exact physical tilt for both screen-up (z < 0) and screen-down (z > 0)',
      (tester) async {
        await tester.binding.setSurfaceSize(_portraitViewport);
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[storageOverride(locations)],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final container = ProviderScope.containerOf(
          tester.element(find.byType(FilmicCameraApp)),
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.selectFeedSourceMode(
          CameraFeedSourceMode.calibrationBench,
        );
        await tester.pump();

        final center = Offset(
          _portraitViewport.width * 0.5,
          _portraitViewport.height * 0.5,
        );

        final uprightHoldVectors =
            <(String, GravityVector, CaptureOrientation)>[
              (
                'Deg90',
                const GravityVector(
                  x: 1.0,
                  y: 0.0,
                  z: 0.0,
                  source: GravitySource.gravity,
                ),
                CaptureOrientation.deg90,
              ),
              (
                'Deg270',
                const GravityVector(
                  x: -1.0,
                  y: 0.0,
                  z: 0.0,
                  source: GravitySource.gravity,
                ),
                CaptureOrientation.deg270,
              ),
            ];

        for (final (label, uprightGravity, expectedOrient)
            in uprightHoldVectors) {
          for (final zSign in const <double>[-1.0, 1.0]) {
            final pose = zSign < 0.0 ? 'screen-up' : 'screen-down';

            // Hold sideways upright so orientation latches to Deg90 / Deg270.
            controller.updateGravity(uprightGravity);
            await tester.pump();
            expect(
              container.read(filmicStudioControllerProvider).captureOrientation,
              equals(expectedOrient),
            );

            // Lay flat and tilt physical portrait right edge (+x_dev) down by 10°.
            controller.updateGravity(
              GravityVector(
                x: _tilt10DegSin,
                y: 0.0,
                z: zSign * _tilt10DegCos,
                source: GravitySource.gravity,
              ),
            );
            await tester.pump();

            final rightRecorder = _PlumbRecorderCanvas();
            _mountedGridPainter(tester).paint(rightRecorder, _portraitViewport);
            final rightDelta =
                _movingCrosshairCenter(
                  rightRecorder,
                  exactDualSegments: false,
                ) -
                center;
            final expectedShiftPx =
                _expectedTilt10DegNorm * LayoutConstants.plumbMaxOffsetPx;
            expect(
              rightDelta.dx,
              closeTo(expectedShiftPx, _coordTolerancePx),
              reason: '$label ($pose) +x_dev tilt must move dot right (+X)',
            );
            expect(
              rightDelta.dy.abs(),
              lessThan(_coordTolerancePx),
              reason:
                  '$label ($pose) +x_dev tilt must have zero vertical drift',
            );

            // Tilt physical portrait bottom edge (-y_dev) down by 10°.
            controller.updateGravity(
              GravityVector(
                x: 0.0,
                y: -_tilt10DegSin,
                z: zSign * _tilt10DegCos,
                source: GravitySource.gravity,
              ),
            );
            await tester.pump();

            final bottomRecorder = _PlumbRecorderCanvas();
            _mountedGridPainter(
              tester,
            ).paint(bottomRecorder, _portraitViewport);
            final bottomDelta =
                _movingCrosshairCenter(
                  bottomRecorder,
                  exactDualSegments: false,
                ) -
                center;
            expect(
              bottomDelta.dy,
              closeTo(expectedShiftPx, _coordTolerancePx),
              reason: '$label ($pose) -y_dev tilt must move dot down (+Y)',
            );
            expect(
              bottomDelta.dx.abs(),
              lessThan(_coordTolerancePx),
              reason:
                  '$label ($pose) -y_dev tilt must have zero horizontal drift',
            );
          }
        }
      },
    );
  });
}
