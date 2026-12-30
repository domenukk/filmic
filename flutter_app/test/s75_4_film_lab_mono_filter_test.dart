import 'dart:typed_data';

import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/widgets/filmic_edge_fade_mask.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/rust/recipe.dart' show MonoContrastFilter;
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phonePortraitViewport = Size(390.0, 844.0);
const Size _compact360Viewport = Size(360.0, 800.0);
const Duration _settleStep = Duration(milliseconds: 120);
const Duration _postSettleFlush = Duration(seconds: 9);

void _configureViewport(WidgetTester tester, Size size) {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

void _expectZeroBordersInside(Finder root) {
  final containers = find.descendant(
    of: root,
    matching: find.byType(Container),
  );
  for (final element in containers.evaluate()) {
    final decoration = (element.widget as Container).decoration;
    if (decoration is BoxDecoration) {
      expect(decoration.border, isNull);
    }
  }
}

Future<void> _tapMonoChip(
  WidgetTester tester,
  MonoContrastGlassFilter filter, {
  bool asyncGrade = false,
}) async {
  final chip = find.byKey(FilmicFilmLabKeys.filmLabMonoFilterChip(filter.name));
  await tester.ensureVisible(chip);
  await tester.pump();
  if (asyncGrade) {
    await tester.runAsync(() async {
      await tester.tap(chip);
      await Future<void>.delayed(_settleStep);
    });
  } else {
    await tester.tap(chip);
  }
  await tester.pump(_settleStep);
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S75.4 — Film Lab Monochrome Wratten Contrast Filter Strip', () {
    testWidgets(
      'shows borderless Wratten filter chips on Classic B&W / monochrome recipes, updates monoContrastFilter, and hides cleanly on color stocks',
      (tester) async {
        _configureViewport(tester, _compact360Viewport);
        final container = createTestContainer();
        await tester.runAsync(() => selectCalibrationBench(container));
        final ctrl = container.read(filmicStudioControllerProvider.notifier);
        ctrl
          ..selectFilmStock(FilmStockId.golden200)
          ..selectWorkspace(WorkspaceTab.filmLab)
          ..selectFilmLabSection(FilmLabSection.filmStocks);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: FilmLabWorkspace())),
          ),
        );
        await tester.pump(_settleStep);

        final stripFinder = find.byKey(
          FilmicFilmLabKeys.filmLabMonoContrastFilterStrip,
        );
        expect(stripFinder, findsNothing);

        ctrl.selectFilmStock(FilmStockId.classicBw);
        await tester.pump(_settleStep);
        expect(tester.takeException(), isNull);
        expect(stripFinder, findsOneWidget);
        expect(
          find.descendant(
            of: stripFinder,
            matching: find.byType(HorizontalEdgeFadeMask),
          ),
          findsOneWidget,
        );
        _expectZeroBordersInside(stripFinder);

        for (final label in const <String>[
          FilmicFilmLabStrings.monoFilterNoneLabel,
          FilmicFilmLabStrings.monoFilterYellowLabel,
          FilmicFilmLabStrings.monoFilterOrangeLabel,
          FilmicFilmLabStrings.monoFilterRedLabel,
          FilmicFilmLabStrings.monoFilterGreenLabel,
        ]) {
          expect(
            find.descendant(of: stripFinder, matching: find.text(label)),
            findsOneWidget,
          );
        }

        for (final filter in MonoContrastGlassFilter.values) {
          final size = tester.getSize(
            find.byKey(FilmicFilmLabKeys.filmLabMonoFilterChip(filter.name)),
          );
          expect(
            size.width,
            greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
          );
          expect(
            size.height,
            greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
          );
        }

        final baselineMatrix = List<double>.from(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .colorMatrix,
        );
        await _tapMonoChip(tester, MonoContrastGlassFilter.red);
        final stateAfterRed = container.read(filmicStudioControllerProvider);
        expect(
          stateAfterRed.activeRecipe.monoContrastFilter,
          equals(MonoContrastFilter.red),
        );
        expect(stateAfterRed.activeRecipe.colorMatrix, equals(baselineMatrix));

        for (final monoStock in const <FilmStockId>[
          FilmStockId.ironAndSilver,
          FilmStockId.fadedNewsprint,
        ]) {
          ctrl.selectFilmStock(monoStock);
          await tester.pump(_settleStep);
          expect(stripFinder, findsOneWidget);
        }

        ctrl.selectFilmStock(FilmStockId.golden200);
        await tester.pump(_settleStep);
        expect(stripFinder, findsNothing);

        ctrl.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(saturation: 0.0),
        );
        await tester.pump(_settleStep);
        expect(stripFinder, findsOneWidget);

        await tester.pump(_postSettleFlush);
      },
    );

    testWidgets(
      'Darkroom -> Film Lab photo edit reveals Wratten filters on Classic B&W, re-renders photo preview on Red (#25) / Yellow (#8), and never clobbers live ACTIVE_RECIPE',
      (tester) async {
        _configureViewport(tester, _phonePortraitViewport);
        const bridge = FilmicBridgeService();
        final container = createTestContainer();
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        await tester.runAsync(() async {
          await selectCalibrationBench(container);
          ctrl
            ..selectFilmStock(FilmStockId.golden200)
            ..selectCaptureMode(CaptureMode.singleRawDng);
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
        });

        ctrl.selectFilmStock(FilmStockId.chrome64);
        expect(bridge.activeRecipe().filmStock, equals(FilmStockId.chrome64));
        expect(
          bridge.activeRecipe().monoContrastFilter,
          equals(MonoContrastFilter.none),
        );

        ctrl
          ..openSelectedPhotoInFilmLab()
          ..selectFilmLabSection(FilmLabSection.filmStocks);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .filmLabGradesSelectedPhoto,
          isTrue,
        );

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: FilmLabWorkspace())),
          ),
        );
        await tester.pump(_settleStep);

        final stripFinder = find.byKey(
          FilmicFilmLabKeys.filmLabMonoContrastFilterStrip,
        );
        expect(stripFinder, findsNothing);

        await tester.runAsync(() async {
          ctrl.selectFilmStock(FilmStockId.classicBw);
          await Future<void>.delayed(_settleStep);
        });
        await tester.pump(_settleStep);
        expect(stripFinder, findsOneWidget);
        expect(bridge.activeRecipe().filmStock, equals(FilmStockId.chrome64));

        final unfilteredMonoBmp = Uint8List.fromList(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .developed
              .previewBmpBytes,
        );

        await _tapMonoChip(
          tester,
          MonoContrastGlassFilter.red,
          asyncGrade: true,
        );
        final afterRed = container.read(filmicStudioControllerProvider);
        expect(
          afterRed.activeRecipe.monoContrastFilter,
          equals(MonoContrastFilter.red),
        );
        expect(
          afterRed.selectedCapture!.recipeSnapshot.monoContrastFilter,
          equals(MonoContrastFilter.red),
        );
        expect(
          afterRed.selectedCapture!.developed.previewBmpBytes,
          isNot(equals(unfilteredMonoBmp)),
        );
        expect(bridge.activeRecipe().filmStock, equals(FilmStockId.chrome64));
        expect(
          bridge.activeRecipe().monoContrastFilter,
          equals(MonoContrastFilter.none),
        );

        await _tapMonoChip(
          tester,
          MonoContrastGlassFilter.yellow,
          asyncGrade: true,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .monoContrastFilter,
          equals(MonoContrastFilter.yellow),
        );
        expect(bridge.activeRecipe().filmStock, equals(FilmStockId.chrome64));
        expect(
          bridge.activeRecipe().monoContrastFilter,
          equals(MonoContrastFilter.none),
        );

        ctrl.selectFilmStock(FilmStockId.golden200);
        await tester.pump(_settleStep);
        expect(stripFinder, findsNothing);
        expect(bridge.activeRecipe().filmStock, equals(FilmStockId.chrome64));

        await tester.pump(_postSettleFlush);
      },
    );

    testWidgets(
      'S75.5: Darkroom Classic B&W Red (#25) -> None preserves Classic B&W matrix (not stashed Chrome 64), records Undo, and isolates live camera studioState + persisted settings',
      (tester) async {
        _configureViewport(tester, _phonePortraitViewport);
        const bridge = FilmicBridgeService();
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        final ctrl = container.read(filmicStudioControllerProvider.notifier);

        await tester.runAsync(() async {
          await selectCalibrationBench(container);
          ctrl
            ..selectFilmStock(FilmStockId.golden200)
            ..selectCaptureMode(CaptureMode.singleRawDng);
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
        });

        ctrl
          ..selectFilmStock(FilmStockId.chrome64)
          ..flushPersistedStudioSettings();
        final chrome64Matrix = List<double>.from(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .colorMatrix,
        );
        expect(
          container.read(filmicStudioControllerProvider).monoContrastFilter,
          equals(MonoContrastGlassFilter.none),
        );

        ctrl
          ..openSelectedPhotoInFilmLab()
          ..selectFilmLabSection(FilmLabSection.filmStocks);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: FilmLabWorkspace())),
          ),
        );
        await tester.pump(_settleStep);

        await tester.runAsync(() async {
          ctrl.selectFilmStock(FilmStockId.classicBw);
          await Future<void>.delayed(_settleStep);
        });
        await tester.pump(_settleStep);

        final classicBwMatrix = List<double>.from(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .colorMatrix,
        );
        expect(classicBwMatrix, isNot(equals(chrome64Matrix)));

        await _tapMonoChip(
          tester,
          MonoContrastGlassFilter.red,
          asyncGrade: true,
        );
        final afterRed = container.read(filmicStudioControllerProvider);
        expect(
          afterRed.activeRecipe.monoContrastFilter,
          equals(MonoContrastFilter.red),
        );
        expect(afterRed.activeRecipe.colorMatrix, equals(classicBwMatrix));
        expect(
          afterRed.monoContrastFilter,
          equals(MonoContrastGlassFilter.none),
          reason:
              'Photo-edit mono filter must not pollute live-camera studioState.monoContrastFilter',
        );

        await _tapMonoChip(
          tester,
          MonoContrastGlassFilter.none,
          asyncGrade: true,
        );
        final afterNone = container.read(filmicStudioControllerProvider);
        expect(
          afterNone.activeRecipe.monoContrastFilter,
          equals(MonoContrastFilter.none),
        );
        expect(
          afterNone.activeRecipe.colorMatrix,
          equals(classicBwMatrix),
          reason:
              'Clearing mono filter to None during photo edit must preserve Classic B&W matrix, not stashed Chrome 64',
        );
        expect(
          afterNone.monoContrastFilter,
          equals(MonoContrastGlassFilter.none),
        );

        ctrl.undoEdit();
        await tester.pump(_settleStep);
        final afterUndo = container.read(filmicStudioControllerProvider);
        expect(
          afterUndo.activeRecipe.monoContrastFilter,
          equals(MonoContrastFilter.red),
          reason: 'Undo after Red -> None must restore Red (#25)',
        );
        expect(afterUndo.activeRecipe.colorMatrix, equals(classicBwMatrix));

        ctrl
          ..finishPhotoEdit(keepChanges: true)
          ..flushPersistedStudioSettings();
        await tester.pump(_settleStep);
        final afterFinish = container.read(filmicStudioControllerProvider);
        expect(afterFinish.activeStockId, equals(FilmStockId.chrome64));
        expect(
          afterFinish.monoContrastFilter,
          equals(MonoContrastGlassFilter.none),
        );
        expect(
          bridge.activeRecipe().monoContrastFilter,
          equals(MonoContrastFilter.none),
        );

        final persisted = await tester.runAsync(
          () => CaptureRollStore(
            blobs: openCaptureRollBlobs(locations),
            bridge: bridge,
          ).loadStudioSettings(),
        );
        expect(
          persisted?.monoContrastFilter,
          isNot(equals(MonoContrastGlassFilter.red)),
          reason:
              'Photo-edit mono filter must never pollute persisted studio_settings.json',
        );

        ctrl
          ..selectFilmStock(FilmStockId.classicBw)
          ..setMonoContrastFilter(MonoContrastGlassFilter.red);
        expect(
          container.read(filmicStudioControllerProvider).monoContrastFilter,
          equals(MonoContrastGlassFilter.red),
        );
        ctrl.selectFilmStock(FilmStockId.chrome64);
        expect(
          container.read(filmicStudioControllerProvider).monoContrastFilter,
          equals(MonoContrastGlassFilter.none),
          reason:
              'selectFilmStock in live-camera mode must sync studioState.monoContrastFilter with activeRecipe',
        );

        await tester.pump(_postSettleFlush);
      },
    );
  });
}
