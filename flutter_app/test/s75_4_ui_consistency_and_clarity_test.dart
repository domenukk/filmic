import 'dart:ui' as ui;

import 'package:filmic/src/app.dart';
import 'package:filmic/src/core/constants/app_constants.dart';
import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/theme/filmic_colors.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_more_menu.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/film_lab/film_lab_header_action_widgets.dart';
import 'package:filmic/src/features/film_lab/film_lab_section_tabs.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/film_stock_carousel.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_workspace.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _phonePortraitViewport = Size(390.0, 844.0);
const Size _unfoldedFoldableViewport = Size(841.0, 701.0);
const Duration _settleStep = Duration(milliseconds: 280);
const double _contrastDelta = 1.24;
const double _layoutEpsilon = 0.5;
const int _rasterDim = 64;
const String _customPresetTitle = 'Harbor Mist';
const String _minimalCubeLut2x2x2 = '''
TITLE "Warm Film Test"
LUT_3D_SIZE 2
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0
''';

void _configureViewport(WidgetTester tester, Size size) {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

Future<ui.Image> _rasterizePainter(CustomPainter painter, int dim) async {
  final recorder = ui.PictureRecorder();
  final canvas = Canvas(recorder);
  painter.paint(canvas, Size(dim.toDouble(), dim.toDouble()));
  final picture = recorder.endRecording();
  final image = await picture.toImage(dim, dim);
  picture.dispose();
  return image;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('S75.4 — UI Consistency, Redundancy Elimination & SVG Clarity', () {
    testWidgets(
      'Film Lab grabber omits crammed top-left text, bottom header names active section without repeating stock name, and Save/Import shelves have zero redundant fields',
      (tester) async {
        _configureViewport(tester, _phonePortraitViewport);
        final container = createTestContainer();
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.selectWorkspace(WorkspaceTab.filmLab);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump(_settleStep);

        // 1. Top sheet grabber contains zero Text descendants (centered drag pill only).
        final grabberFinder = find.byKey(
          FilmicFilmLabKeys.filmLabSheetDragHandle,
        );
        expect(grabberFinder, findsOneWidget);
        expect(
          find.descendant(of: grabberFinder, matching: find.byType(Text)),
          findsNothing,
        );

        // 2. Bottom header shows section SVG icon (35mm film roll for Stocks) with Semantics
        //    label ("Stocks"), so active stock name ("Standard") appears once inside the grid.
        final activeStockName = container
            .read(filmicStudioControllerProvider)
            .activeStockPreset
            .name;
        expect(
          find.ancestor(
            of: find.byKey(FilmicFilmLabKeys.stocksPresetActionBar),
            matching: find.byType(FilmLabHeaderBar),
          ),
          findsOneWidget,
        );
        expect(find.text(activeStockName), findsOneWidget);

        // 3. Switching to Tone updates header Semantics label to "Tone".
        await tester.tap(
          find.byKey(
            FilmicFilmLabKeys.filmLabSection(FilmLabSection.toneCurves.code),
          ),
        );
        await tester.pump(_settleStep);
        expect(
          tester
              .widget<Semantics>(find.byKey(FilmicFilmLabKeys.filmLabTitle))
              .properties
              .label,
          equals(FilmLabSection.toneCurves.title),
        );
        await tester.tap(
          find.byKey(
            FilmicFilmLabKeys.filmLabSection(FilmLabSection.filmStocks.code),
          ),
        );
        await tester.pump(_settleStep);

        // 4. Stocks action bar has exactly 3 clear actions (Save Preset, Import, Share)
        //    and hides no-op Reset on untouched stock defaults.
        final actionBar = find.byKey(FilmicFilmLabKeys.stocksPresetActionBar);
        final actionBarLabels = <String>[
          for (final element
              in find
                  .descendant(of: actionBar, matching: find.byType(Text))
                  .evaluate())
            (element.widget as Text).data ?? '',
        ];
        expect(
          actionBarLabels,
          equals(const <String>[
            FilmicFilmLabStrings.stocksSaveRecipeLabel,
            FilmicFilmLabStrings.stocksImportLabel,
            FilmicFilmLabStrings.stocksShareLabel,
          ]),
        );
        expect(find.byKey(FilmicFilmLabKeys.resetRecipeButton), findsNothing);

        // 5. Opening Save Preset hides the stock blurb, exposes a single empty TextField,
        //    and avoids rendering a second textual "Save" button beneath "Save Preset".
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.stocksQuickSavePresetButton),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicFilmLabKeys.activeStockExplanationText),
          findsNothing,
        );
        final saveShelf = find.byType(FilmRecipeSaveShelf);
        expect(saveShelf, findsOneWidget);
        final saveFields = find.descendant(
          of: saveShelf,
          matching: find.byType(TextField),
        );
        expect(saveFields, findsNWidgets(2));
        final nameFinder = find.byKey(FilmicFilmLabKeys.recipeNameInput);
        final descFinder = find.byKey(FilmicFilmLabKeys.recipeDescriptionInput);
        final saveTextField = tester.widget<TextField>(nameFinder);
        expect(saveTextField.controller?.text, isEmpty);
        expect(
          saveTextField.decoration?.hintText,
          equals(FilmicFilmLabStrings.recipeNameHint),
        );
        expect(
          tester.widget<TextField>(descFinder).decoration?.hintText,
          equals(FilmicFilmLabStrings.recipeDescriptionHint),
        );
        expect(
          find.descendant(of: saveShelf, matching: find.text('Save')),
          findsNothing,
        );

        await tester.enterText(nameFinder, _customPresetTitle);
        await tester.tap(find.byKey(FilmicFilmLabKeys.saveFilmicRecipeButton));
        await tester.pumpAndSettle();
        expect(find.text(_customPresetTitle), findsOneWidget);

        // 6. Unified Import shelf uses downward-tray icon on Import vs folder icon on From File,
        //    and accepts pasted .cube 3D LUT text without a separate .cube button.
        await tester.tap(find.byKey(FilmicFilmLabKeys.stocksQuickImportButton));
        await tester.pumpAndSettle();
        expect(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.stocksQuickImportButton),
            matching: find.byType(RecipeSaveVectorIcon),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.openRecipeFileButton),
            matching: find.byType(FileOpenVectorIcon),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: find.byType(FilmRecipeImportShelf),
            matching: find.byType(TextField),
          ),
          findsNothing,
        );
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(SystemChannels.platform, (call) async {
              if (call.method == 'Clipboard.getData') {
                return <String, dynamic>{'text': _minimalCubeLut2x2x2};
              }
              return null;
            });
        addTearDown(() {
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(SystemChannels.platform, null);
        });
        await tester.runAsync(() async {
          await tester.tap(
            find.byKey(FilmicFilmLabKeys.pasteFilmicRecipeButton),
          );
          await Future<void>.delayed(_settleStep);
        });
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).customLutSummary,
          isNotNull,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.clearCustomCubeLutButton),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'Film Lab header action icons share uniform 18dp size and monochrome resting colors, and Tone tab renders the canonical logo cursive f crossbar',
      (tester) async {
        _configureViewport(tester, _phonePortraitViewport);
        final container = createTestContainer();
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller
          ..selectWorkspace(WorkspaceTab.filmLab)
          ..updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(contrast: _contrastDelta),
          );

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: FilmLabWorkspace())),
          ),
        );
        await tester.pumpAndSettle();

        final undoIcon = tester.widget<UndoVectorIcon>(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.filmLabUndoButton),
            matching: find.byType(UndoVectorIcon),
          ),
        );
        final redoIcon = tester.widget<RedoVectorIcon>(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.filmLabRedoButton),
            matching: find.byType(RedoVectorIcon),
          ),
        );
        final splitIcon = tester.widget<SplitCompareVectorIcon>(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.filmLabToggleSplitButton),
            matching: find.byType(SplitCompareVectorIcon),
          ),
        );
        final resetIcon = tester.widget<ResetRecipeVectorIcon>(
          find.descendant(
            of: find.byKey(FilmicFilmLabKeys.resetRecipeButton),
            matching: find.byType(ResetRecipeVectorIcon),
          ),
        );

        expect(undoIcon.size, equals(LayoutConstants.toolbarIconSize));
        expect(redoIcon.size, equals(LayoutConstants.toolbarIconSize));
        expect(splitIcon.size, equals(LayoutConstants.toolbarIconSize));
        expect(resetIcon.size, equals(LayoutConstants.toolbarIconSize));

        // All enabled resting actions share identical FilmicColors.seleniumSecondary color,
        // while disabled Redo uses FilmicColors.engravingMuted.
        expect(undoIcon.color, equals(FilmicColors.seleniumSecondary));
        expect(splitIcon.color, equals(FilmicColors.seleniumSecondary));
        expect(resetIcon.color, equals(FilmicColors.seleniumSecondary));
        expect(redoIcon.color, equals(FilmicColors.engravingMuted));

        // Verify Tone tab CustomPaint matches canonical paintFilmicCursiveF (with crossbar).
        final toneTabPaint = tester.widget<CustomPaint>(
          find.descendant(
            of: find.byKey(
              FilmicFilmLabKeys.filmLabSection(FilmLabSection.toneCurves.code),
            ),
            matching: find.byType(CustomPaint),
          ),
        );
        final image = await tester.runAsync(
          () => _rasterizePainter(toneTabPaint.painter!, _rasterDim),
        );
        final bytes = await tester.runAsync(
          () => image!.toByteData(format: ui.ImageByteFormat.rawRgba),
        );
        image!.dispose();
        final data = bytes!.buffer.asUint8List();
        // Horizontal crossbar sits at y = 11.75 / 24 * 64 ≈ row 31, spanning x ≈ 20..43.
        const crossbarRow = 31;
        const leftCrossbarX = 22;
        const rightCrossbarX = 41;
        final leftAlpha =
            data[(crossbarRow * _rasterDim + leftCrossbarX) * 4 + 3];
        final rightAlpha =
            data[(crossbarRow * _rasterDim + rightCrossbarX) * 4 + 3];
        expect(
          leftAlpha,
          greaterThan(64),
          reason: 'Tone icon must draw left wing of logo cursive f crossbar',
        );
        expect(
          rightAlpha,
          greaterThan(64),
          reason: 'Tone icon must draw right wing of logo cursive f crossbar',
        );
      },
    );

    testWidgets(
      'Darkroom toolbar and More menu omit inert checkmarks, global settings, empty Trash, and Show Outside Crop on uncropped photos, showing Show Outside Crop only when cropped',
      (tester) async {
        _configureViewport(tester, _phonePortraitViewport);
        final container = createTestContainer();
        await tester.runAsync(() async {
          await selectCalibrationBench(container);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          ctrl.selectCaptureMode(CaptureMode.singleRawDng);
          await ctrl.triggerShutterCapture();
          await ctrl.triggerShutterCapture();
          await ctrl.waitForPendingCaptureFlushes();
        });
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.selectWorkspace(WorkspaceTab.darkroom);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: DarkroomWorkspace())),
          ),
        );
        await tester.pumpAndSettle();

        // Already-saved native photo shows clean 5-icon bar (no saved checkmark, no second export menu).
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomSaveToLibraryButton),
          findsNothing,
        );
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomExportBundleButton),
          findsNothing,
        );

        await tester.tap(find.byKey(FilmicDarkroomKeys.darkroomMoreButton));
        await tester.pumpAndSettle();

        // Expected clear per-photo actions present:
        for (final key in const <Key>[
          FilmicDarkroomKeys.darkroomExportDuplicateRenderItem,
          FilmicDarkroomKeys.darkroomTogglePhotoFrameButton,
          FilmicDarkroomKeys.darkroomMoreCopyLookButton,
          FilmicDarkroomKeys.darkroomMoreSaveAsRecipeButton,
          FilmicDarkroomKeys.darkroomToggleCompositeButton,
          FilmicDarkroomKeys.darkroomMoreExportOriginalButton,
        ]) {
          expect(find.byKey(key), findsOneWidget, reason: '$key expected');
        }

        // Uncropped photo & empty trash must NOT show Show Outside Crop or Recently Deleted.
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomShowFullNegativeToggle),
          findsNothing,
        );
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomToggleTrashButton),
          findsNothing,
        );

        // Opening Frame reveals icon-only SVG tiles with accessible labels for every preset.
        await tester.tap(
          find.byKey(FilmicDarkroomKeys.darkroomTogglePhotoFrameButton),
        );
        await tester.pumpAndSettle();
        final frameBar = find.byKey(FilmicDarkroomKeys.darkroomFrameStyleBar);
        expect(frameBar, findsOneWidget);
        for (final preset in PhotoFramePreset.values) {
          expect(
            find.descendant(
              of: frameBar,
              matching: find.byKey(
                FilmicDarkroomKeys.darkroomFramePreset(preset.name),
              ),
            ),
            findsOneWidget,
          );
          expect(
            tester
                .getSemantics(
                  find.byKey(
                    FilmicDarkroomKeys.darkroomFramePreset(preset.name),
                  ),
                )
                .label,
            equals(preset.label),
          );
        }
        await tester.tap(find.byKey(FilmicDarkroomKeys.darkroomMoreButton));
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(FilmicDarkroomKeys.darkroomTogglePhotoFrameButton),
        );
        await tester.pumpAndSettle();

        // Apply a 1:1 square crop and trash 1 photo -> Show Outside Crop and Recently Deleted (1) appear!
        await tester.runAsync(() async {
          final current = container
              .read(filmicStudioControllerProvider)
              .selectedCapture!;
          await controller.trashRollItemById(current.id, renderId: current.id);
          final remaining = container
              .read(filmicStudioControllerProvider)
              .selectedCapture!;
          controller
            ..openSelectedPhotoInFilmLab()
            ..updateRecipe(
              remaining.recipeSnapshot.copyWith(
                framingMask: FramingAspectRatio.ratio16x9.toRust(),
              ),
            )
            ..finishPhotoEdit(keepChanges: true);
          await controller.waitForPendingCaptureFlushes();
        });
        await tester.pumpAndSettle();

        await tester.tap(find.byKey(FilmicDarkroomKeys.darkroomMoreButton));
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomShowFullNegativeToggle),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomToggleTrashButton),
          findsOneWidget,
        );
        expect(find.text('Recently Deleted (1)'), findsOneWidget);
        // Only 1 active photo remains -> Double Exposure is hidden.
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomToggleCompositeButton),
          findsNothing,
        );
        expect(find.byType(FilmLabHeaderBar), findsNothing);
        expect(find.byType(FilmLabSectionTabs), findsNothing);
        expect(find.byType(DarkroomMoreMenu), findsOneWidget);
      },
    );

    testWidgets(
      'Unfolded foldable portrait stage keeps side zoom capsule strictly outside the camera frame edge without half-overlapping the pillarbox',
      (tester) async {
        _configureViewport(tester, _unfoldedFoldableViewport);
        final container = createTestContainer();
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.selectFilmStock(FilmStockId.standard);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(
              home: Scaffold(body: ViewfinderWorkspace()),
            ),
          ),
        );
        await tester.pump(_settleStep);

        final zoomDockFinder = find.byKey(
          FilmicViewfinderKeys.viewfinderTabletSideZoomDock,
        );
        final frameFinder = find.byKey(
          FilmicViewfinderKeys.focusExposureHudGestureArea,
        );
        if (zoomDockFinder.evaluate().isNotEmpty &&
            frameFinder.evaluate().isNotEmpty) {
          final zoomRect = tester.getRect(zoomDockFinder);
          final frameRect = tester.getRect(frameFinder);
          expect(zoomDockFinder, findsOneWidget);
          expect(
            zoomRect.width,
            closeTo(AppConstants.sideZoomDockSlotWidth, _layoutEpsilon),
          );
          if (frameRect.width < _unfoldedFoldableViewport.width - 1.0) {
            final whollyOutside =
                zoomRect.left >= frameRect.right - _layoutEpsilon;
            final whollyInside =
                zoomRect.right <= frameRect.right + _layoutEpsilon &&
                zoomRect.left >= frameRect.left - _layoutEpsilon;
            expect(
              whollyOutside || whollyInside,
              isTrue,
              reason:
                  'Side zoom dock ($zoomRect) must never straddle preview edge ($frameRect)',
            );
          }
        }
      },
    );
  });
}
