import 'dart:ui' as ui;

import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/features/film_lab/film_lab_interactive_edit_scope.dart';
import 'package:filmic/src/features/shortcuts/filmic_shortcuts_overlay.dart';
import 'package:filmic/src/features/shortcuts/speed_key_scrub_controller.dart';
import 'package:filmic/src/features/shortcuts/speed_key_target.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _desktopViewport = Size(1280.0, 820.0);
const Offset _dragOrigin = Offset(640.0, 410.0);
const double _standardDragDeltaPx = 65.0;
const double _secondaryDragDeltaPx = 45.0;
const double _floatEps = 1e-3;
const double _ratioTolerance = 0.03;
const double _customManualTempK = 7200.0;
const double _customManualTint = 26.0;
const double _customAwbShiftK = 950.0;
const double _customAwbShiftTint = 24.0;
const double _staleAwbShiftK = 1100.0;
const double _staleAwbShiftTint = 28.0;
const double _nonBaselineExposureEv = 1.65;
const double _nonBaselineContrast = 1.75;

Future<ProviderContainer> _mountFullApp(
  WidgetTester tester, {
  WorkspaceTab initialWorkspace = WorkspaceTab.filmLab,
  List<Override> extraOverrides = const <Override>[],
}) async {
  tester.view.physicalSize = _desktopViewport;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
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

Future<void> _key(
  WidgetTester tester,
  ui.KeyEventType type,
  LogicalKeyboardKey logical,
  PhysicalKeyboardKey physical, {
  String? character,
}) async {
  tester.platformDispatcher.onKeyData?.call(
    ui.KeyData(
      type: type,
      physical: physical.usbHidUsage,
      logical: logical.keyId,
      timeStamp: Duration.zero,
      character: character,
      synthesized: true,
    ),
  );
  await tester.pump();
}

Future<void> _tapShifted(
  WidgetTester tester,
  LogicalKeyboardKey logical,
  PhysicalKeyboardKey physical, {
  String? character,
  bool releaseShiftFirst = false,
  VoidCallback? whileHeld,
}) async {
  await _key(
    tester,
    ui.KeyEventType.down,
    LogicalKeyboardKey.shiftLeft,
    PhysicalKeyboardKey.shiftLeft,
  );
  await _key(
    tester,
    ui.KeyEventType.down,
    logical,
    physical,
    character: character,
  );
  whileHeld?.call();
  if (releaseShiftFirst) {
    await _key(
      tester,
      ui.KeyEventType.up,
      LogicalKeyboardKey.shiftLeft,
      PhysicalKeyboardKey.shiftLeft,
    );
    await _key(tester, ui.KeyEventType.up, logical, physical);
  } else {
    await _key(tester, ui.KeyEventType.up, logical, physical);
    await _key(
      tester,
      ui.KeyEventType.up,
      LogicalKeyboardKey.shiftLeft,
      PhysicalKeyboardKey.shiftLeft,
    );
  }
  await tester.pumpAndSettle();
}

Future<TestGesture> _dragHorizontally(
  WidgetTester tester, {
  required int pointer,
  double dx = _standardDragDeltaPx,
}) async {
  final gesture = await tester.startGesture(
    _dragOrigin,
    pointer: pointer,
    kind: PointerDeviceKind.mouse,
  );
  await gesture.moveBy(Offset(dx, 0.0));
  await tester.pump();
  return gesture;
}

Future<void> _resetSpeedKeyWithZero(
  WidgetTester tester,
  LogicalKeyboardKey key,
) async {
  await tester.sendKeyDownEvent(key);
  await tester.pump();
  await tester.sendKeyEvent(LogicalKeyboardKey.digit0);
  await tester.pump();
  await tester.sendKeyUpEvent(key);
  await tester.pumpAndSettle();
}

Future<void> _assertFilmLabClicksUnblocked(
  WidgetTester tester,
  ProviderContainer container,
  FilmLabSection targetSection,
) async {
  expect(find.byKey(FilmicViewfinderKeys.speedKeyGestureLayer), findsNothing);
  expect(find.byKey(FilmicViewfinderKeys.speedKeyHudBadge), findsNothing);
  expect(
    FilmLabInteractiveEditTracker.activeInteractiveLodMode.kind,
    equals(FrbInteractiveLodKind.full),
  );
  final tab = find.byKey(FilmicFilmLabKeys.filmLabSection(targetSection.code));
  expect(tab, findsOneWidget);
  await tester.tap(tab);
  await tester.pumpAndSettle();
  expect(
    container.read(filmicStudioControllerProvider).activeFilmLabSection,
    equals(targetSection),
  );
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S80.3 — Adversarial Edge Cases & Regressions', () {
    testWidgets(
      '1. Speed Key scrub on photo with active FrbPhotoEditDocument + Layer-3 modifier preserves Exposure & Contrast across subsequent modifier toggle',
      (tester) async {
        expect(
          SpeedKeyTarget.saturation.label,
          equals(FilmicFilmLabStrings.hslSaturationLabel),
        );
        final container = await _mountFullApp(
          tester,
          initialWorkspace: WorkspaceTab.viewfinder,
        );
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        await tester.runAsync(() async {
          ctrl.selectCaptureMode(CaptureMode.singleRawDng);
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
        });
        ctrl
          ..selectCapturedFrame(0)
          ..openSelectedPhotoInFilmLab();
        await tester.pumpAndSettle();

        expect(ctrl.toggleOrAddModifierKind(ModifierKind.filmGrain), isTrue);
        await tester.pumpAndSettle();
        final before = container.read(filmicStudioControllerProvider);
        expect(before.filmLabGradesSelectedPhoto, isTrue);
        expect(before.activeEditDocument, isNotNull);
        final initialEv = before.activeRecipe.exposureCompensation;
        final initialContrast = before.activeRecipe.contrast;

        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit1);
        await tester.pump();
        final evDrag = await _dragHorizontally(tester, pointer: 101);
        await evDrag.up();
        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit1);
        await tester.pumpAndSettle();
        final scrubbedEv = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .exposureCompensation;
        expect(scrubbedEv, greaterThan(initialEv + 0.5));

        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit2);
        await tester.pump();
        final cDrag = await _dragHorizontally(tester, pointer: 102);
        await cDrag.up();
        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit2);
        await tester.pumpAndSettle();
        final scrubbedContrast = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .contrast;
        expect(scrubbedContrast, greaterThan(initialContrast + 0.2));
        expect(
          container.read(filmicStudioControllerProvider).activeEditDocument,
          isNotNull,
        );

        for (final kind in <ModifierKind>[
          ModifierKind.vignette,
          ModifierKind.filmGrain,
        ]) {
          expect(ctrl.toggleOrAddModifierKind(kind), isTrue);
          await tester.pumpAndSettle();
          final r = container.read(filmicStudioControllerProvider).activeRecipe;
          expect(r.exposureCompensation, closeTo(scrubbedEv, _floatEps));
          expect(r.contrast, closeTo(scrubbedContrast, _floatEps));
        }
      },
    );

    testWidgets(
      '2. Overlapping Speed Keys (hold 1 + drag -> press 2 + drag -> release 1 -> drag 2 -> release 2) transfer cleanly and unblock clicks',
      (tester) async {
        final container = await _mountFullApp(tester);
        container.read(filmicStudioControllerProvider.notifier)
          ..selectFilmLabSection(FilmLabSection.filmStocks)
          ..setExposureCompensation(0.0)
          ..setContrast(1.0);
        await tester.pumpAndSettle();

        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit1);
        await tester.pump();
        final drag1 = await _dragHorizontally(tester, pointer: 201);
        final evAfter1 = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .exposureCompensation;
        expect(evAfter1, greaterThan(0.5));
        await drag1.up();

        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit2);
        await tester.pump();
        final keyCap2 = find.descendant(
          of: find.byKey(FilmicViewfinderKeys.speedKeyHudKeyCap),
          matching: find.text(SpeedKeyTarget.contrast.keyCap),
        );
        expect(keyCap2, findsOneWidget);
        final drag2a = await _dragHorizontally(tester, pointer: 202);
        final contrastMid = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .contrast;
        expect(contrastMid, greaterThan(1.2));
        await drag2a.up();

        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit1);
        await tester.pump();
        expect(keyCap2, findsOneWidget);

        final drag2b = await _dragHorizontally(
          tester,
          pointer: 203,
          dx: _secondaryDragDeltaPx,
        );
        final after2 = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(after2.contrast, greaterThan(contrastMid + 0.1));
        expect(after2.exposureCompensation, closeTo(evAfter1, _floatEps));
        await drag2b.up();

        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit2);
        await tester.pumpAndSettle();
        await _assertFilmLabClicksUnblocked(
          tester,
          container,
          FilmLabSection.toneCurves,
        );
      },
    );

    testWidgets(
      '3. Real US shifted-digit events (Shift + exclamation/digit1) apply 0.1x fine scrub and close cleanly regardless of release order',
      (tester) async {
        final container = await _mountFullApp(tester);
        final ctrl = container.read(filmicStudioControllerProvider.notifier)
          ..selectFilmLabSection(FilmLabSection.toneCurves)
          ..setExposureCompensation(0.0);
        await tester.pumpAndSettle();

        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit1);
        await tester.pump();
        final coarseDrag = await _dragHorizontally(tester, pointer: 301);
        final coarseDelta = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .exposureCompensation;
        await coarseDrag.up();
        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit1);
        await tester.pumpAndSettle();
        expect(coarseDelta, greaterThan(0.5));

        var pointer = 302;
        for (final releaseShiftFirst in <bool>[false, true]) {
          ctrl.setExposureCompensation(0.0);
          await tester.pump();
          await _key(
            tester,
            ui.KeyEventType.down,
            LogicalKeyboardKey.shiftLeft,
            PhysicalKeyboardKey.shiftLeft,
          );
          await _key(
            tester,
            ui.KeyEventType.down,
            LogicalKeyboardKey.exclamation,
            PhysicalKeyboardKey.digit1,
            character: '!',
          );
          expect(
            find.byKey(FilmicViewfinderKeys.speedKeyHudFineBadge),
            findsOneWidget,
          );
          final fineDrag = await _dragHorizontally(tester, pointer: pointer++);
          final fineDelta = container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation;
          await fineDrag.up();
          if (releaseShiftFirst) {
            await _key(
              tester,
              ui.KeyEventType.up,
              LogicalKeyboardKey.shiftLeft,
              PhysicalKeyboardKey.shiftLeft,
            );
            await _key(
              tester,
              ui.KeyEventType.up,
              LogicalKeyboardKey.digit1,
              PhysicalKeyboardKey.digit1,
            );
          } else {
            await _key(
              tester,
              ui.KeyEventType.up,
              LogicalKeyboardKey.exclamation,
              PhysicalKeyboardKey.digit1,
            );
            await _key(
              tester,
              ui.KeyEventType.up,
              LogicalKeyboardKey.shiftLeft,
              PhysicalKeyboardKey.shiftLeft,
            );
          }
          await tester.pumpAndSettle();
          expect(
            fineDelta / coarseDelta,
            closeTo(LayoutConstants.speedKeyFineMultiplier, _ratioTolerance),
          );
          expect(
            find.byKey(FilmicViewfinderKeys.speedKeyHudBadge),
            findsNothing,
          );
        }
        await _assertFilmLabClicksUnblocked(
          tester,
          container,
          FilmLabSection.hslColorMixer,
        );
      },
    );

    testWidgets(
      '4. Shift + unscrubbed tap suppresses tap actions (Shift+D/S/F/1) and AZERTY Shift+Z (physical keyW) never arms shadowLift',
      (tester) async {
        final container = await _mountFullApp(
          tester,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(
              RecordingCameraService(),
            ),
          ],
        );
        final ctrl = container.read(filmicStudioControllerProvider.notifier)
          ..selectFilmLabSection(FilmLabSection.toneCurves);
        await tester.pumpAndSettle();

        for (final releaseShiftFirst in <bool>[false, true]) {
          await _tapShifted(
            tester,
            LogicalKeyboardKey.keyD,
            PhysicalKeyboardKey.keyD,
            character: 'D',
            releaseShiftFirst: releaseShiftFirst,
          );
          expect(
            container.read(filmicStudioControllerProvider).activeWorkspace,
            equals(WorkspaceTab.filmLab),
          );
        }

        await _tapShifted(
          tester,
          LogicalKeyboardKey.keyS,
          PhysicalKeyboardKey.keyS,
          character: 'S',
        );
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.filmLab),
        );

        final chromeBefore = filmLabChromeToggleSignal.value;
        await _tapShifted(
          tester,
          LogicalKeyboardKey.keyF,
          PhysicalKeyboardKey.keyF,
          character: 'F',
        );
        expect(filmLabChromeToggleSignal.value, equals(chromeBefore));

        await _tapShifted(
          tester,
          LogicalKeyboardKey.exclamation,
          PhysicalKeyboardKey.digit1,
          character: '!',
        );
        expect(
          container.read(filmicStudioControllerProvider).activeFilmLabSection,
          equals(FilmLabSection.toneCurves),
        );

        // AZERTY Shift+Z (logical keyZ, physical keyW) must NEVER arm shadowLift.
        await _tapShifted(
          tester,
          LogicalKeyboardKey.keyZ,
          PhysicalKeyboardKey.keyW,
          character: 'Z',
          whileHeld: () => expect(
            find.byKey(FilmicViewfinderKeys.speedKeyHudBadge),
            findsNothing,
          ),
        );

        // Viewfinder: unscrubbed Shift+1 must NOT switch capture mode.
        ctrl
          ..selectWorkspace(WorkspaceTab.viewfinder)
          ..selectCaptureMode(CaptureMode.singleFilmJpeg);
        await tester.pumpAndSettle();
        await _tapShifted(
          tester,
          LogicalKeyboardKey.exclamation,
          PhysicalKeyboardKey.digit1,
          character: '!',
        );
        expect(
          container.read(filmicStudioControllerProvider).captureMode,
          equals(CaptureMode.singleFilmJpeg),
        );
      },
    );

    testWidgets(
      '5. Shift + Hold Speed Key + 0 (logical parenthesisRight, physical digit0) resets held parameter to stock baseline',
      (tester) async {
        final container = await _mountFullApp(tester);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        final baseline = ctrl.activeFilmSimBaselineRecipe;
        final expectedEv =
            baseline.defaultExposureEv +
            container
                .read(filmicStudioControllerProvider)
                .activePushPullStop
                .exposureEvOffset;
        ctrl
          ..setExposureCompensation(_nonBaselineExposureEv)
          ..setContrast(_nonBaselineContrast);
        await tester.pumpAndSettle();

        await _key(
          tester,
          ui.KeyEventType.down,
          LogicalKeyboardKey.shiftLeft,
          PhysicalKeyboardKey.shiftLeft,
        );
        await _key(
          tester,
          ui.KeyEventType.down,
          LogicalKeyboardKey.exclamation,
          PhysicalKeyboardKey.digit1,
          character: '!',
        );
        await _key(
          tester,
          ui.KeyEventType.down,
          LogicalKeyboardKey.parenthesisRight,
          PhysicalKeyboardKey.digit0,
          character: ')',
        );
        await _key(
          tester,
          ui.KeyEventType.up,
          LogicalKeyboardKey.parenthesisRight,
          PhysicalKeyboardKey.digit0,
        );
        await _key(
          tester,
          ui.KeyEventType.up,
          LogicalKeyboardKey.exclamation,
          PhysicalKeyboardKey.digit1,
        );
        await _key(
          tester,
          ui.KeyEventType.up,
          LogicalKeyboardKey.shiftLeft,
          PhysicalKeyboardKey.shiftLeft,
        );
        await tester.pumpAndSettle();

        final afterEv = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(afterEv.exposureCompensation, closeTo(expectedEv, _floatEps));
        expect(afterEv.contrast, closeTo(_nonBaselineContrast, _floatEps));

        // Hold 2 + Shift + 0 () / digit0) resets Contrast cleanly too.
        await _key(
          tester,
          ui.KeyEventType.down,
          LogicalKeyboardKey.digit2,
          PhysicalKeyboardKey.digit2,
        );
        await _key(
          tester,
          ui.KeyEventType.down,
          LogicalKeyboardKey.shiftLeft,
          PhysicalKeyboardKey.shiftLeft,
        );
        await _key(
          tester,
          ui.KeyEventType.down,
          LogicalKeyboardKey.parenthesisRight,
          PhysicalKeyboardKey.digit0,
          character: ')',
        );
        await _key(
          tester,
          ui.KeyEventType.up,
          LogicalKeyboardKey.parenthesisRight,
          PhysicalKeyboardKey.digit0,
        );
        await _key(
          tester,
          ui.KeyEventType.up,
          LogicalKeyboardKey.shiftLeft,
          PhysicalKeyboardKey.shiftLeft,
        );
        await _key(
          tester,
          ui.KeyEventType.up,
          LogicalKeyboardKey.digit2,
          PhysicalKeyboardKey.digit2,
        );
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.contrast,
          closeTo(baseline.contrast, _floatEps),
        );
      },
    );

    testWidgets(
      '6. Blocking-modifier cancellation (including KeyUp/KeyRepeat while Ctrl held) and modal opening (F1/?/Dialog) cancel cleanly without trapping clicks',
      (tester) async {
        final container = await _mountFullApp(tester);
        container
            .read(filmicStudioControllerProvider.notifier)
            .selectFilmLabSection(FilmLabSection.filmStocks);
        await tester.pumpAndSettle();

        // 6a. Ctrl during active scrub cancels immediately & unblocks clicks.
        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit1);
        await tester.pump();
        final dragCtrl = await _dragHorizontally(tester, pointer: 601);
        expect(
          FilmLabInteractiveEditTracker.activeInteractiveLodMode.kind,
          equals(FrbInteractiveLodKind.scrubbing),
        );
        await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
        await tester.pump();
        expect(find.byKey(FilmicViewfinderKeys.speedKeyHudBadge), findsNothing);
        expect(
          FilmLabInteractiveEditTracker.activeInteractiveLodMode.kind,
          equals(FrbInteractiveLodKind.full),
        );
        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit1);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
        await dragCtrl.up();
        await tester.pumpAndSettle();
        await _assertFilmLabClicksUnblocked(
          tester,
          container,
          FilmLabSection.toneCurves,
        );

        // 6b. KeyUpEvent and KeyRepeatEvent while Ctrl held both cancel hold.
        final direct = SpeedKeyScrubController(
          readStudioState: () => container.read(filmicStudioControllerProvider),
          readController: () =>
              container.read(filmicStudioControllerProvider.notifier),
          isEligibleContext: () => true,
          onNavigateWorkspace: (_) {},
        );
        addTearDown(direct.dispose);
        for (final event in <KeyEvent>[
          const KeyUpEvent(
            physicalKey: PhysicalKeyboardKey.digit1,
            logicalKey: LogicalKeyboardKey.digit1,
            timeStamp: Duration(milliseconds: 50),
          ),
          const KeyRepeatEvent(
            physicalKey: PhysicalKeyboardKey.digit1,
            logicalKey: LogicalKeyboardKey.digit1,
            timeStamp: Duration(milliseconds: 80),
          ),
        ]) {
          expect(
            direct.handleKeyEvent(
              const KeyDownEvent(
                physicalKey: PhysicalKeyboardKey.digit1,
                logicalKey: LogicalKeyboardKey.digit1,
                timeStamp: Duration.zero,
              ),
            ),
            isTrue,
          );
          await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
          direct.handleKeyEvent(event);
          expect(direct.isHoldingKey, isFalse);
          await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
        }

        // 6c & 6d. F1 and ? (Shift+/) during active scrub cancel cleanly.
        for (final (useQuestion, holdKey, pointer, nextSection)
            in <(bool, LogicalKeyboardKey, int, FilmLabSection)>[
              (
                false,
                LogicalKeyboardKey.digit1,
                602,
                FilmLabSection.hslColorMixer,
              ),
              (
                true,
                LogicalKeyboardKey.digit2,
                603,
                FilmLabSection.grainAndOptics,
              ),
            ]) {
          await tester.sendKeyDownEvent(holdKey);
          await tester.pump();
          final drag = await _dragHorizontally(tester, pointer: pointer);
          expect(
            FilmLabInteractiveEditTracker.activeInteractiveLodMode.kind,
            equals(FrbInteractiveLodKind.scrubbing),
          );
          if (useQuestion) {
            await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
            await tester.sendKeyEvent(LogicalKeyboardKey.slash);
            await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
          } else {
            await tester.sendKeyEvent(LogicalKeyboardKey.f1);
          }
          await tester.pumpAndSettle();
          expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);
          expect(
            find.byKey(FilmicViewfinderKeys.speedKeyHudBadge),
            findsNothing,
          );
          expect(
            find.byKey(FilmicViewfinderKeys.speedKeyGestureLayer),
            findsNothing,
          );
          expect(
            FilmLabInteractiveEditTracker.activeInteractiveLodMode.kind,
            equals(FrbInteractiveLodKind.full),
          );
          await tester.sendKeyEvent(LogicalKeyboardKey.escape);
          await tester.pumpAndSettle();
          await drag.up();
          await tester.sendKeyUpEvent(holdKey);
          await tester.pumpAndSettle();
          await _assertFilmLabClicksUnblocked(tester, container, nextSection);
        }

        // 6e. Arbitrary ModalRoute (showDialog) cancels active hold via route guard.
        await tester.sendKeyDownEvent(LogicalKeyboardKey.digit1);
        await tester.pump();
        final dragDlg = await _dragHorizontally(tester, pointer: 604);
        final shellCtx = tester.element(find.byType(FilmicStudioShell));
        final dialogFuture = showDialog<void>(
          context: shellCtx,
          builder: (_) => const AlertDialog(title: Text('Modal')),
        );
        await tester.pumpAndSettle();
        expect(find.byKey(FilmicViewfinderKeys.speedKeyHudBadge), findsNothing);
        expect(
          FilmLabInteractiveEditTracker.activeInteractiveLodMode.kind,
          equals(FrbInteractiveLodKind.full),
        );
        Navigator.of(shellCtx, rootNavigator: true).pop();
        await dialogFuture;
        await dragDlg.up();
        await tester.sendKeyUpEvent(LogicalKeyboardKey.digit1);
        await tester.pumpAndSettle();
        await _assertFilmLabClicksUnblocked(
          tester,
          container,
          FilmLabSection.filmStocks,
        );
      },
    );

    testWidgets(
      '7. Independent Temperature (3+0) and Tint (4+0) resets never alter the other channel in AWB, manual, or stale-shift states',
      (tester) async {
        final container = await _mountFullApp(tester);
        final ctrl = container.read(filmicStudioControllerProvider.notifier)
          ..selectFilmStock(FilmStockId.golden200);
        await tester.pumpAndSettle();
        final base = ctrl.activeFilmSimBaselineRecipe;
        final baseTempK = base.effectiveTemperatureK;
        final baseTint = base.smartAwb ? base.awbShiftTint : base.tint;

        // 7a. AWB mode (smartAwb: true) with custom awbShiftKelvin + awbShiftTint.
        final customAwb = base.copyWith(
          smartAwb: true,
          awbShiftKelvin: _customAwbShiftK,
          awbShiftTint: _customAwbShiftTint,
        );
        ctrl.updateRecipe(customAwb);
        await tester.pump();
        final customAwbTempK = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .effectiveTemperatureK;
        await _resetSpeedKeyWithZero(tester, LogicalKeyboardKey.digit4);
        final awbTint = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(
          SpeedKeyTarget.tint.readValue(awbTint),
          closeTo(baseTint, _floatEps),
        );
        expect(awbTint.smartAwb, equals(base.smartAwb));
        expect(awbTint.awbShiftKelvin, closeTo(_customAwbShiftK, _floatEps));
        expect(
          awbTint.effectiveTemperatureK,
          closeTo(customAwbTempK, _floatEps),
        );

        ctrl.updateRecipe(customAwb);
        await tester.pump();
        await _resetSpeedKeyWithZero(tester, LogicalKeyboardKey.digit3);
        final awbTemp = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(awbTemp.effectiveTemperatureK, closeTo(baseTempK, _floatEps));
        expect(awbTemp.smartAwb, equals(base.smartAwb));
        expect(awbTemp.awbShiftTint, closeTo(_customAwbShiftTint, _floatEps));
        expect(
          SpeedKeyTarget.tint.readValue(awbTemp),
          closeTo(_customAwbShiftTint, _floatEps),
        );

        // 7b. Manual mode (smartAwb: false) with custom temperature + tint + shifts.
        final customManual = base.copyWith(
          smartAwb: false,
          temperature: _customManualTempK,
          tint: _customManualTint,
          awbShiftKelvin: _customAwbShiftK,
          awbShiftTint: _customAwbShiftTint,
        );
        ctrl.updateRecipe(customManual);
        await tester.pump();
        await _resetSpeedKeyWithZero(tester, LogicalKeyboardKey.digit4);
        final manTint = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(
          SpeedKeyTarget.tint.readValue(manTint),
          closeTo(baseTint, _floatEps),
        );
        expect(manTint.temperature, closeTo(_customManualTempK, _floatEps));
        expect(manTint.awbShiftKelvin, closeTo(_customAwbShiftK, _floatEps));

        ctrl.updateRecipe(customManual);
        await tester.pump();
        await _resetSpeedKeyWithZero(tester, LogicalKeyboardKey.digit3);
        final manTemp = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(manTemp.effectiveTemperatureK, closeTo(baseTempK, _floatEps));
        expect(manTemp.tint, closeTo(_customManualTint, _floatEps));
        expect(manTemp.awbShiftTint, closeTo(_customAwbShiftTint, _floatEps));

        // 7c. Stale AWB shift jump-prevention on smartAwb restoration.
        ctrl.updateRecipe(
          base.copyWith(
            smartAwb: false,
            temperature: baseTempK,
            tint: _customManualTint,
            awbShiftKelvin: _staleAwbShiftK,
          ),
        );
        await tester.pump();
        await _resetSpeedKeyWithZero(tester, LogicalKeyboardKey.digit4);
        final staleTemp = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(
          SpeedKeyTarget.tint.readValue(staleTemp),
          closeTo(baseTint, _floatEps),
        );
        expect(staleTemp.effectiveTemperatureK, closeTo(baseTempK, _floatEps));

        ctrl.updateRecipe(
          base.copyWith(
            smartAwb: false,
            temperature: _customManualTempK,
            tint: baseTint,
            awbShiftTint: _staleAwbShiftTint,
          ),
        );
        await tester.pump();
        await _resetSpeedKeyWithZero(tester, LogicalKeyboardKey.digit3);
        final staleTint = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(staleTint.effectiveTemperatureK, closeTo(baseTempK, _floatEps));
        expect(
          SpeedKeyTarget.tint.readValue(staleTint),
          closeTo(baseTint, _floatEps),
        );
      },
    );

    testWidgets(
      '8. X11 Shift+question (?) and F1 both open and dismiss FilmicShortcutsOverlay without repeat flicker or modified-chord leaks',
      (tester) async {
        final container = await _mountFullApp(
          tester,
          initialWorkspace: WorkspaceTab.viewfinder,
        );
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        for (final workspace in <WorkspaceTab>[
          WorkspaceTab.viewfinder,
          WorkspaceTab.filmLab,
        ]) {
          ctrl.selectWorkspace(workspace);
          await tester.pumpAndSettle();

          // Real US X11 Shift+/ emits LogicalKeyboardKey.question while Shift_L is held.
          await _tapShifted(
            tester,
            LogicalKeyboardKey.question,
            PhysicalKeyboardKey.slash,
            character: '?',
            releaseShiftFirst: true,
          );
          expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);

          // Repeat while held must not immediately dismiss the open overlay.
          await _key(
            tester,
            ui.KeyEventType.down,
            LogicalKeyboardKey.shiftLeft,
            PhysicalKeyboardKey.shiftLeft,
          );
          await _key(
            tester,
            ui.KeyEventType.repeat,
            LogicalKeyboardKey.question,
            PhysicalKeyboardKey.slash,
            character: '?',
          );
          await _key(
            tester,
            ui.KeyEventType.up,
            LogicalKeyboardKey.shiftLeft,
            PhysicalKeyboardKey.shiftLeft,
          );
          await tester.pumpAndSettle();
          expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);

          // Second US X11 Shift+question dismisses the overlay.
          await _tapShifted(
            tester,
            LogicalKeyboardKey.question,
            PhysicalKeyboardKey.slash,
            character: '?',
          );
          expect(find.byType(FilmicShortcutsOverlay), findsNothing);

          // Bare F1 opens and second bare F1 dismisses; F1 repeat stays open.
          await tester.sendKeyDownEvent(LogicalKeyboardKey.f1);
          await tester.pumpAndSettle();
          expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);

          await tester.sendKeyRepeatEvent(LogicalKeyboardKey.f1);
          await tester.pumpAndSettle();
          expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);

          await tester.sendKeyUpEvent(LogicalKeyboardKey.f1);
          await tester.pumpAndSettle();
          expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);

          await tester.sendKeyEvent(LogicalKeyboardKey.f1);
          await tester.pumpAndSettle();
          expect(find.byType(FilmicShortcutsOverlay), findsNothing);

          // Modified Alt+F1 and Ctrl+F1 must stay ignored.
          for (final modifier in <LogicalKeyboardKey>[
            LogicalKeyboardKey.altLeft,
            LogicalKeyboardKey.controlLeft,
          ]) {
            await tester.sendKeyDownEvent(modifier);
            await tester.sendKeyEvent(LogicalKeyboardKey.f1);
            await tester.sendKeyUpEvent(modifier);
            await tester.pumpAndSettle();
            expect(find.byType(FilmicShortcutsOverlay), findsNothing);
          }
        }
      },
    );
  });
}
