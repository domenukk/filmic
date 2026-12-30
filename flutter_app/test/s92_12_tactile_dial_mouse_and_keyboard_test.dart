import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/theme/filmic_theme.dart';
import 'package:filmic/src/core/utils/dial_readout_format.dart';
import 'package:filmic/src/features/darkroom/darkroom_zoom_hud_pill.dart';
import 'package:filmic/src/features/dials/rotary_dial_wheel.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/viewfinder/deck_panel_sheet.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

const double _eps = 1e-4;
const Duration _doubleClickGap = Duration(milliseconds: 50);

void main() {
  group('DialReadoutInputParser', () {
    test(
      'seeds and parses fractional percent, native percent, EV, degrees, multiplier, kelvin, and aperture',
      () {
        expect(
          DialReadoutInputParser.formatEditableSeed(
            value: 0.35,
            formatted: '35%',
            min: 0.0,
            max: 1.0,
            step: 0.01,
          ),
          equals('35'),
        );
        expect(
          DialReadoutInputParser.parseUserInput(
            '42%',
            formatted: '35%',
            min: 0.0,
            max: 1.0,
          ),
          closeTo(0.42, _eps),
        );
        expect(
          DialReadoutInputParser.parseUserInput(
            '−25',
            formatted: '+20%',
            min: -1.0,
            max: 1.0,
          ),
          closeTo(-0.25, _eps),
        );
        expect(
          DialReadoutInputParser.parseUserInput(
            '150',
            formatted: '35%',
            min: 0.0,
            max: 1.0,
          ),
          closeTo(1.0, _eps),
        );
        expect(
          DialReadoutInputParser.parseUserInput(
            '62.5%',
            formatted: '50.0%',
            min: 0.0,
            max: 100.0,
          ),
          closeTo(62.5, _eps),
        );
        expect(
          DialReadoutInputParser.parseUserInput(
            '-0,7 EV',
            formatted: '+0.0 EV',
            min: -4.0,
            max: 4.0,
          ),
          closeTo(-0.7, _eps),
        );
        expect(
          DialReadoutInputParser.parseUserInput(
            '215°',
            formatted: '180°',
            min: 0.0,
            max: 360.0,
          ),
          closeTo(215.0, _eps),
        );
        expect(
          DialReadoutInputParser.parseUserInput(
            '1.25x',
            formatted: '1.00×',
            min: 0.5,
            max: 2.0,
          ),
          closeTo(1.25, _eps),
        );
        expect(
          DialReadoutInputParser.parseUserInput(
            '5600K',
            formatted: '5500K',
            min: 2000.0,
            max: 10000.0,
          ),
          closeTo(5600.0, _eps),
        );
        expect(
          DialReadoutInputParser.parseUserInput(
            'f/2.8',
            formatted: 'ƒ/1.8',
            min: 1.2,
            max: 16.0,
          ),
          closeTo(2.8, _eps),
        );
        expect(
          DialReadoutInputParser.parseUserInput(
            'abc',
            formatted: '35%',
            min: 0.0,
            max: 1.0,
          ),
          isNull,
        );
        expect(
          DialReadoutInputParser.parseUserInput(
            '   ',
            formatted: '35%',
            min: 0.0,
            max: 1.0,
          ),
          isNull,
        );
      },
    );
  });

  group('TactileDialRow desktop mouse & inline keyboard editing', () {
    testWidgets(
      'double-clicking readout restores pre-tap value, commits Enter/Escape/Arrow keys, while double-clicking track resets',
      (tester) async {
        var hue = 215.0;
        const label = 'Shadow Hue';

        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: SizedBox(
                width: 380.0,
                child: StatefulBuilder(
                  builder: (context, setState) => TactileDialRow(
                    label: label,
                    value: hue,
                    min: 0.0,
                    max: 360.0,
                    step: 1.0,
                    defaultValue: 215.0,
                    formatted: DialReadoutFormat.degrees(hue),
                    onChanged: (next) => setState(() => hue = next),
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final readoutFinder = find.byKey(
          FilmicFilmLabKeys.dialReadoutTapTarget(label),
        );
        final fieldFinder = find.byKey(
          FilmicFilmLabKeys.dialReadoutTextField(label),
        );
        final readoutCenter = tester.getCenter(readoutFinder);

        // Double-click readout -> speculative first-click step is reverted,
        // track width never shifts (0.0px jitter), and field opens with '215' selected.
        final trackWidthBeforeEdit = tester
            .getSize(find.byType(VernierTrackControl))
            .width;
        await tester.tapAt(readoutCenter, kind: PointerDeviceKind.mouse);
        await tester.pump(_doubleClickGap);
        await tester.tapAt(readoutCenter, kind: PointerDeviceKind.mouse);
        await tester.pumpAndSettle();

        expect(fieldFinder, findsOneWidget);
        expect(
          tester.getSize(find.byType(VernierTrackControl)).width,
          closeTo(trackWidthBeforeEdit, _eps),
          reason:
              'Opening inline readout editor must not shift the Vernier track width',
        );
        final textField = tester.widget<TextField>(fieldFinder);
        expect(textField.controller?.text, equals('215'));
        expect(textField.controller?.selection.baseOffset, equals(0));
        expect(textField.controller?.selection.extentOffset, equals(3));
        expect(hue, closeTo(215.0, _eps));

        // ArrowUp steps while focused in the editor.
        await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
        await tester.pump();
        expect(hue, closeTo(216.0, _eps));
        expect(textField.controller?.text, equals('216'));

        // Type '140' and hit Enter -> commits and closes editor.
        final sessionBefore = activeDialScrubSessionId;
        await tester.enterText(fieldFinder, '140');
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await tester.pumpAndSettle();
        expect(fieldFinder, findsNothing);
        expect(hue, closeTo(140.0, _eps));
        expect(activeDialScrubSessionId, greaterThan(sessionBefore));

        // Re-open, type '999', hit Escape -> cancels without committing.
        await tester.tapAt(readoutCenter, kind: PointerDeviceKind.mouse);
        await tester.pump(_doubleClickGap);
        await tester.tapAt(readoutCenter, kind: PointerDeviceKind.mouse);
        await tester.pumpAndSettle();
        expect(fieldFinder, findsOneWidget);
        await tester.enterText(fieldFinder, '999');
        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await tester.pumpAndSettle();
        expect(fieldFinder, findsNothing);
        expect(hue, closeTo(140.0, _eps));

        // Double-clicking the Vernier track still resets cleanly back to defaultValue (215).
        final trackCenter = tester.getCenter(find.byType(VernierTrackControl));
        await tester.tapAt(trackCenter, kind: PointerDeviceKind.mouse);
        await tester.pump(_doubleClickGap);
        await tester.tapAt(trackCenter, kind: PointerDeviceKind.mouse);
        await tester.pumpAndSettle();
        expect(hue, closeTo(215.0, _eps));
      },
    );

    testWidgets(
      'mouse drag on Vernier track tracks 1:1 with usableWidth and Shift engages fine precision for drag and wheel',
      (tester) async {
        var amount = 0.0;
        const label = 'Bleach Bypass';

        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: SizedBox(
                width: 380.0,
                child: StatefulBuilder(
                  builder: (context, setState) => TactileDialRow(
                    label: label,
                    value: amount,
                    min: 0.0,
                    max: 1.0,
                    step: 0.05,
                    defaultValue: 0.0,
                    formatted: DialReadoutFormat.percent(amount),
                    onChanged: (next) => setState(() => amount = next),
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final trackFinder = find.byType(VernierTrackControl);
        final trackRect = tester.getRect(trackFinder);
        final usableWidth =
            trackRect.width - LayoutConstants.vernierDialHorizontalInset * 2.0;

        // 1. Single-click jump happens immediately without waiting 300ms double-tap timeout.
        final quarterPoint = Offset(
          trackRect.left +
              LayoutConstants.vernierDialHorizontalInset +
              usableWidth * 0.25,
          trackRect.center.dy,
        );
        await tester.tapAt(quarterPoint, kind: PointerDeviceKind.mouse);
        await tester.pump();
        expect(amount, closeTo(0.25, 0.02));

        // Wait past double-tap timeout before next mouse drag.
        await tester.pump(const Duration(milliseconds: 400));

        // 2. 1:1 mouse drag: dragging by +50% of usableWidth advances by ~+0.50.
        final startVal = amount;
        final dragDeltaPx = usableWidth * 0.5;
        final mouseDrag = await tester.startGesture(
          trackRect.center,
          pointer: 201,
          kind: PointerDeviceKind.mouse,
        );
        await mouseDrag.moveBy(Offset(dragDeltaPx, 0.0));
        await tester.pump();
        expect(amount - startVal, closeTo(0.50, 0.03));
        await mouseDrag.up();
        await tester.pump();

        // 3. Hold Shift: mouse drag precision gears down to 0.15x and wheel steps 0.20x.
        await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
        addTearDown(() async {
          await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
        });
        final beforeFineDrag = amount;
        final fineDrag = await tester.startGesture(
          trackRect.center,
          pointer: 202,
          kind: PointerDeviceKind.mouse,
        );
        await fineDrag.moveBy(Offset(-dragDeltaPx, 0.0));
        await tester.pump();
        expect(
          (beforeFineDrag - amount),
          closeTo(
            0.50 * LayoutConstants.tactileDialMouseFinePrecisionScale,
            0.02,
          ),
        );
        await fineDrag.up();
        await tester.pump();

        // Shift + mouse wheel over the readout steps fine (+0.05 * 0.20 = +0.01).
        final beforeFineWheel = amount;
        final readoutCenter = tester.getCenter(
          find.byKey(FilmicFilmLabKeys.dialReadoutTapTarget(label)),
        );
        final wheelPtr = TestPointer(203, PointerDeviceKind.mouse);
        await tester.sendEventToBinding(wheelPtr.hover(readoutCenter));
        await tester.sendEventToBinding(
          wheelPtr.scroll(const Offset(0.0, -120.0)),
        );
        await tester.pump();
        expect(
          amount - beforeFineWheel,
          closeTo(
            0.05 * LayoutConstants.tactileDialMouseWheelFineStepScale,
            _eps,
          ),
        );
      },
    );

    testWidgets('interactive controls expose context-accurate mouse cursors', (
      tester,
    ) async {
      const grabberKey = Key('cursor_test_grabber');
      const zoomPillKey = Key('cursor_test_zoom_pill');
      await tester.pumpWidget(
        MaterialApp(
          theme: FilmicTheme.buildDarkTheme(),
          home: Scaffold(
            body: Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                SizedBox(
                  width: 380.0,
                  child: TactileDialRow(
                    label: 'Contrast',
                    value: 1.0,
                    min: 0.5,
                    max: 2.0,
                    formatted: '1.00×',
                    onChanged: (_) {},
                  ),
                ),
                SizedBox(
                  width: 320.0,
                  child: RotaryDialWheel(
                    parameterLabel: 'ISO',
                    parameterCode: 'ISO',
                    formattedValue: '400',
                    normalizedPosition: 0.5,
                    onStepDelta: (_) {},
                  ),
                ),
                DeckPanelSheet(
                  title: 'Tools',
                  grabberKey: grabberKey,
                  onDismiss: () {},
                  child: const SizedBox(height: 40.0),
                ),
                DarkroomZoomHudPill(
                  pillKey: zoomPillKey,
                  scale: 2.0,
                  viewportRect: const Rect.fromLTWH(0.25, 0.25, 0.5, 0.5),
                  leftContact: false,
                  rightContact: false,
                  topContact: false,
                  bottomContact: false,
                  onTapReset: () {},
                ),
              ],
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      MouseRegion closestMouseRegion(Finder target) =>
          tester.widget<MouseRegion>(
            find.ancestor(of: target, matching: find.byType(MouseRegion)).first,
          );

      expect(
        closestMouseRegion(
          find.byKey(FilmicFilmLabKeys.dialReadoutTapTarget('Contrast')),
        ).cursor,
        equals(SystemMouseCursors.text),
      );
      expect(
        closestMouseRegion(
          find.byKey(FilmicViewfinderKeys.rotaryDialGestureArea),
        ).cursor,
        equals(SystemMouseCursors.resizeLeftRight),
      );
      expect(
        closestMouseRegion(find.byKey(grabberKey)).cursor,
        equals(SystemMouseCursors.resizeUpDown),
      );
      expect(
        closestMouseRegion(find.byKey(zoomPillKey)).cursor,
        equals(SystemMouseCursors.click),
      );
    });

    testWidgets(
      'rapid scroll-wheel bursts coalesce under one currentDialScrubSessionId + active LOD and release after idle window',
      (WidgetTester tester) async {
        const dialLabel = 'Bleach Bypass';
        const wheelUpDelta = Offset(0.0, -120.0);
        const burstInterval = Duration(milliseconds: 40);
        const idleSettle = Duration(milliseconds: 300);
        var currentVal = 0.0;
        final observedSessionIds = <int?>[];
        final observedScrubFlags = <bool>[];

        await tester.pumpWidget(
          MaterialApp(
            theme: ThemeData.dark(),
            home: Scaffold(
              body: StatefulBuilder(
                builder: (context, setState) => TactileDialRow(
                  label: dialLabel,
                  value: currentVal,
                  min: 0.0,
                  max: 1.0,
                  step: 0.05,
                  formatted: '${(currentVal * 100).round()}%',
                  onChanged: (next) {
                    observedSessionIds.add(currentDialScrubSessionId);
                    observedScrubFlags.add(isDialScrubbingNotifier.value);
                    setState(() => currentVal = next);
                  },
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        final readoutCenter = tester.getCenter(
          find.byKey(FilmicFilmLabKeys.dialReadoutTapTarget(dialLabel)),
        );
        for (var i = 0; i < 4; i += 1) {
          tester.binding.handlePointerEvent(
            PointerScrollEvent(
              position: readoutCenter,
              scrollDelta: wheelUpDelta,
            ),
          );
          await tester.pump(burstInterval);
        }

        expect(observedSessionIds, hasLength(4));
        expect(observedSessionIds.first, isNotNull);
        expect(observedSessionIds.toSet(), hasLength(1));
        expect(observedScrubFlags, everyElement(isTrue));
        expect(activeDialScrubNotifier.value, isNull);
        expect(isDialScrubbingNotifier.value, isTrue);

        // Once idle past the settle window, the session clears cleanly for full-res settle.
        await tester.pump(idleSettle);
        expect(currentDialScrubSessionId, isNull);
        expect(wheelScrubEditCountNotifier.value, equals(0));
        expect(isDialScrubbingNotifier.value, isFalse);
      },
    );
  });
}
