import 'dart:io';

import 'package:filmic_flutter/main.dart';
import 'package:filmic_flutter/src/features/film_lab/film_stock_carousel.dart';
import 'package:filmic_flutter/src/features/film_lab/filmic_recipe_io_panel.dart';
import 'package:filmic_flutter/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic_flutter/src/services/filmic_recipe_io_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('FilmStockCatalogPanel & Recipe Studio Widget Tests', () {
    testWidgets(
      'Renders all 10 emulsions, toggles 3D LUT editor, and toggles Recipe Studio',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        const bridge = FilmicBridgeService();
        final catalog = bridge.loadFilmStockCatalog();
        expect(catalog.length, equals(10));

        FilmStockId selectedStock = FilmStockId.kodachrome64;
        String? importedCube;
        bool clearedCube = false;

        await tester.pumpWidget(
          ProviderScope(
            child: MaterialApp(
              theme: ThemeData.dark(),
              home: Scaffold(
                body: StatefulBuilder(
                builder: (context, setState) {
                  return SingleChildScrollView(
                    child: FilmStockCatalogPanel(
                      catalog: catalog,
                      activeStockId: selectedStock,
                      customLutSummary: null,
                      onSelectStock: (id) => setState(() => selectedStock = id),
                      onImportCustomCubeLut: (cube) => importedCube = cube,
                      onClearCustomCubeLut: () => clearedCube = true,
                    ),
                  );
                },
              ),
            ),
          ),
        ),
      );
        await tester.pumpAndSettle();

        // Verify clean EMULSIONS header and stock names.
        expect(find.text('EMULSIONS'), findsOneWidget);
        expect(find.text('Chrome 64'), findsOneWidget);
        expect(find.text('Vivid 400'), findsOneWidget);
        expect(find.text('Tungsten 800T'), findsOneWidget);
        expect(find.text('Nostalgic Sun'), findsOneWidget);
        expect(find.text('Golden 200'), findsOneWidget);
        expect(find.text('Classic B&W'), findsOneWidget);

        // Tap Vivid 400 and verify selection update.
        await tester.tap(find.text('Vivid 400'));
        await tester.pumpAndSettle();
        expect(selectedStock, equals(FilmStockId.vivid400));

        // Open 3D LUT editor.
        final lutBtn = find.byKey(
          const Key('toggle_custom_lut_editor_button'),
        );
        await tester.ensureVisible(lutBtn);
        await tester.tap(lutBtn);
        await tester.pumpAndSettle();

        expect(find.text('Apply LUT'), findsOneWidget);
        expect(find.text('Load File'), findsOneWidget);

        // Apply sample LUT.
        final applyBtn = find.byKey(
          const Key('validate_and_apply_cube_lut_button'),
        );
        await tester.ensureVisible(applyBtn);
        await tester.tap(applyBtn);
        await tester.pumpAndSettle();
        expect(importedCube, isNotNull);
        expect(importedCube, contains('LUT_3D_SIZE 2'));
        expect(clearedCube, isFalse);

        // Close LUT editor.
        await tester.tap(lutBtn);
        await tester.pumpAndSettle();

        // Open Recipe Studio via .filmic button.
        final recipeStudioBtn = find.byKey(
          const Key('toggle_filmic_recipe_studio_button'),
        );
        await tester.ensureVisible(recipeStudioBtn);
        await tester.tap(recipeStudioBtn);
        await tester.pumpAndSettle();

        // Emulsions list must be hidden and Recipe Studio displayed.
        expect(find.text('Film Recipe Studio'), findsOneWidget);
        expect(find.byType(FilmicRecipeIoPanel), findsOneWidget);
        expect(find.text('EMULSIONS'), findsNothing);

        // Close Recipe Studio and verify emulsions list restored.
        await tester.tap(find.text('Close'));
        await tester.pumpAndSettle();
        expect(find.text('EMULSIONS'), findsOneWidget);
        expect(find.text('Chrome 64'), findsOneWidget);
      },
    );
  });

  group('FilmicRecipeIoPanel Full Integration & Persistence', () {
    testWidgets(
      'Saves .filmic recipe, switches stock, restores recipe, shares deep-link, and imports JSON',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final testRecipesDir =
            Directory.systemTemp.createTempSync('filmic_recipes_test');
        addTearDown(() {
          if (testRecipesDir.existsSync()) {
            testRecipesDir.deleteSync(recursive: true);
          }
        });

        final container = ProviderContainer(
          overrides: [
            filmicRecipeIoServiceProvider.overrideWithValue(
              FilmicRecipeIoService(
                recipesDirectoryOverride: testRecipesDir.path,
              ),
            ),
          ],
        );
        addTearDown(container.dispose);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(
              home: Scaffold(
                body: SingleChildScrollView(
                  child: FilmicRecipeIoPanel(),
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final initialCount = container
            .read(filmicStudioControllerProvider)
            .savedFilmicRecipes
            .length;
        expect(initialCount, equals(2));
        // Verify initial action buttons and library.
        expect(find.text('Save'), findsOneWidget);
        expect(find.text('Share'), findsOneWidget);
        expect(find.text('Export'), findsOneWidget);
        expect(
          find.textContaining('LIBRARY (2)'),
          findsOneWidget,
        );

        // Edit recipe title and notes.
        final titleField = find.byKey(const Key('recipe_name_input'));
        await tester.ensureVisible(titleField);
        await tester.enterText(titleField, 'Alpine Golden Sunset');
        await tester.pumpAndSettle();

        final notesField = find.byKey(const Key('recipe_description_input'));
        await tester.ensureVisible(notesField);
        await tester.enterText(notesField, 'High contrast golden hour look');
        await tester.pumpAndSettle();

        // Tap Save.
        final saveBtn = find.byKey(const Key('save_filmic_recipe_button'));
        await tester.ensureVisible(saveBtn);
        await tester.tap(saveBtn);
        await tester.pumpAndSettle();

        // Verify library grew to 3 recipes and new recipe is ACTIVE.
        expect(
          find.textContaining('LIBRARY (3)'),
          findsOneWidget,
        );
        expect(find.text('Alpine Golden Sunset'), findsOneWidget);
        expect(find.text('Active'), findsOneWidget);

        // Switch to Golden 200 in state.
        container.read(filmicStudioControllerProvider.notifier).selectFilmStock(
              FilmStockId.golden200,
            );
        await tester.pumpAndSettle();

        // Restore our saved recipe by tapping Load.
        final loadAlpineBtn = find.byKey(
          const Key('load_saved_filmic_alpine-golden-sunset.filmic'),
        );
        expect(loadAlpineBtn, findsOneWidget);
        await tester.tap(loadAlpineBtn);
        await tester.pumpAndSettle();

        final currentState = container.read(filmicStudioControllerProvider);
        expect(currentState.activeRecipe.name, equals('Alpine Golden Sunset'));

        // Tap Share Link (filmic://).
        final shareBtn = find.byKey(const Key('share_filmic_link_button'));
        await tester.ensureVisible(shareBtn);
        await tester.tap(shareBtn);
        await tester.pumpAndSettle();

        final stateAfterShare = container.read(filmicStudioControllerProvider);
        expect(
          stateAfterShare.lastExportedDeepLink,
          startsWith('filmic://recipe?json='),
        );

        // Tap Export JSON.
        final exportJsonBtn = find.byKey(
          const Key('copy_filmic_json_button'),
        );
        await tester.ensureVisible(exportJsonBtn);
        await tester.tap(exportJsonBtn);
        await tester.pumpAndSettle();

        // Import recipe via input bar using valid deep-link.
        const bridge = FilmicBridgeService();
        final importRecipe = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .copyWith(
              name: 'Imported Neon Vibe',
              filmStock: 'Tungsten 800T',
            );
        final validImportLink = bridge.encodeDeepLink(importRecipe);
        final importField = find.byKey(
          const Key('filmic_import_input_field'),
        );
        await tester.ensureVisible(importField);
        await tester.enterText(importField, validImportLink);
        await tester.pumpAndSettle();

        final importSubmitBtn = find.byKey(
          const Key('import_filmic_recipe_button'),
        );
        await tester.ensureVisible(importSubmitBtn);
        await tester.tap(importSubmitBtn);
        await tester.pumpAndSettle();

        final stateAfterImport = container.read(filmicStudioControllerProvider);
        expect(stateAfterImport.activeRecipe.name, equals('Imported Neon Vibe'));
        expect(stateAfterImport.activeRecipe.filmStock, equals('Tungsten 800T'));
      },
    );
  });

  group('Viewfinder Advanced Overlays & Manual Dials', () {
    testWidgets(
      'Viewfinder toggles Level, Scopes, Zebra, Peaking, IRE False Color, and Manual Dials',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final container = ProviderContainer();
        addTearDown(container.dispose);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        // Viewfinder is the dominant centerpiece.
        expect(find.byType(ViewfinderCanvas), findsOneWidget);

        // Open telemetry / Pro Camera HUD tools bar via ⋯ button.
        final toolsBtn = find.byKey(
          const Key('toggle_viewfinder_tools_button'),
        );
        await tester.ensureVisible(toolsBtn);
        await tester.tap(toolsBtn);
        await tester.pumpAndSettle();

        // Toggle Focus Peaking.
        final peakBtn = find.byKey(const Key('assist_toggle_peaking'));
        await tester.ensureVisible(peakBtn);
        await tester.tap(peakBtn);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .peakingSensitivity,
          greaterThan(0.0),
        );

        // Toggle Zebra clipping stripes.
        final zebraBtn = find.byKey(const Key('assist_toggle_zebra'));
        await tester.ensureVisible(zebraBtn);
        await tester.tap(zebraBtn);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .zebraStripesEnabled,
          isTrue,
        );

        // Toggle False Color IRE.
        final falseColorBtn = find.byKey(
          const Key('assist_toggle_false_color'),
        );
        await tester.ensureVisible(falseColorBtn);
        await tester.tap(falseColorBtn);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .falseColorEnabled,
          isTrue,
        );

        // Toggle A/B split preview.
        final splitBtn = find.byKey(const Key('assist_toggle_split'));
        await tester.ensureVisible(splitBtn);
        await tester.tap(splitBtn);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).splitCompareEnabled,
          isTrue,
        );

        // Open manual Vernier dials strip via exposure pill.
        final dialsBtn = find.byKey(
          const Key('toggle_manual_dials_button'),
        );
        await tester.ensureVisible(dialsBtn);
        await tester.tap(dialsBtn);
        await tester.pumpAndSettle();

        // Select ISO dial tab.
        await tester.tap(find.byKey(const Key('dial_tab_isoSensitivity')));
        await tester.pumpAndSettle();

        // Step ISO up.
        final initialIso =
            container.read(filmicStudioControllerProvider).activeRecipe.iso;
        final stepPlusBtn =
            find.byKey(const Key('dial_step_up_button'));
        await tester.ensureVisible(stepPlusBtn);
        await tester.tap(stepPlusBtn);
        await tester.pumpAndSettle();

        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.iso,
          greaterThan(initialIso),
        );

        // Step Shutter dial.
        final initialShutter =
            container.read(filmicStudioControllerProvider).shutterSpeedS;
        await tester.tap(find.byKey(const Key('dial_tab_shutterSpeed')));
        await tester.pumpAndSettle();
        await tester.tap(stepPlusBtn);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).shutterSpeedS,
          isNot(equals(initialShutter)),
        );

        // Step EV dial.
        await tester.tap(find.byKey(const Key('dial_tab_exposureComp')));
        await tester.pumpAndSettle();
        await tester.tap(stepPlusBtn);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          greaterThan(0.0),
        );

        // Step White Balance dial.
        final initialWb = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .temperature;
        final wbDialFinder = find.byKey(const Key('dial_tab_whiteBalanceK'));
        await tester.ensureVisible(wbDialFinder);
        await tester.pumpAndSettle();
        await tester.tap(wbDialFinder);
        await tester.pumpAndSettle();
        await tester.tap(stepPlusBtn);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .temperature,
          greaterThan(initialWb),
        );

        // Step Focus Distance dial.
        final initialFocus =
            container.read(filmicStudioControllerProvider).focusDistanceM;
        final focusDialFinder = find.byKey(const Key('dial_tab_focusDistance'));
        await tester.ensureVisible(focusDialFinder);
        await tester.pumpAndSettle();
        await tester.tap(focusDialFinder);
        await tester.pumpAndSettle();
        await tester.tap(stepPlusBtn);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).focusDistanceM,
          greaterThan(initialFocus),
        );

        // Close manual dials.
        await tester.tap(dialsBtn);
        await tester.pumpAndSettle();
      },
    );
  });
}
