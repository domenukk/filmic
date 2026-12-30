import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/features/film_lab/film_stock_carousel.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas.dart';
import 'package:filmic/src/services/storage_locations_io.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('FilmStockCatalogPanel & Recipe Studio Widget Tests', () {
    testWidgets(
      'Renders all 12 emulsions, toggles 3D LUT editor, and toggles Recipe Studio',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        const bridge = FilmicBridgeService();
        final catalog = bridge.loadFilmStockCatalog();
        expect(catalog.length, equals(12));

        FilmStockId selectedStock = FilmStockId.chrome64;
        String? importedCube;
        bool clearedCube = false;

        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[
              storageOverride(createTestStorageLocations()),
            ],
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
                        onSelectStock: (id) =>
                            setState(() => selectedStock = id),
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

        // Verify clean stock explanation header (without 'EMULSIONS' bloat) and stock names.
        expect(find.text('EMULSIONS'), findsNothing);
        expect(
          find.byKey(const Key('active_stock_explanation_text')),
          findsOneWidget,
        );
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

        // Open unified Import shelf and apply a .cube LUT via 1-tap Paste.
        const sampleCube =
            'LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1';
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(SystemChannels.platform, (call) async {
              if (call.method == 'Clipboard.getData') {
                return <String, dynamic>{'text': sampleCube};
              }
              return null;
            });
        addTearDown(() {
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(SystemChannels.platform, null);
        });
        final importBtn = find.byKey(FilmicFilmLabKeys.stocksQuickImportButton);
        await tester.ensureVisible(importBtn);
        await tester.tap(importBtn);
        await tester.pumpAndSettle();

        final pasteBtn = find.byKey(FilmicFilmLabKeys.pasteFilmicRecipeButton);
        expect(pasteBtn, findsOneWidget);
        await tester.ensureVisible(pasteBtn);
        await tester.tap(pasteBtn);
        await tester.pumpAndSettle();
        expect(importedCube, isNotNull);
        expect(importedCube, contains('LUT_3D_SIZE 2'));
        expect(clearedCube, isFalse);

        // Open direct Save Preset inline shelf inside Stocks: single empty field (never repeats stock name).
        final saveRecipeBtn = find.byKey(
          FilmicFilmLabKeys.stocksQuickSavePresetButton,
        );
        await tester.ensureVisible(saveRecipeBtn);
        await tester.tap(saveRecipeBtn);
        await tester.pumpAndSettle();

        expect(find.text('Film Recipe Studio'), findsNothing);
        expect(find.byType(FilmRecipeSaveShelf), findsOneWidget);
        expect(
          tester
              .widget<TextField>(find.byKey(FilmicFilmLabKeys.recipeNameInput))
              .controller
              ?.text,
          isEmpty,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.filmStockCard('chrome-64')),
          findsOneWidget,
        );

        // Close Save Recipe shelf via Cancel button.
        await tester.tap(find.byKey(FilmicFilmLabKeys.cancelSaveRecipeButton));
        await tester.pumpAndSettle();
        expect(find.byType(FilmRecipeSaveShelf), findsNothing);
        expect(find.text('Chrome 64'), findsOneWidget);
      },
    );
  });

  group('Stocks Direct Recipe Save, Share, Import & Saved Rows', () {
    testWidgets(
      'Saves .filmic recipe directly in Stocks, switches stock, restores recipe, shares deep-link, imports link, and deletes saved recipe',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: Consumer(
                  builder: (context, ref, _) {
                    final s = ref.watch(filmicStudioControllerProvider);
                    final c = ref.read(filmicStudioControllerProvider.notifier);
                    return SingleChildScrollView(
                      child: FilmStockCatalogPanel(
                        catalog: s.filmStockCatalog,
                        activeStockId: s.activeStockId,
                        activeRecipeExplanation: s.activeRecipe.explanation,
                        customLutSummary: s.customLutSummary,
                        onSelectStock: c.selectFilmStock,
                        onImportCustomCubeLut: c.saveAndApplyCustomCubeLut,
                      ),
                    );
                  },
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
        // Zero legacy "LIBRARY (2)" or "Film Recipe Studio" text; direct 3-action row rendered.
        expect(find.textContaining('LIBRARY ('), findsNothing);
        expect(find.text('Film Recipe Studio'), findsNothing);
        expect(
          find.byKey(FilmicFilmLabKeys.stocksQuickSavePresetButton),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.stocksQuickImportButton),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.stocksQuickSharePresetButton),
          findsOneWidget,
        );

        // Open Save Preset shelf, enter single-line preset name, and tap Save checkmark.
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.stocksQuickSavePresetButton),
        );
        await tester.pumpAndSettle();

        final titleField = find.byKey(FilmicFilmLabKeys.recipeNameInput);
        await tester.ensureVisible(titleField);
        await tester.enterText(titleField, 'Alpine Golden Sunset');
        await tester.pumpAndSettle();

        final saveBtn = find.byKey(FilmicFilmLabKeys.saveFilmicRecipeButton);
        await tester.ensureVisible(saveBtn);
        await tester.tap(saveBtn);
        await tester.pumpAndSettle();

        // Shelf collapses and saved recipe immediately appears directly inside Stocks above built-in stocks.
        expect(find.byType(FilmRecipeSaveShelf), findsNothing);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .savedFilmicRecipes
              .length,
          equals(3),
        );
        expect(find.text('Alpine Golden Sunset'), findsOneWidget);
        expect(
          find.byKey(
            const Key('load_saved_filmic_alpine-golden-sunset.filmic'),
          ),
          findsOneWidget,
        );
        expect(
          File(
            joinStoragePath(
              locations.recipesDir,
              'alpine-golden-sunset.filmic',
            ),
          ).existsSync(),
          isTrue,
        );

        // Switch to Golden 200 and restore Alpine Golden Sunset with 1 tap.
        container
            .read(filmicStudioControllerProvider.notifier)
            .selectFilmStock(FilmStockId.golden200);
        await tester.pumpAndSettle();

        final loadAlpineBtn = find.byKey(
          const Key('load_saved_filmic_alpine-golden-sunset.filmic'),
        );
        await tester.tap(loadAlpineBtn);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.name,
          equals('Alpine Golden Sunset'),
        );

        // 1-tap Share opens the QR Share Sheet and copies the clickable https:// link.
        var copiedShareLink = '';
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(SystemChannels.platform, (call) async {
              if (call.method == 'Clipboard.setData') {
                final args = call.arguments as Map<Object?, Object?>?;
                copiedShareLink = (args?['text'] as String?) ?? '';
              }
              return null;
            });
        addTearDown(() {
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(SystemChannels.platform, null);
        });
        final shareBtn = find.byKey(
          FilmicFilmLabKeys.stocksQuickSharePresetButton,
        );
        await tester.ensureVisible(shareBtn);
        await tester.tap(shareBtn);
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicQrAndExposureKeys.shareRecipeQrSheet),
          findsOneWidget,
        );
        await tester.tap(
          find.byKey(FilmicQrAndExposureKeys.shareRecipeQrCopyLinkButton),
        );
        await tester.pumpAndSettle();
        expect(
          copiedShareLink,
          startsWith('https://domenukk.github.io/filmic/app/?recipe='),
        );
        expect(
          container.read(filmicStudioControllerProvider).lastExportedDeepLink,
          startsWith('https://domenukk.github.io/filmic/app/?recipe='),
        );
        Navigator.of(
          tester.element(
            find.byKey(FilmicQrAndExposureKeys.shareRecipeQrSheet),
          ),
        ).pop();
        await tester.pumpAndSettle();

        // Expand Import shelf and import a valid deep-link via Apply.
        await tester.tap(find.byKey(FilmicFilmLabKeys.stocksQuickImportButton));
        await tester.pumpAndSettle();
        const bridge = FilmicBridgeService();
        final importRecipe = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .copyWith(
              name: 'Imported Neon Vibe',
              filmStock: FilmStockId.tungsten800T,
            );
        final validImportLink = bridge.encodeDeepLink(importRecipe);
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(SystemChannels.platform, (call) async {
              if (call.method == 'Clipboard.getData') {
                return <String, dynamic>{'text': validImportLink};
              }
              return null;
            });
        addTearDown(() {
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(SystemChannels.platform, null);
        });
        final pasteImportBtn = find.byKey(
          FilmicFilmLabKeys.pasteFilmicRecipeButton,
        );
        await tester.ensureVisible(pasteImportBtn);
        await tester.tap(pasteImportBtn);
        await tester.pumpAndSettle();

        final stateAfterImport = container.read(filmicStudioControllerProvider);
        expect(
          stateAfterImport.activeRecipe.name,
          equals('Imported Neon Vibe'),
        );
        expect(
          stateAfterImport.activeRecipe.filmStock,
          equals(FilmStockId.tungsten800T),
        );

        // Select Alpine Golden Sunset in the unified preset grid, then tap Delete in the thumb dock.
        final selectAlpineTile = find.byKey(
          const Key('load_saved_filmic_alpine-golden-sunset.filmic'),
        );
        await tester.ensureVisible(selectAlpineTile);
        await tester.tap(selectAlpineTile);
        await tester.pumpAndSettle();
        final deleteAlpineBtn = find.byKey(
          const Key('delete_saved_filmic_alpine-golden-sunset.filmic'),
        );
        await tester.ensureVisible(deleteAlpineBtn);
        await tester.tap(deleteAlpineBtn);
        await tester.pumpAndSettle();
        expect(find.text('Alpine Golden Sunset'), findsNothing);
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

        final container = createTestContainer();
        await selectCalibrationBench(container);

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

        // False Color IRE and A/B split moved to Camera Settings; toggle via
        // the controller (the Settings rows are covered by
        // viewfinder_single_panel_and_dismissal_test.dart).
        expect(
          find.byKey(const Key('assist_toggle_false_color')),
          findsNothing,
        );
        expect(find.byKey(const Key('assist_toggle_split')), findsNothing);
        container.read(filmicStudioControllerProvider.notifier)
          ..toggleFalseColor()
          ..toggleSplitCompare();
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .falseColorEnabled,
          isTrue,
        );

        expect(
          container.read(filmicStudioControllerProvider).splitCompareEnabled,
          isTrue,
        );

        // Open manual Vernier dials strip via exposure pill.
        final dialsBtn = find.byKey(const Key('toggle_manual_dials_button'));
        await tester.ensureVisible(dialsBtn);
        await tester.tap(dialsBtn);
        await tester.pumpAndSettle();

        // Select ISO dial tab.
        final isoTab = find.byKey(const Key('dial_tab_isoSensitivity'));
        await tester.ensureVisible(isoTab);
        await tester.pumpAndSettle();
        await tester.tap(isoTab);
        await tester.pumpAndSettle();

        // Step ISO up.
        final initialIso = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .iso;
        final stepPlusBtn = find.byKey(const Key('dial_step_up_button'));
        await tester.ensureVisible(stepPlusBtn);
        await tester.tap(stepPlusBtn);
        await tester.pumpAndSettle();

        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.iso,
          greaterThan(initialIso),
        );

        // Step Shutter dial.
        final initialShutter = container
            .read(filmicStudioControllerProvider)
            .shutterSpeedS;
        final shutterTab = find.byKey(const Key('dial_tab_shutterSpeed'));
        await tester.ensureVisible(shutterTab);
        await tester.pumpAndSettle();
        await tester.tap(shutterTab);
        await tester.pumpAndSettle();
        await tester.tap(stepPlusBtn);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).shutterSpeedS,
          isNot(equals(initialShutter)),
        );

        // Step EV dial (Kodachrome64 starts at -0.33 EV; 2 steps reach +0.33 EV > 0.0).
        final evTab = find.byKey(const Key('dial_tab_exposureComp'));
        await tester.ensureVisible(evTab);
        await tester.pumpAndSettle();
        await tester.tap(evTab);
        await tester.pumpAndSettle();
        await tester.tap(stepPlusBtn);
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

        // Step White Balance dial (in smartAwb mode, adjusts awbShiftKelvin -> effectiveTemperatureK).
        final initialWb = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .effectiveTemperatureK;
        final wbTab = find.byKey(const Key('dial_tab_whiteBalanceK'));
        await tester.ensureVisible(wbTab);
        await tester.pumpAndSettle();
        await tester.tap(wbTab);
        await tester.pumpAndSettle();
        await tester.tap(stepPlusBtn);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .effectiveTemperatureK,
          greaterThan(initialWb),
        );

        // Step Focus Distance dial.
        final initialFocus = container
            .read(filmicStudioControllerProvider)
            .focusDistanceM;
        final focusTab = find.byKey(const Key('dial_tab_focusDistance'));
        await tester.ensureVisible(focusTab);
        await tester.pumpAndSettle();
        await tester.tap(focusTab);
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
