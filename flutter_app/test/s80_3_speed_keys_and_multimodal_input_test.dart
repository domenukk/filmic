import 'dart:ui' as ui;

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/constants/grading_tools_constants.dart';
import 'package:filmic/src/core/models/display_posture.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/dials/rotary_dial_wheel.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/film_lab/color_balance_wheels_widget.dart';
import 'package:filmic/src/features/film_lab/film_lab_interactive_edit_scope.dart';
import 'package:filmic/src/features/film_lab/tone_curve_canvas.dart';
import 'package:filmic/src/features/shortcuts/filmic_shortcuts_overlay.dart';
import 'package:filmic/src/features/shortcuts/speed_key_target.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/services/display_posture_service.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _desktopViewport = Size(1280.0, 820.0);
const Size _phonePortraitViewport = Size(390.0, 844.0);
const Size _foldableDualPane840Viewport = Size(840.0, 700.0);
const Size _foldableDualPane1104Viewport = Size(1104.0, 920.0);
const Offset _dragOrigin = Offset(640.0, 410.0);
const double _standardDragDeltaPx = 65.0;
const double _verticalDragDeltaPx = -65.0;
const double _subSlopJitterPx = 1.2;
const double _wheelUpDeltaDy = -120.0;
const double _wheelDownDeltaDy = 120.0;
const double _floatEps = 1e-4;
const double _ratioTolerance = 0.03;
const double _developingProgressSample = 0.42;
const int _sampleVideoWidth = 1920;
const int _sampleVideoHeight = 1080;
const int _sampleVideoFps = 30;
const Duration _sampleVideoDuration = Duration(seconds: 4);
const Duration _settleStep = Duration(milliseconds: 220);
const Duration _doubleTapGap = Duration(milliseconds: 50);

class _FixedDisplayPostureNotifier extends DisplayPostureNotifier {
  _FixedDisplayPostureNotifier(this._fixed);

  final DisplayPosture _fixed;

  @override
  DisplayPosture build() => _fixed;
}

void _configureViewport(WidgetTester tester, Size size) {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

Future<ProviderContainer> _mountFullApp(
  WidgetTester tester, {
  Size viewport = _desktopViewport,
  WorkspaceTab initialWorkspace = WorkspaceTab.filmLab,
  List<Override> extraOverrides = const <Override>[],
}) async {
  _configureViewport(tester, viewport);
  final container = createTestContainer(extraOverrides: extraOverrides);
  await tester.runAsync(() => selectCalibrationBench(container));
  final controller = container.read(filmicStudioControllerProvider.notifier);
  if (initialWorkspace != WorkspaceTab.viewfinder) {
    controller.selectWorkspace(initialWorkspace);
  }
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pumpAndSettle();
  return container;
}

VideoRollItem _sampleDevelopingVideo(FilmRecipe recipe) => VideoRollItem(
      id: 'vid_s80_4a_developing',
      capturedAt: DateTime.utc(2026, 12, 3),
      videoFilePath: '/tmp/filmic_s80_4a_sample.mp4',
      fileStatus: VideoClipFileStatus.recorded,
      posterBmpBytes: Uint8List(0),
      width: _sampleVideoWidth,
      height: _sampleVideoHeight,
      fps: _sampleVideoFps,
      duration: _sampleVideoDuration,
      droppedFrames: 0,
      is10BitLog: true,
      logSourceLabel: StringConstants.hlg10SourceCode,
      logSource: HardwareLogSource.hlg10,
      stockId: FilmStockId.chrome64,
      recipeSnapshot: recipe,
      developProgress: _developingProgressSample,
    );

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S80.3 — 12-Key Hold-Scrub Speed Keys (Keyboard + Pointer + Wheel)',
      () {
    testWidgets(
      'all 12 Speed Keys update their FilmRecipe parameters live mid-drag before mouseup without triggering tap shortcuts',
      (tester) async {
        final container = await _mountFullApp(
          tester,
          initialWorkspace: WorkspaceTab.filmLab,
        );
        final controller =
            container.read(filmicStudioControllerProvider.notifier);

        var pointerId = 10;
        for (final target in SpeedKeyTarget.values) {
          controller.resetRecipeToActiveStockDefault();
          await tester.pump();
          final beforeState = container.read(filmicStudioControllerProvider);
          final beforeValue = target.readValue(beforeState.activeRecipe);

          await tester.sendKeyDownEvent(target.logicalKey);
          await tester.pump();
          expect(
            find.byKey(FilmicViewfinderKeys.speedKeyHudBadge),
            findsOneWidget,
            reason: '${target.name} hold must surface SpeedKeyHudBadge',
          );
          expect(
            find.descendant(
              of: find.byKey(FilmicViewfinderKeys.speedKeyHudKeyCap),
              matching: find.text(target.keyCap),
            ),
            findsOneWidget,
          );

          // Drag using a real mouse pointer and assert mid-drag BEFORE pointerUp!
          final dragForward =
              target.normalizedValue(beforeState.activeRecipe) < 0.85;
          final useVerticalAxis = target.index.isOdd;
          final moveOffset = useVerticalAxis
              ? Offset(
                  0.0,
                  dragForward ? _verticalDragDeltaPx : -_verticalDragDeltaPx,
                )
              : Offset(
                  dragForward ? _standardDragDeltaPx : -_standardDragDeltaPx,
                  0.0,
                );
          final gesture = await tester.startGesture(
            _dragOrigin,
            pointer: pointerId++,
            kind: PointerDeviceKind.mouse,
          );
          await gesture.moveBy(moveOffset);
          await tester.pump();

          final midDragState = container.read(filmicStudioControllerProvider);
          final midDragValue = target.readValue(midDragState.activeRecipe);
          if (dragForward) {
            expect(
              midDragValue,
              greaterThan(beforeValue + _floatEps),
              reason:
                  '${target.name} must update live mid-drag before pointerUp',
            );
          } else {
            expect(
              midDragValue,
              lessThan(beforeValue - _floatEps),
              reason:
                  '${target.name} must update live mid-drag before pointerUp',
            );
          }
          expect(
            find.descendant(
              of: find.byKey(FilmicViewfinderKeys.speedKeyHudBadge),
              matching: find.text(target.formatValue(midDragValue)),
            ),
            findsOneWidget,
            reason: 'HUD readout must reflect live mid-drag value',
          );

          await gesture.up();
          await tester.sendKeyUpEvent(target.logicalKey);
          await tester.pumpAndSettle();

          expect(
            find.byKey(FilmicViewfinderKeys.speedKeyHudBadge),
            findsNothing,
            reason: '${target.name} KeyUp must hide SpeedKeyHudBadge',
          );
          expect(
            container.read(filmicStudioControllerProvider).activeWorkspace,
            equals(WorkspaceTab.filmLab),
            reason:
                'Scrubbed ${target.name} must stay in Film Lab instead of firing tap navigation',
          );
        }
      },
    );

    testWidgets(
      'Viewfinder Speed Keys scrub exposure/tone live, sync Viewfinder AE HUD bias, and do not fire capture-mode taps',
      (tester) async {
        final fakeCamera = RecordingCameraService();
        final container = await _mountFullApp(
          tester,
          initialWorkspace: WorkspaceTab.viewfinder,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(fakeCamera),
          ],
        );

        final beforeState = container.read(filmicStudioControllerProvider);
        final beforeEv = beforeState.activeRecipe.exposureCompensation;
        final beforeMode = beforeState.captureMode;

        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit1);
        await tester.pump();
        expect(
          find.byKey(FilmicViewfinderKeys.speedKeyHudBadge),
          findsOneWidget,
        );

        final drag = await tester.startGesture(
          _dragOrigin,
          pointer: 50,
          kind: PointerDeviceKind.mouse,
        );
        await drag.moveBy(const Offset(_standardDragDeltaPx, 0.0));
        await tester.pump();

        final midState = container.read(filmicStudioControllerProvider);
        expect(
          midState.activeRecipe.exposureCompensation,
          greaterThan(beforeEv + 1.0),
        );
        expect(
          midState.focusExposureHud.exposureBiasEv,
          closeTo(midState.activeRecipe.exposureCompensation, 0.01),
        );

        await drag.up();
        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit1);
        await tester.pumpAndSettle();

        expect(
          container.read(filmicStudioControllerProvider).captureMode,
          equals(beforeMode),
          reason: 'Scrubbed 1 in Viewfinder must not switch capture mode',
        );
      },
    );

    testWidgets(
      'mouse scroll wheel steps active Speed Key and Shift applies 0.1x fine precision for both drag and scroll',
      (tester) async {
        final container = await _mountFullApp(
          tester,
          initialWorkspace: WorkspaceTab.filmLab,
        );
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        controller.setExposureCompensation(0.0);
        await tester.pump();

        // 1. Coarse mouse wheel step (`Shift` up): +0.10 EV per scroll-up tick.
        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit1);
        await tester.pump();
        final mouse = TestPointer(60, PointerDeviceKind.mouse);
        await tester.sendEventToBinding(mouse.hover(_dragOrigin));
        await tester.sendEventToBinding(
          mouse.scroll(const Offset(0.0, _wheelUpDeltaDy)),
        );
        await tester.pump();
        final coarseWheelVal = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .exposureCompensation;
        expect(
            coarseWheelVal, closeTo(SpeedKeyTarget.exposure.wheelStep, 1e-3));

        // 2. Fine mouse wheel step (`Shift` held): +0.01 EV (`0.1x`).
        await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
        await tester.pump();
        expect(
          find.byKey(FilmicViewfinderKeys.speedKeyHudFineBadge),
          findsOneWidget,
        );
        await tester.sendEventToBinding(
          mouse.scroll(const Offset(0.0, _wheelUpDeltaDy)),
        );
        await tester.pump();
        final fineWheelVal = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .exposureCompensation;
        final fineWheelDelta = fineWheelVal - coarseWheelVal;
        expect(
          fineWheelDelta,
          closeTo(
            SpeedKeyTarget.exposure.wheelStep *
                LayoutConstants.speedKeyFineMultiplier,
            1e-3,
          ),
        );

        // 3. Reverse scroll-down steps back down.
        await tester.sendEventToBinding(
          mouse.scroll(const Offset(0.0, _wheelDownDeltaDy)),
        );
        await tester.pump();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          closeTo(coarseWheelVal, 1e-3),
        );
        await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit1);
        await tester.pumpAndSettle();

        // 4. Compare coarse drag vs Shift 0.1x fine drag on Contrast (`2`).
        controller.setContrast(1.0);
        await tester.pump();
        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit2);
        await tester.pump();
        final coarseDrag = await tester.startGesture(
          _dragOrigin,
          pointer: 61,
          kind: PointerDeviceKind.mouse,
        );
        await coarseDrag.moveBy(const Offset(_standardDragDeltaPx, 0.0));
        await tester.pump();
        final coarseDragDelta = container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .contrast -
            1.0;
        await coarseDrag.up();
        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit2);
        await tester.pump();

        controller.setContrast(1.0);
        await tester.pump();
        await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit2);
        await tester.pump();
        final fineDrag = await tester.startGesture(
          _dragOrigin,
          pointer: 62,
          kind: PointerDeviceKind.mouse,
        );
        await fineDrag.moveBy(const Offset(_standardDragDeltaPx, 0.0));
        await tester.pump();
        final fineDragDelta = container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .contrast -
            1.0;
        await fineDrag.up();
        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit2);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
        await tester.pumpAndSettle();

        expect(coarseDragDelta, greaterThan(0.3));
        expect(
          fineDragDelta / coarseDragDelta,
          closeTo(LayoutConstants.speedKeyFineMultiplier, _ratioTolerance),
        );
      },
    );

    testWidgets(
      'holding a Speed Key and pressing 0 or Backspace resets that parameter to stock baseline',
      (tester) async {
        final container = await _mountFullApp(
          tester,
          initialWorkspace: WorkspaceTab.filmLab,
        );
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        final baselineGrain =
            controller.activeFilmSimBaselineRecipe.grainAmount;
        final baselineContrast =
            controller.activeFilmSimBaselineRecipe.contrast;

        controller
          ..selectManualDial(ManualDialParameter.contrast)
          ..setGrainAmount(0.88)
          ..setContrast(1.95);
        await tester.pump();

        // Hold F (Grain) + press Backspace -> resets Grain only, must NOT fire
        // CallbackShortcuts' Backspace active-dial reset on Contrast!
        await tester.sendKeyDownEvent(LogicalKeyboardKey.keyF);
        await tester.pump();
        await tester.sendKeyEvent(LogicalKeyboardKey.backspace);
        await tester.pump();
        await tester.sendKeyUpEvent(LogicalKeyboardKey.keyF);
        await tester.pumpAndSettle();

        final afterGrainReset =
            container.read(filmicStudioControllerProvider).activeRecipe;
        expect(afterGrainReset.grainAmount, closeTo(baselineGrain, _floatEps));
        expect(afterGrainReset.contrast, closeTo(1.95, _floatEps));

        // Hold 2 (Contrast) + press 0 -> resets Contrast to stock baseline.
        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit2);
        await tester.pump();
        await tester.sendKeyEvent(LogicalKeyboardKey.digit0);
        await tester.pump();
        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit2);
        await tester.pumpAndSettle();

        final afterContrastReset =
            container.read(filmicStudioControllerProvider).activeRecipe;
        expect(
          afterContrastReset.contrast,
          closeTo(baselineContrast, _floatEps),
        );
      },
    );

    testWidgets(
      'coalesces multi-tick Speed Key drag into one Undo history entry and toggles InteractiveLodMode cleanly',
      (tester) async {
        final container = await _mountFullApp(
          tester,
          initialWorkspace: WorkspaceTab.filmLab,
        );
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        final initialShadow = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .shadowLift;
        final initialHistoryLen = container
            .read(filmicStudioControllerProvider)
            .editHistory
            .entries
            .length;

        expect(
          FilmLabInteractiveEditTracker.activeInteractiveLodMode.kind,
          equals(FrbInteractiveLodKind.full),
        );

        await tester.sendKeyDownEvent(LogicalKeyboardKey.keyW);
        await tester.pump();
        final drag = await tester.startGesture(
          _dragOrigin,
          pointer: 70,
          kind: PointerDeviceKind.mouse,
        );
        await drag.moveBy(const Offset(24.0, 0.0));
        await tester.pump();
        await drag.moveBy(const Offset(24.0, 0.0));
        await tester.pump();
        await drag.moveBy(const Offset(24.0, 0.0));
        await tester.pump();

        expect(
          FilmLabInteractiveEditTracker.activeCountFor(
            FilmLabInteractiveEditKind.speedKey,
          ),
          equals(1),
        );
        expect(
          FilmLabInteractiveEditTracker.activeInteractiveLodMode.kind,
          equals(FrbInteractiveLodKind.scrubbing),
        );

        final scrubbedShadow = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .shadowLift;
        expect(scrubbedShadow, greaterThan(initialShadow + 0.2));

        await drag.up();
        await tester.sendKeyUpEvent(LogicalKeyboardKey.keyW);
        await tester.pumpAndSettle();

        expect(
          FilmLabInteractiveEditTracker.activeCountFor(
            FilmLabInteractiveEditKind.speedKey,
          ),
          equals(0),
        );
        expect(
          FilmLabInteractiveEditTracker.activeInteractiveLodMode.kind,
          equals(FrbInteractiveLodKind.full),
        );
        final afterHistory =
            container.read(filmicStudioControllerProvider).editHistory;
        expect(
          afterHistory.entries.length,
          equals(initialHistoryLen == 0 ? 2 : initialHistoryLen + 1),
          reason:
              'All drag ticks in one Speed Key hold must coalesce into a single Undo entry',
        );

        expect(controller.undoEdit(), isTrue);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .shadowLift,
          closeTo(initialShadow, _floatEps),
        );
      },
    );
  });

  group('S80.3 — Tap-Release Compatibility, Guardrails & Borderless HUD Craft',
      () {
    testWidgets(
      'quick tap-and-release (and sub-slop pointer jitter / hover) preserves Film Lab section jumps and workspace navigation',
      (tester) async {
        final container = await _mountFullApp(
          tester,
          initialWorkspace: WorkspaceTab.filmLab,
        );

        // Hover movement without button press while tapping 2 still jumps to Tone section!
        final mouse = TestPointer(80, PointerDeviceKind.mouse);
        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit2);
        await tester.sendEventToBinding(mouse.hover(_dragOrigin));
        await tester.sendEventToBinding(
          mouse.hover(_dragOrigin + const Offset(60.0, 0.0)),
        );
        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit2);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeFilmLabSection,
          equals(FilmLabSection.toneCurves),
        );

        // Sub-slop (< 2.0 dp) pointer jitter while tapping 3 still jumps to Color section!
        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit3);
        await tester.pump();
        final jitter = await tester.startGesture(
          _dragOrigin,
          pointer: 81,
          kind: PointerDeviceKind.mouse,
        );
        await jitter.moveBy(const Offset(_subSlopJitterPx, 0.0));
        await jitter.up();
        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit3);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeFilmLabSection,
          equals(FilmLabSection.hslColorMixer),
        );

        await tester.sendKeyEvent(LogicalKeyboardKey.digit4);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeFilmLabSection,
          equals(FilmLabSection.grainAndOptics),
        );

        await tester.sendKeyEvent(LogicalKeyboardKey.digit1);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeFilmLabSection,
          equals(FilmLabSection.filmStocks),
        );

        // Quick tap D navigates to Darkroom; quick tap L returns; quick tap S goes to Diagnostics.
        await tester.sendKeyEvent(LogicalKeyboardKey.keyD);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.darkroom),
        );

        await tester.sendKeyEvent(LogicalKeyboardKey.keyL);
        await tester.pumpAndSettle();
        await tester.sendKeyEvent(LogicalKeyboardKey.keyS);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.diagnostics),
        );
      },
    );

    testWidgets(
      'Speed Keys pause in modals, cancel on Escape and lifecycle pause, and document themselves in FilmicShortcutsOverlay',
      (tester) async {
        final container = await _mountFullApp(
          tester,
          initialWorkspace: WorkspaceTab.filmLab,
        );

        // Open Shortcuts Overlay (F1): displays Speed Keys section and suppresses HUD badge.
        await tester.sendKeyEvent(LogicalKeyboardKey.f1);
        await tester.pumpAndSettle();
        expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);
        expect(
          find.text(StringConstants.shortcutsSpeedKeysSection),
          findsOneWidget,
        );
        expect(
          find.text(StringConstants.shortcutsSpeedKeysRow1Label),
          findsOneWidget,
        );
        expect(
          find.text(StringConstants.shortcutsSpeedKeysRow2Label),
          findsOneWidget,
        );
        expect(
          find.text(StringConstants.shortcutsSpeedKeysRow3Label),
          findsOneWidget,
        );
        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit1);
        await tester.pump();
        expect(
          find.byKey(FilmicViewfinderKeys.speedKeyHudBadge),
          findsNothing,
          reason: 'Speed Keys must not activate behind a modal dialog',
        );
        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit1);
        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await tester.pumpAndSettle();
        expect(find.byType(FilmicShortcutsOverlay), findsNothing);

        // Escape cancels an active hold without popping Film Lab.
        await tester.sendKeyDownEvent(LogicalKeyboardKey.keyD);
        await tester.pump();
        expect(
          find.byKey(FilmicViewfinderKeys.speedKeyHudBadge),
          findsOneWidget,
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await tester.pump();
        expect(
          find.byKey(FilmicViewfinderKeys.speedKeyHudBadge),
          findsNothing,
        );
        await tester.sendKeyUpEvent(LogicalKeyboardKey.keyD);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.filmLab),
        );

        // Lifecycle pause cancels an active hold without firing tap navigation.
        await tester.sendKeyDownEvent(LogicalKeyboardKey.keyS);
        await tester.pump();
        expect(
          find.byKey(FilmicViewfinderKeys.speedKeyHudBadge),
          findsOneWidget,
        );
        tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.paused);
        await tester.pump();
        expect(
          find.byKey(FilmicViewfinderKeys.speedKeyHudBadge),
          findsNothing,
        );
        tester.binding
            .handleAppLifecycleStateChanged(AppLifecycleState.resumed);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.keyS);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.filmLab),
        );
      },
    );

    testWidgets(
      'SpeedKeyHudBadge renders zero borders, translucent vulcanite surface, monochrome keycap, and fixed-width brass tabular readout',
      (tester) async {
        await _mountFullApp(
          tester,
          initialWorkspace: WorkspaceTab.filmLab,
        );

        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit1);
        await tester.pump();

        final badgeFinder = find.byKey(FilmicViewfinderKeys.speedKeyHudBadge);
        expect(badgeFinder, findsOneWidget);

        final decoratedBoxes = find.descendant(
          of: badgeFinder,
          matching: find.byWidgetPredicate(
            (w) => w is Container || w is DecoratedBox,
          ),
        );
        var sawVulcaniteBackdrop = false;
        for (final element in decoratedBoxes.evaluate()) {
          final Decoration? dec = switch (element.widget) {
            final Container c => c.decoration,
            final DecoratedBox d => d.decoration,
            _ => null,
          };
          if (dec is BoxDecoration) {
            expect(
              dec.border,
              isNull,
              reason: 'SpeedKeyHudBadge must have zero Border.all / BorderSide',
            );
            if (dec.color != null &&
                (dec.color!.a - LayoutConstants.speedKeyBadgeSurfaceAlpha)
                        .abs() <
                    0.02) {
              sawVulcaniteBackdrop = true;
            }
          }
        }
        expect(sawVulcaniteBackdrop, isTrue);

        final keyCapText = tester.widget<Text>(
          find.descendant(
            of: find.byKey(FilmicViewfinderKeys.speedKeyHudKeyCap),
            matching: find.byType(Text),
          ),
        );
        expect(
          keyCapText.style?.color,
          equals(FilmicColors.silverHalidePrimary),
        );

        final readoutFinder =
            find.byKey(FilmicViewfinderKeys.speedKeyHudReadout);
        final readoutText = tester.widget<Text>(readoutFinder);
        expect(
          readoutText.style?.color,
          equals(FilmicColors.brassDialAccent),
        );
        expect(
          readoutText.style?.fontFeatures,
          contains(const FontFeature.tabularFigures()),
        );
        final initialWidth = tester.getSize(readoutFinder).width;
        expect(
          initialWidth,
          closeTo(LayoutConstants.speedKeyReadoutWidth, 0.5),
        );

        // Scrub and verify readout width never jitters as digits change!
        final drag = await tester.startGesture(
          _dragOrigin,
          pointer: 90,
          kind: PointerDeviceKind.mouse,
        );
        await drag.moveBy(const Offset(95.0, 0.0));
        await tester.pump();
        expect(
          tester.getSize(readoutFinder).width,
          closeTo(initialWidth, 0.01),
        );

        await drag.up();
        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit1);
        await tester.pumpAndSettle();
      },
    );
  });

  group('S80.3 — Multi-Modal Pointer Audit (Dials, Wheels, Curve & Split)', () {
    testWidgets(
      'TactileDialRow updates live mid-drag before mouseup, steps via mouse wheel without scrolling parent list, and resets on double-tap',
      (tester) async {
        final scrollController = ScrollController();
        addTearDown(scrollController.dispose);
        var currentVal = 1.0;

        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: SizedBox(
                width: 420.0,
                height: 220.0,
                child: StatefulBuilder(
                  builder: (context, setState) => SingleChildScrollView(
                    controller: scrollController,
                    child: Column(
                      children: <Widget>[
                        TactileDialRow(
                          dialKey: FilmicFilmLabKeys.toneDialContrast,
                          label: FilmicFilmLabStrings.toneContrastLabel,
                          value: currentVal,
                          min: AppConstants.minContrast,
                          max: AppConstants.maxContrast,
                          step: 0.05,
                          defaultValue: 1.0,
                          formatted: '${currentVal.toStringAsFixed(2)}×',
                          onChanged: (next) =>
                              setState(() => currentVal = next),
                        ),
                        const SizedBox(height: 600.0),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final dialFinder = find.byKey(FilmicFilmLabKeys.toneDialContrast);
        expect(
          tester.getSize(dialFinder).height,
          greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
        final trackCenter = tester.getCenter(find.byType(VernierTrackControl));

        // 1. Live mid-drag update before pointerUp.
        final drag = await tester.startGesture(
          trackCenter,
          pointer: 100,
          kind: PointerDeviceKind.mouse,
        );
        await drag.moveBy(const Offset(50.0, 0.0));
        await tester.pump();
        expect(currentVal, greaterThan(1.15));
        await drag.up();
        await tester.pump();

        // 2. Mouse wheel over Vernier track steps dial WITHOUT scrolling parent list!
        final beforeWheelVal = currentVal;
        final mouse = TestPointer(101, PointerDeviceKind.mouse);
        await tester.sendEventToBinding(mouse.hover(trackCenter));
        await tester.sendEventToBinding(
          mouse.scroll(const Offset(0.0, _wheelUpDeltaDy)),
        );
        await tester.pump();
        expect(currentVal, greaterThan(beforeWheelVal));
        expect(
          scrollController.offset,
          equals(0.0),
          reason:
              'Mouse wheel over VernierTrackControl must not scroll parent SingleChildScrollView',
        );

        // 3. Double-tap resets cleanly back to defaultValue (1.0).
        await tester.tapAt(trackCenter);
        await tester.pump(_doubleTapGap);
        await tester.tapAt(trackCenter);
        await tester.pumpAndSettle();
        expect(currentVal, closeTo(1.0, _floatEps));
      },
    );

    testWidgets(
      'RotaryDialWheel, ToneCurveCanvasCard, ColorBalanceWheelsWidget, and SplitCompare update live mid-drag before mouseup',
      (tester) async {
        // 1. RotaryDialWheel: live drag + mouse wheel.
        var rotaryNorm = 0.5;
        var wheelSteps = 0;
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: SizedBox(
                width: 360.0,
                child: StatefulBuilder(
                  builder: (context, setState) => RotaryDialWheel(
                    parameterCode: 'EV',
                    parameterLabel: 'Exposure',
                    formattedValue: '0.0 EV',
                    normalizedPosition: rotaryNorm,
                    onStepDelta: (d) => wheelSteps += d,
                    onChangedNormalized: (n) => setState(() => rotaryNorm = n),
                  ),
                ),
              ),
            ),
          ),
        );
        final rotaryArea =
            find.byKey(FilmicViewfinderKeys.rotaryDialGestureArea);
        final rotaryDrag = await tester.startGesture(
          tester.getCenter(rotaryArea),
          pointer: 110,
          kind: PointerDeviceKind.mouse,
        );
        await rotaryDrag.moveBy(const Offset(45.0, 0.0));
        await tester.pump();
        expect(rotaryNorm, greaterThan(0.55));
        await rotaryDrag.up();

        final rotaryMouse = TestPointer(111, PointerDeviceKind.mouse);
        await tester.sendEventToBinding(
          rotaryMouse.hover(tester.getCenter(rotaryArea)),
        );
        await tester.sendEventToBinding(
          rotaryMouse.scroll(const Offset(0.0, _wheelUpDeltaDy)),
        );
        await tester.pump();
        expect(wheelSteps, equals(1));

        // 2. ToneCurveCanvasCard: live drag updates shadowLift before pointerUp.
        const bridge = FilmicBridgeService();
        var curveRecipe = bridge.presetForStock(FilmStockId.chrome64).recipe;
        final curves = bridge.evaluateToneCurves(curveRecipe);
        final initialLift = curveRecipe.shadowLift;
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: SizedBox(
                width: 320.0,
                child: StatefulBuilder(
                  builder: (context, setState) => ToneCurveCanvasCard(
                    curveSamples: curves,
                    midpointPivot: curveRecipe.curvesMidpoint,
                    toner: ChemicalTonerType.none,
                    recipe: curveRecipe,
                    onUpdateRecipe: (next) =>
                        setState(() => curveRecipe = next),
                  ),
                ),
              ),
            ),
          ),
        );
        final curveRect = tester
            .getRect(find.byKey(ToneCurveCanvasCard.interactiveCanvasKey));
        final shadowAnchor = Offset(
          curveRect.left + curveRect.width * 0.2,
          curveRect.center.dy,
        );
        final curveDrag = await tester.startGesture(
          shadowAnchor,
          pointer: 112,
          kind: PointerDeviceKind.mouse,
        );
        await curveDrag.moveBy(const Offset(0.0, -30.0));
        await tester.pump();
        expect(curveRecipe.shadowLift, greaterThan(initialLift + 0.1));
        await curveDrag.up();

        // 3. ColorBalanceWheelsWidget: live drag updates midtones before pointerUp.
        var midtones = ColorBalanceWheelValue.neutral;
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: SizedBox(
                width: 380.0,
                child: StatefulBuilder(
                  builder: (context, setState) => ColorBalanceWheelsWidget(
                    shadows: ColorBalanceWheelValue.neutral,
                    midtones: midtones,
                    highlights: ColorBalanceWheelValue.neutral,
                    onShadowsWheelChanged: (_, __) {},
                    onShadowsLumaChanged: (_) {},
                    onMidtonesWheelChanged: (hue, sat) => setState(
                      () => midtones = ColorBalanceWheelValue(
                        hueDeg: hue,
                        saturation: sat,
                        luma: midtones.luma,
                      ),
                    ),
                    onMidtonesLumaChanged: (_) {},
                    onHighlightsWheelChanged: (_, __) {},
                    onHighlightsLumaChanged: (_) {},
                  ),
                ),
              ),
            ),
          ),
        );
        final wheelCenter =
            tester.getCenter(find.byKey(GradingToolsKeys.colorWheelMidtones));
        final wheelDrag = await tester.startGesture(
          wheelCenter,
          pointer: 113,
          kind: PointerDeviceKind.mouse,
        );
        await wheelDrag.moveBy(const Offset(20.0, 0.0));
        await tester.pump();
        await wheelDrag.moveBy(const Offset(42.0, 0.0));
        await tester.pump();
        expect(midtones.saturation, greaterThan(0.05));
        await wheelDrag.up();
        await tester.pump(_settleStep);

        // 4. ViewfinderCanvas SplitCompare: live horizontal drag before pointerUp.
        var splitRatio = 0.5;
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: SizedBox(
                width: 360.0,
                height: 480.0,
                child: StatefulBuilder(
                  builder: (context, setState) => ViewfinderCanvas(
                    gradedBmpBytes: Uint8List(0),
                    ungradedBmpBytes: Uint8List(0),
                    gridMode: ViewfinderGridMode.none,
                    splitCompareEnabled: true,
                    splitCompareRatio: splitRatio,
                    falseColorEnabled: false,
                    focusDistanceM: 1.2,
                    stockCode: 'C64',
                    onUpdateSplitRatio: (next) =>
                        setState(() => splitRatio = next),
                  ),
                ),
              ),
            ),
          ),
        );
        final frameRect = tester.getRect(
          find.byKey(FilmicViewfinderKeys.viewfinderAspectRatioFrame),
        );
        final splitDrag = await tester.startGesture(
          frameRect.center,
          pointer: 114,
          kind: PointerDeviceKind.mouse,
        );
        await splitDrag.moveBy(const Offset(70.0, 0.0));
        await tester.pump();
        expect(splitRatio, greaterThan(0.6));
        await splitDrag.up();
      },
    );
  });

  group('S80.4a — Foldable Dual-Pane Darkroom Developing Badge Deduplication',
      () {
    testWidgets(
      'DarkroomVideoDevelopingBadge renders strictly once across portrait, standalone preview, and unfolded 840x700 / 1104x920 dual-pane Darkroom',
      (tester) async {
        // 1. Direct DarkroomVideoOverlayScope suppression check.
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: const Scaffold(
              body: DarkroomVideoOverlayScope(
                suppressCenterPlayOverlay: false,
                suppressTopDevelopingBadge: true,
                child: Column(
                  children: <Widget>[
                    DarkroomVideoDevelopingBadge(
                      progress: _developingProgressSample,
                    ),
                    DarkroomVideoDevelopingBadge(
                      progress: _developingProgressSample,
                      embeddedInSheet: true,
                    ),
                  ],
                ),
              ),
            ),
          ),
        );
        await tester.pump();
        expect(
            find.byKey(DarkroomVideoDevelopingBadge.badgeKey), findsOneWidget);

        // Prepare a controller state with an actively developing video clip selected.
        final container = createTestContainer();
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller =
            container.read(filmicStudioControllerProvider.notifier);
        final clip = _sampleDevelopingVideo(
          container.read(filmicStudioControllerProvider).activeRecipe,
        );
        controller.selectWorkspace(WorkspaceTab.darkroom);
        controller.state =
            container.read(filmicStudioControllerProvider).copyWith(
          capturedVideoClips: <VideoRollItem>[clip],
          selectedVideoClipId: clip.id,
          selectedRollItemId: clip.id,
        );

        // 2. Standalone DarkroomVideoPreview (no DarkroomVideoOverlayScope) -> strictly 1 badge.
        _configureViewport(tester, _phonePortraitViewport);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: DarkroomVideoPreview(
                  clip: clip,
                  controller: controller,
                ),
              ),
            ),
          ),
        );
        await tester.pump(_settleStep);
        expect(
            find.byKey(DarkroomVideoDevelopingBadge.badgeKey), findsOneWidget);

        // 3. Portrait Darkroom -> strictly 1 badge.
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: DarkroomWorkspace()),
            ),
          ),
        );
        await tester.pump(_settleStep);
        expect(
            find.byKey(DarkroomVideoDevelopingBadge.badgeKey), findsOneWidget);

        // 4. Unfolded dual-pane Book Darkroom at 840x700 and 1104x920 -> strictly 1 badge (never 2!).
        for (final (viewport, crease) in const <(Size, Rect)>[
          (
            _foldableDualPane840Viewport,
            Rect.fromLTWH(410.0, 0.0, 20.0, 700.0),
          ),
          (
            _foldableDualPane1104Viewport,
            Rect.fromLTWH(542.0, 0.0, 20.0, 920.0),
          ),
        ]) {
          _configureViewport(tester, viewport);
          await tester.pumpWidget(
            ProviderScope(
              overrides: <Override>[
                displayPostureProvider.overrideWith(
                  () => _FixedDisplayPostureNotifier(
                    DisplayPosture(
                      hingeStatus: DisplayHingeStatus.partiallyOpen,
                      divisionRects: <Rect>[crease],
                      isFoldableDevice: true,
                    ),
                  ),
                ),
              ],
              child: UncontrolledProviderScope(
                container: container,
                child: MaterialApp(
                  theme: FilmicTheme.buildDarkTheme(),
                  home: MediaQuery(
                    data: MediaQueryData(
                      size: viewport,
                      displayFeatures: <ui.DisplayFeature>[
                        ui.DisplayFeature(
                          bounds: crease,
                          type: ui.DisplayFeatureType.fold,
                          state: ui.DisplayFeatureState.postureHalfOpened,
                        ),
                      ],
                    ),
                    child: const Scaffold(body: DarkroomWorkspace()),
                  ),
                ),
              ),
            ),
          );
          await tester.pump(_settleStep);
          expect(
            find.byKey(FilmicDarkroomKeys.darkroomBookLayout),
            findsOneWidget,
            reason: 'Dual-pane Book Darkroom must mount at $viewport',
          );
          expect(
            find.byKey(DarkroomVideoDevelopingBadge.badgeKey),
            findsOneWidget,
            reason:
                'Dual-pane Book Darkroom at $viewport must render strictly 1 developing badge (never 2)',
          );
        }
      },
    );
  });
}
