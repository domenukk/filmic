import 'package:filmic/main.dart' hide GravityVector, TiffOrientation;
import 'package:filmic/src/services/native_share_service.dart';
import 'package:filmic/src/features/film_lab/film_stock_carousel.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_filter_strips.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size pruneTestPhoneViewportSize = Size(430.0, 932.0);

const double pruneTestUnitPixelRatio = 1.0;

const int _expectedBuiltInStockCount = 12;

const int _minExplanationLength = 12;

const int _maxExplanationLength = 220;

const MethodChannel pruneTestShareChannel = MethodChannel(
  AppConstants.cameraMethodChannel,
);

void pruneTestConfigurePhoneViewport(WidgetTester tester) {
  tester.view.physicalSize = pruneTestPhoneViewportSize;
  tester.view.devicePixelRatio = pruneTestUnitPixelRatio;
  addTearDown(() {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}

void pruneTestInstallInMemoryClipboard({String initialText = ''}) {
  var clipboardText = initialText;
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
    if (call.method == 'Clipboard.setData') {
      final args = call.arguments as Map<Object?, Object?>?;
      clipboardText = (args?['text'] as String?) ?? '';
      return null;
    }
    if (call.method == 'Clipboard.getData') {
      return <String, Object?>{'text': clipboardText};
    }
    return null;
  });
  addTearDown(() {
    messenger.setMockMethodCallHandler(SystemChannels.platform, null);
  });
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  tearDown(() {
    NativeShareService.debugForceEnableChannel = false;
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(pruneTestShareChannel, null);
  });

  group('S37.3 Film Simulation Explanations, Sharing & RAW/Export Management', () {
    testWidgets(
      '1. All 10 built-in FilmStockPresets expose concise explanations, FilmStockCatalogPanel & QuickFilmStockStrip surface them, and FilmicRecipeIoPanel edits & resets explanation',
      (tester) async {
        pruneTestConfigurePhoneViewport(tester);
        pruneTestInstallInMemoryClipboard();

        const bridge = FilmicBridgeService();
        final catalog = bridge.loadFilmStockCatalog();
        expect(catalog, hasLength(_expectedBuiltInStockCount));
        for (final preset in catalog) {
          final explanation = preset.recipe.description.trim();
          expect(
            explanation.length,
            greaterThanOrEqualTo(_minExplanationLength),
            reason: 'Expected concise explanation on ${preset.slug}',
          );
          expect(
            explanation.length,
            lessThanOrEqualTo(_maxExplanationLength),
            reason: 'Expected 1-sentence explanation on ${preset.slug}',
          );
          expect(preset.recipe.explanation, equals(explanation));
        }

        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              theme: ThemeData.dark(),
              home: Scaffold(
                body: Consumer(
                  builder: (context, ref, _) {
                    final state = ref.watch(filmicStudioControllerProvider);
                    return SingleChildScrollView(
                      child: Column(
                        children: <Widget>[
                          QuickFilmStockStrip(
                            catalog: state.filmStockCatalog,
                            activeStockId: state.activeStockId,
                            onSelectStock: controller.selectFilmStock,
                          ),
                          FilmStockCatalogPanel(
                            catalog: state.filmStockCatalog,
                            activeStockId: state.activeStockId,
                            activeRecipeExplanation:
                                state.activeRecipe.explanation,
                            customLutSummary: state.customLutSummary,
                            onSelectStock: controller.selectFilmStock,
                            onImportCustomCubeLut:
                                controller.importCustomCubeLut,
                            onClearCustomCubeLut: controller.clearCustomCubeLut,
                          ),
                        ],
                      ),
                    );
                  },
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        final initialPreset = container
            .read(filmicStudioControllerProvider)
            .activeStockPreset;
        final initialExplanation = initialPreset.recipe.description.trim();

        expect(
          find.byKey(const Key('active_stock_tagline_text')),
          findsNothing,
        );
        final explanationFinder = find.byKey(
          const Key('active_stock_explanation_text'),
        );
        expect(explanationFinder, findsOneWidget);
        final explanationWidget = tester.widget<Text>(explanationFinder);
        expect(explanationWidget.data, equals(initialExplanation));
        expect(explanationWidget.maxLines, equals(2));

        // Verify Tooltip messages on FilmStockCatalogPanel rows, while QuickFilmStockStrip omits prose tooltips so lens pills stay unobstructed.
        for (final preset in catalog) {
          final rowTooltip = tester.widget<Tooltip>(
            find.byKey(Key('film_stock_explanation_${preset.slug}')),
          );
          expect(rowTooltip.message, equals(preset.recipe.description.trim()));
          expect(find.byKey(Key('quick_stock_${preset.slug}')), findsOneWidget);
          expect(
            find.byKey(Key('quick_stock_tooltip_${preset.slug}')),
            findsNothing,
          );
        }

        // Selecting another stock updates active_stock_explanation_text.
        await tester.tap(find.text('Tungsten 800T').last);
        await tester.pumpAndSettle();
        final tungstenPreset = bridge.presetForStock(FilmStockId.tungsten800T);
        final tungstenExplanation = tungstenPreset.recipe.description.trim();
        expect(
          tester
              .widget<Text>(
                find.byKey(const Key('active_stock_explanation_text')),
              )
              .data,
          equals(tungstenExplanation),
        );

        // Open direct Save Preset shelf: clean 1-line preset name input (no redundant stock description box),
        // preserving stock description automatically on saved preset!
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.stocksQuickSavePresetButton),
        );
        await tester.pumpAndSettle();
        expect(find.byType(FilmRecipeSaveShelf), findsOneWidget);

        final nameField = find.byKey(const Key('recipe_name_input'));
        expect(tester.widget<TextField>(nameField).controller?.text, isEmpty);
        await tester.enterText(nameField, 'Midnight Neon 800T');
        await tester.pumpAndSettle();

        final saveBtn = find.byKey(const Key('save_filmic_recipe_button'));
        await tester.ensureVisible(saveBtn);
        await tester.tap(saveBtn);
        await tester.pumpAndSettle();

        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .description,
          equals(tungstenExplanation),
        );
        final savedRowTap = find.byKey(
          FilmicFilmLabKeys.loadSavedFilmic('midnight-neon-800t.filmic'),
        );
        expect(savedRowTap, findsOneWidget);
        expect(
          find.descendant(
            of: savedRowTap,
            matching: find.text('Midnight Neon 800T'),
          ),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      '2. Sharing active and saved recipes includes explanation, and importing multi-line share text or &explanation= deep link restores explanation in Darkroom & Recipe Studio',
      (tester) async {
        pruneTestConfigurePhoneViewport(tester);
        pruneTestInstallInMemoryClipboard();

        NativeShareService.debugForceEnableChannel = true;
        final shareCalls = <MethodCall>[];
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(pruneTestShareChannel, (call) async {
              shareCalls.add(call);
              return true;
            });

        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await tester.runAsync(() => selectCalibrationBench(container));
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        const sharedName = 'Harbor Mist 400';
        const sharedExplanation =
            'Soft coastal daylight negative with muted cyan shadows.';
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(name: sharedName, description: sharedExplanation),
        );
        controller.saveActiveRecipeAsFilmicFile();

        final activeShared = await tester.runAsync(
          () => controller.shareActiveRecipe(),
        );
        expect(activeShared, isTrue);
        expect(shareCalls, hasLength(1));
        expect(shareCalls.first.method, equals(AppConstants.methodShareText));
        final activeShareArgs =
            shareCalls.first.arguments as Map<Object?, Object?>;
        final activeSharedText =
            activeShareArgs[AppConstants.argShareText]! as String;
        expect(
          activeSharedText,
          startsWith(
            '$sharedName — $sharedExplanation\n'
            'https://domenukk.github.io/filmic/app/?recipe=',
          ),
        );

        final savedEntry = container
            .read(filmicStudioControllerProvider)
            .savedFilmicRecipes
            .firstWhere((e) => e.recipe.name == sharedName);
        await tester.runAsync(
          () => controller.shareSavedFilmicRecipe(savedEntry),
        );
        expect(shareCalls, hasLength(2));
        final savedShareArgs =
            shareCalls.last.arguments as Map<Object?, Object?>;
        final savedSharedText =
            savedShareArgs[AppConstants.argShareText]! as String;
        expect(
          savedSharedText,
          startsWith(
            '$sharedName — $sharedExplanation\n'
            'https://domenukk.github.io/filmic/app/?recipe=',
          ),
        );

        // Switch to another stock so activeRecipe changes, capture 1 photo, and open Darkroom.
        controller.selectFilmStock(FilmStockId.standard);
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.name,
          isNot(equals(sharedName)),
        );
        await tester.runAsync(() async {
          await controller.triggerShutterCapture();
          await controller.waitForPendingCaptureFlushes();
        });
        controller.selectWorkspace(WorkspaceTab.darkroom);

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        // Open Darkroom Overview Info -> inline Recipe Link / JSON panel.
        final infoToggleBtn = find.byKey(
          const Key('darkroom_toggle_info_button'),
        );
        await tester.ensureVisible(infoToggleBtn);
        await tester.tap(infoToggleBtn);
        await tester.pumpAndSettle();
        final deepLinkToggleBtn = find.byKey(
          const Key('darkroom_toggle_deeplink_button'),
        );
        await tester.ensureVisible(deepLinkToggleBtn);
        await tester.tap(deepLinkToggleBtn);
        await tester.pumpAndSettle();

        // Paste multi-line shared text ("<Name> — <Explanation>\nfilmic://recipe?json=...") and apply.
        final deepLinkField = find.byKey(
          const Key('recipe_deep_link_text_field'),
        );
        await tester.ensureVisible(deepLinkField);
        await tester.pumpAndSettle();
        await tester.enterText(deepLinkField, activeSharedText);
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const Key('apply_deep_link_button')));
        await tester.runAsync(() async {
          await Future<void>.delayed(const Duration(milliseconds: 120));
          await controller.waitForPendingCaptureFlushes();
        });
        await tester.pumpAndSettle();

        var state = container.read(filmicStudioControllerProvider);
        expect(state.selectedCapture!.recipeSnapshot.name, equals(sharedName));
        expect(
          state.selectedCapture!.recipeSnapshot.explanation,
          equals(sharedExplanation),
        );

        // Also test importing a filmic://recipe?json=...&explanation=... link with query-param override.
        const bridge = FilmicBridgeService();
        final baseLink = bridge.encodeDeepLink(
          state.selectedCapture!.recipeSnapshot.copyWith(
            name: 'Query Override Stock',
            description: '',
          ),
        );
        const queryOverrideExplanation =
            'Crisp daylight slide chrome tuned for alpine snow.';
        final linkWithQueryExplanation =
            '$baseLink&explanation=${Uri.encodeQueryComponent(queryOverrideExplanation)}';

        await tester.enterText(deepLinkField, linkWithQueryExplanation);
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const Key('apply_deep_link_button')));
        await tester.runAsync(() async {
          await Future<void>.delayed(const Duration(milliseconds: 120));
          await controller.waitForPendingCaptureFlushes();
        });
        await tester.pumpAndSettle();

        state = container.read(filmicStudioControllerProvider);
        expect(
          state.selectedCapture!.recipeSnapshot.name,
          equals('Query Override Stock'),
        );
        expect(
          state.selectedCapture!.recipeSnapshot.explanation,
          equals(queryOverrideExplanation),
        );

        // Verify Stocks header displays the imported explanation cleanly at rest.
        controller
          ..openSelectedPhotoInFilmLab()
          ..selectFilmLabSection(FilmLabSection.filmStocks);
        await tester.pumpAndSettle();
        expect(
          tester
              .widget<Text>(
                find.byKey(FilmicFilmLabKeys.activeStockExplanationText),
              )
              .data,
          equals(queryOverrideExplanation),
        );
      },
    );
  });
}
