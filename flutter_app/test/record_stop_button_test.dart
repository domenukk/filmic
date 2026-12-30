import 'package:filmic/main.dart';
import 'package:filmic/src/features/viewfinder/shutter_deck_buttons.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

/// Phone portrait deck (iPhone 16 Pro), small Android phone, and the side
/// dock used in phone landscape and on tablets.
const List<Size> _windows = <Size>[
  Size(402, 874),
  Size(360, 640),
  Size(874, 402),
  Size(834, 1194),
];

/// Frames pumped after a tap: the record start resolves asynchronously and
/// the morph then animates, so step through enough frames for both.
const Duration _frameStep = Duration(milliseconds: 100);
const int _settleFrames = 10;
const Duration _boot = Duration(milliseconds: 300);

/// Center drift tolerance (sub-pixel layout rounding).
const double _centerTolerance = 0.5;

/// Minimum visual clearance between the stop button and its neighbours.
const double _minClearance = 1.0;

const Key _recordKey = Key('quick_video_record_button');
const Key _bodyKey = Key('quick_video_record_button_body');
const Key _glyphKey = Key('quick_video_record_button_glyph');
const Key _shutterKey = Key('shutter_release_button');
const Key _thumbKey = Key('workspace_nav_darkroom');

Future<ProviderContainer> _pumpApp(WidgetTester tester, Size window) async {
  tester.view.physicalSize = window;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer();
    await selectCalibrationBench(container);
  });
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(_boot);
  return container;
}

Future<void> _settle(WidgetTester tester) async {
  for (var i = 0; i < _settleFrames; i++) {
    await tester.pump(_frameStep);
  }
}

Rect _rect(WidgetTester tester, Key key) =>
    tester.getRect(find.byKey(key).first);

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  for (final window in _windows) {
    testWidgets(
      'record button grows into a larger stop button in place at $window',
      (tester) async {
        final container = await _pumpApp(tester, window);
        final idleSlot = _rect(tester, _recordKey);
        final idleBody = _rect(tester, _bodyKey);
        final idleGlyph = _rect(tester, _glyphKey);
        final shutter = _rect(tester, _shutterKey);
        final thumb = _rect(tester, _thumbKey);
        expect(idleBody.width, LayoutConstants.secondaryDeckActionSize);

        await tester.tap(find.byKey(_recordKey));
        await _settle(tester);
        expect(
          container.read(filmicStudioControllerProvider).recordingState,
          isA<RecordingActive>(),
        );
        expect(
          tester.widget<QuickVideoRecordButton>(
            find.byType(QuickVideoRecordButton),
          ),
          isA<QuickVideoRecordButton>().having(
            (b) => b.isRecording,
            'isRecording',
            isTrue,
          ),
        );

        final body = _rect(tester, _bodyKey);
        final glyph = _rect(tester, _glyphKey);
        expect(body.width, LayoutConstants.videoRecordStopButtonSize);
        expect(body.height, LayoutConstants.videoRecordStopButtonSize);
        expect(glyph.width, greaterThan(idleGlyph.width));
        expect(
          (body.center - idleBody.center).distance,
          lessThan(_centerTolerance),
          reason: 'the stop button stays centered on the record button',
        );
        expect(
          _rect(tester, _recordKey),
          idleSlot,
          reason: 'the layout slot never changes',
        );
        expect(
          _rect(tester, _shutterKey),
          shutter,
          reason: 'the shutter does not move',
        );
        expect(
          _rect(tester, _thumbKey),
          thumb,
          reason: 'the roll thumbnail does not move',
        );
        expect(
          body.inflate(_minClearance).overlaps(thumb),
          isFalse,
          reason: 'stop button clears the roll thumbnail',
        );
        expect(
          Rect.fromCircle(
            center: shutter.center,
            radius: LayoutConstants.shutterButtonOuterDiameter / 2.0,
          ).overlaps(body.inflate(_minClearance)),
          isFalse,
          reason: 'stop button clears the shutter release',
        );
        expect(tester.takeException(), isNull);

        await tester.tap(find.byKey(_recordKey));
        await _settle(tester);
        expect(
          container.read(filmicStudioControllerProvider).recordingState,
          isA<RecordingSaved>(),
        );
        expect(
          _rect(tester, _bodyKey).width,
          LayoutConstants.secondaryDeckActionSize,
        );
      },
    );
  }
}
