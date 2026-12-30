import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/features/darkroom/darkroom_interactive_viewer.dart';
import 'package:filmic/src/features/darkroom/darkroom_zoomed_edge_pull.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

const double _viewportWidth = 400.0;
const double _viewportHeight = 600.0;
const Size _viewportSize = Size(_viewportWidth, _viewportHeight);
const Key _gestureKey = Key('zoomed_edge_page_turn_viewer');
const Duration _frame = Duration(milliseconds: 16);
const Duration _restBeforeRelease = Duration(milliseconds: 300);
const int _dragSteps = 40;

/// Horizontal pan that brings a photo double-tap-zoomed at its centre to its left or right edge.
const double _centreToEdgeDx =
    _viewportWidth * (LayoutConstants.doubleTapZoomFactor - 1.0) / 2.0;

class _PageTurnLog {
  int next = 0;
  int previous = 0;
}

Future<_PageTurnLog> _pumpViewer(
  WidgetTester tester, {
  bool canSwipeNext = true,
}) async {
  final log = _PageTurnLog();
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: Center(
          child: SizedBox.fromSize(
            size: _viewportSize,
            child: DarkroomInteractiveViewer(
              gestureDetectorKey: _gestureKey,
              contentId: 'frame_a',
              canSwipeNext: canSwipeNext,
              onSwipeNext: () => log.next += 1,
              onSwipePrevious: () => log.previous += 1,
              child: const ColoredBox(color: Colors.blueGrey),
            ),
          ),
        ),
      ),
    ),
  );
  return log;
}

double _zoomScale(WidgetTester tester) => tester
    .widget<InteractiveViewer>(find.byType(InteractiveViewer))
    .transformationController!
    .value
    .getMaxScaleOnAxis();

Future<void> _doubleTapZoomAtCentre(WidgetTester tester) async {
  final centre = tester.getCenter(find.byKey(_gestureKey));
  await tester.tapAt(centre);
  await tester.pump(const Duration(milliseconds: 50));
  await tester.tapAt(centre);
  await tester.pumpAndSettle();
  expect(
    _zoomScale(tester),
    closeTo(LayoutConstants.doubleTapZoomFactor, 0.05),
  );
}

/// Drags one finger by [totalDx] in small steps, then rests before lifting so the release
/// carries no fling velocity.
Future<void> _slowHorizontalDrag(WidgetTester tester, double totalDx) async {
  final gesture = await tester.startGesture(
    tester.getCenter(find.byKey(_gestureKey)),
  );
  for (var step = 0; step < _dragSteps; step++) {
    await gesture.moveBy(Offset(totalDx / _dragSteps, 0.0));
    await tester.pump(_frame);
  }
  await tester.pump(_restBeforeRelease);
  await gesture.up();
  await tester.pumpAndSettle();
}

void main() {
  group('ZoomedEdgePull', () {
    test('a photo that follows the finger never builds a pull', () {
      final pull = ZoomedEdgePull()..begin(0.0);
      pull.update(fingerDx: -30.0, translationX: -30.0);
      pull.update(fingerDx: -30.0, translationX: -60.0);
      expect(pull.pullDx, 0.0);
      expect(pull.end(velocityX: -900.0), isNull);
    });

    test('a photo pinned at an edge turns the page once pulled far enough', () {
      final pull = ZoomedEdgePull()..begin(-600.0);
      pull.update(fingerDx: -40.0, translationX: -600.0);
      expect(pull.isArmed, isFalse);
      pull.update(fingerDx: -40.0, translationX: -600.0);
      expect(pull.pullDx, -80.0);
      expect(pull.isArmed, isTrue);
      expect(pull.end(velocityX: 0.0), DarkroomPageTurn.next);
      expect(pull.pullDx, 0.0);

      pull
        ..begin(0.0)
        ..update(fingerDx: 90.0, translationX: 0.0);
      expect(pull.end(velocityX: 0.0), DarkroomPageTurn.previous);
    });

    test('only the part of a move the photo did not follow counts', () {
      final pull = ZoomedEdgePull()..begin(-580.0);
      pull.update(fingerDx: -50.0, translationX: -600.0);
      expect(pull.pullDx, -30.0);
    });

    test('moving back towards the photo relaxes the pull first', () {
      final pull = ZoomedEdgePull()..begin(-600.0);
      pull.update(fingerDx: -70.0, translationX: -600.0);
      pull.update(fingerDx: 50.0, translationX: -550.0);
      expect(pull.pullDx, -20.0);
      pull.update(fingerDx: 40.0, translationX: -510.0);
      expect(pull.pullDx, 0.0);
      expect(pull.end(velocityX: 0.0), isNull);
    });

    test('a short pull turns the page only when released with a flick', () {
      final pull = ZoomedEdgePull()..begin(-600.0);
      pull.update(fingerDx: -30.0, translationX: -600.0);
      expect(pull.end(velocityX: -100.0), isNull);

      pull
        ..begin(-600.0)
        ..update(fingerDx: -30.0, translationX: -600.0);
      expect(
        pull.end(velocityX: -LayoutConstants.swipeVelocityThreshold * 2),
        DarkroomPageTurn.next,
      );

      pull
        ..begin(-600.0)
        ..update(fingerDx: -30.0, translationX: -600.0);
      expect(
        pull.end(velocityX: LayoutConstants.swipeVelocityThreshold * 2),
        isNull,
      );
    });
  });

  group('DarkroomInteractiveViewer zoomed page turns', () {
    testWidgets(
      'pulling a zoomed photo past its right edge opens the next one',
      (tester) async {
        final log = await _pumpViewer(tester);
        await _doubleTapZoomAtCentre(tester);

        await _slowHorizontalDrag(
          tester,
          -(_centreToEdgeDx + LayoutConstants.zoomedEdgePageTurnDistance * 2),
        );

        expect(log.next, 1);
        expect(log.previous, 0);
      },
    );

    testWidgets(
      'pulling a zoomed photo past its left edge opens the previous one',
      (tester) async {
        final log = await _pumpViewer(tester);
        await _doubleTapZoomAtCentre(tester);

        await _slowHorizontalDrag(
          tester,
          _centreToEdgeDx + LayoutConstants.zoomedEdgePageTurnDistance * 2,
        );

        expect(log.previous, 1);
        expect(log.next, 0);
      },
    );

    testWidgets('panning a zoomed photo to its edge keeps the frame and zoom', (
      tester,
    ) async {
      final log = await _pumpViewer(tester);
      await _doubleTapZoomAtCentre(tester);

      await _slowHorizontalDrag(
        tester,
        -(_centreToEdgeDx +
            LayoutConstants.zoomedEdgePageTurnFlickDistance / 2),
      );

      expect(log.next, 0);
      expect(log.previous, 0);
      expect(
        _zoomScale(tester),
        closeTo(LayoutConstants.doubleTapZoomFactor, 0.05),
      );
    });

    testWidgets('pulling past the last frame bounces instead of turning', (
      tester,
    ) async {
      final log = await _pumpViewer(tester, canSwipeNext: false);
      await _doubleTapZoomAtCentre(tester);

      await _slowHorizontalDrag(
        tester,
        -(_centreToEdgeDx + LayoutConstants.zoomedEdgePageTurnDistance * 2),
      );

      expect(log.next, 0);
      expect(
        _zoomScale(tester),
        closeTo(LayoutConstants.doubleTapZoomFactor, 0.05),
      );
    });
  });
}
