import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/features/viewfinder/viewfinder_workspace.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phoneWindow = Size(402.0, 874.0);
const Key _hudGestureAreaKey = Key('focus_exposure_hud_gesture_area');
const Key _shutterKey = Key('shutter_release_button');
const int _stillPollLimit = 40;
const Duration _settlePump = Duration(milliseconds: 300);
const Duration _moveInterval = Duration(milliseconds: 16);
const double _startHalfSpan = 30.0;
const double _endHalfSpan = 100.0;
const int _pinchSteps = 10;

/// The pinch must zoom by at least this factor past the scale slop.
const double _minZoomGain = 1.3;

Future<ProviderContainer> _benchContainer(WidgetTester tester) async {
  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer();
    await selectCalibrationBench(container);
  });
  return container;
}

Future<void> _pinchOut(WidgetTester tester, Finder target) async {
  final center = tester.getCenter(target);
  final first = await tester.startGesture(
    center - const Offset(_startHalfSpan, 0.0),
  );
  final second = await tester.startGesture(
    center + const Offset(_startHalfSpan, 0.0),
  );
  await tester.pump(_moveInterval);
  const step = (_endHalfSpan - _startHalfSpan) / _pinchSteps;
  for (var i = 0; i < _pinchSteps; i++) {
    await first.moveBy(const Offset(-step, 0.0));
    await second.moveBy(const Offset(step, 0.0));
    await tester.pump(_moveInterval);
  }
  await first.up();
  await second.up();
  await tester.pump(_moveInterval);
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  testWidgets('a two-finger pinch zooms while a video is recording', (
    tester,
  ) async {
    tester.view.physicalSize = _phoneWindow;
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);
    final container = await _benchContainer(tester);
    final controller = container.read(filmicStudioControllerProvider.notifier);
    final home = container
        .read(filmicStudioControllerProvider)
        .defaultFocalStop!;
    controller.selectFocalStop(home);
    await tester.pumpWidget(
      UncontrolledProviderScope(
        container: container,
        child: const MaterialApp(home: Scaffold(body: ViewfinderWorkspace())),
      ),
    );
    await tester.pump(_settlePump);

    await tester.runAsync(controller.startVideoCapture);
    await tester.pump(_settlePump);
    expect(
      container.read(filmicStudioControllerProvider).recordingState,
      isA<RecordingActive>(),
    );
    expect(find.byKey(_hudGestureAreaKey), findsOneWidget);

    // A still taken mid-recording (as on device) must not leave the
    // viewfinder gestures disabled.
    final photosBefore = container
        .read(filmicStudioControllerProvider)
        .capturedRoll
        .length;
    await tester.tap(find.byKey(_shutterKey));
    for (var i = 0; i < _stillPollLimit; i++) {
      await tester.runAsync(() => Future<void>.delayed(_settlePump));
      await tester.pump(_settlePump);
      final roll = container.read(filmicStudioControllerProvider).capturedRoll;
      if (roll.length > photosBefore && !roll.first.isDeveloping) {
        break;
      }
    }
    expect(
      container.read(filmicStudioControllerProvider).capturedRoll.length,
      greaterThan(photosBefore),
    );

    final before = container
        .read(filmicStudioControllerProvider)
        .effectiveLensFocalMm;
    await _pinchOut(tester, find.byKey(_hudGestureAreaKey));
    await tester.pump(_settlePump);
    final after = container
        .read(filmicStudioControllerProvider)
        .effectiveLensFocalMm;
    expect(after, greaterThan(before * _minZoomGain));
    expect(
      container.read(filmicStudioControllerProvider).recordingState,
      isA<RecordingActive>(),
    );
    await tester.runAsync(controller.stopVideoCapture);
  });
}
