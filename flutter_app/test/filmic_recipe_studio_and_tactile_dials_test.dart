import 'package:filmic/main.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_workspace.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/film_stock_carousel.dart';
import 'package:filmic/src/features/settings/diagnostics_workspace.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_filter_strips.dart';
import 'package:filmic/src/services/native_share_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Recipe Customization From Any Tab & Vector Header Icons', () {
    testWidgets(
      'FilmLab title tap jumps to Stocks & toggles Save Recipe shelf, and Darkroom More -> Save as Recipe saves photo look with toast',
      (tester) async {
        tester.view.physicalSize = const Size(360, 640);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: FilmLabWorkspace())),
          ),
        );
        await tester.pumpAndSettle();

        // Clean header (zero mystery Recipe Studio canister) and crisp 4-action Stocks bar.
        expect(find.byType(BackChevronVectorIcon), findsOneWidget);
        expect(find.text('Film Recipe Studio'), findsNothing);
        expect(
          find.byKey(FilmicFilmLabKeys.stocksQuickSavePresetButton),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.stocksQuickSharePresetButton),
          findsOneWidget,
        );
        expect(
          find.byKey(FilmicFilmLabKeys.stocksQuickImportButton),
          findsOneWidget,
        );

        // Switch to Tone tab and customize contrast & saturation.
        controller.selectFilmLabSection(FilmLabSection.toneCurves);
        await tester.pumpAndSettle();
        final currentRecipe = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        controller.updateRecipe(
          currentRecipe.copyWith(contrast: 1.25, saturation: 1.15),
        );
        await tester.pumpAndSettle();

        // Tapping recipe title from Tone tab jumps cleanly to single-row Stocks;
        // Save Preset button opens the inline Save Preset shelf directly.
        await tester.tap(find.byKey(FilmicFilmLabKeys.filmLabTitle));
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeFilmLabSection,
          equals(FilmLabSection.filmStocks),
        );
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.stocksQuickSavePresetButton),
        );
        await tester.pumpAndSettle();
        expect(find.byType(FilmRecipeSaveShelf), findsOneWidget);

        final cancelY = tester
            .getTopLeft(find.byKey(FilmicFilmLabKeys.cancelSaveRecipeButton))
            .dy;
        final saveY = tester
            .getTopLeft(find.byKey(FilmicFilmLabKeys.saveFilmicRecipeButton))
            .dy;
        expect(cancelY, closeTo(saveY, 2.0));

        // Capture a graded photo and save its look via Darkroom More -> Save as Recipe!
        await tester.runAsync(() => controller.triggerShutterCapture());
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(home: Scaffold(body: DarkroomWorkspace())),
          ),
        );
        await tester.pumpAndSettle();
        expect(find.byType(BackChevronVectorIcon), findsOneWidget);
        expect(find.byType(FilmRollCanisterVectorIcon), findsNothing);
        expect(find.byType(ExifInfoVectorIcon), findsOneWidget);

        await tester.tap(find.byKey(FilmicDarkroomKeys.darkroomMoreButton));
        await tester.pumpAndSettle();
        // Verify duplicate Import is omitted when filmstrip is shown, and Save as Recipe is right next to Copy Look.
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomMoreImportPhotoButton),
          findsNothing,
        );
        expect(
          find.byKey(FilmicDarkroomKeys.darkroomMoreCopyLookButton),
          findsOneWidget,
        );
        final saveAsRecipeItem = find.byKey(
          FilmicDarkroomKeys.darkroomMoreSaveAsRecipeButton,
        );
        expect(saveAsRecipeItem, findsOneWidget);
        await tester.ensureVisible(saveAsRecipeItem);
        await tester.tap(saveAsRecipeItem);
        await tester.pumpAndSettle();

        // Borderless Save Preset dialog opens cleanly; enter name & submit!
        expect(find.byKey(FilmicFilmLabKeys.saveRecipeDialog), findsOneWidget);
        await tester.enterText(
          find.byKey(FilmicFilmLabKeys.recipeNameInput),
          'Darkroom Saved Gold',
        );
        await tester.tap(find.byKey(FilmicFilmLabKeys.saveFilmicRecipeButton));
        await tester.pumpAndSettle();

        // Confirmation toast appears and saved preset persists to library with exact graded contrast/saturation!
        expect(
          find.textContaining('Saved preset "Darkroom Saved Gold"'),
          findsOneWidget,
        );
        final savedFromDarkroom = container
            .read(filmicStudioControllerProvider)
            .savedFilmicRecipes
            .where((e) => e.recipe.name == 'Darkroom Saved Gold')
            .single;
        expect(savedFromDarkroom.recipe.contrast, closeTo(1.25, 1e-4));
        expect(savedFromDarkroom.recipe.saturation, closeTo(1.15, 1e-4));

        await tester.runAsync(
          () => controller.loadFilmRoll(capacity: FilmRollCapacity.exp24),
        );
        await tester.pumpAndSettle();
        expect(find.byType(FilmRollCanisterVectorIcon), findsOneWidget);

        // Verify Settings header renders BackChevronVectorIcon.
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const MaterialApp(
              home: Scaffold(body: DiagnosticsWorkspace()),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(find.byType(BackChevronVectorIcon), findsOneWidget);
      },
    );

    testWidgets(
      'E2E: Box-free TactileDialRow hand-sliding triggers VernierScaleOverlayBar over preview, live-grades photos in FilmLab, and switches to Icon+Text on Desktop/Tablet',
      (tester) async {
        tester.view.physicalSize = const Size(390, 844);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        // 1. Verify SVG-first path specs parse cleanly to non-empty Paths.
        final parsedCameraPath = FilmicSvgPathSpecs.parseToScaledPath(
          FilmicSvgPathSpecs.importPhotoFramePath,
          const Size(24, 24),
        );
        expect(parsedCameraPath.getBounds().width, greaterThan(10.0));

        // 2. Capture a photo and open it from Darkroom into FilmLab photo-grading mode.
        await tester.runAsync(() => controller.triggerShutterCapture());
        expect(
          container.read(filmicStudioControllerProvider).capturedRoll,
          isNotEmpty,
        );

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();
        expect(
          find.byKey(const Key('darkroom_open_in_film_lab_button')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('darkroom_quick_import_photo_button')),
          findsNothing,
        );

        await tester.tap(
          find.byKey(const Key('darkroom_open_in_film_lab_button')),
        );
        await tester.pumpAndSettle();

        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.filmLab),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .filmLabGradesSelectedPhoto,
          isTrue,
        );
        expect(
          find.byKey(const Key('film_lab_photo_grading_canvas')),
          findsOneWidget,
        );

        // 3. Switch to Grain tab and verify zero boxy +/- buttons exist.
        controller.selectFilmLabSection(FilmLabSection.grainAndOptics);
        await tester.pumpAndSettle();
        expect(find.byType(TactileDialRow), findsWidgets);
        expect(find.text('−'), findsNothing);

        // 4. Slide the Grain Amount dial by hand and verify the active Vernier scrub overlay appears over the image.
        final firstDial = find.byType(TactileDialRow).first;
        final initialGrain = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .grainAmount;
        final gesture = await tester.startGesture(tester.getCenter(firstDial));
        await tester.pump();
        await gesture.moveBy(const Offset(60.0, 0.0));
        await tester.pump();

        expect(activeDialScrubNotifier.value, isNotNull);
        expect(
          find.byKey(const Key('film_lab_active_scrub_overlay')),
          findsOneWidget,
        );
        expect(find.byType(VernierScaleOverlayBar), findsOneWidget);

        await gesture.up();
        await tester.pumpAndSettle();
        expect(activeDialScrubNotifier.value, isNull);
        expect(
          find.byKey(const Key('film_lab_active_scrub_overlay')),
          findsNothing,
        );

        final updatedGrain = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .grainAmount;
        expect(updatedGrain, isNot(equals(initialGrain)));
        expect(
          container
              .read(filmicStudioControllerProvider)
              .selectedCapture!
              .recipeSnapshot
              .grainAmount,
          closeTo(updatedGrain, 1e-4),
        );

        // 5. Switch to Desktop / Tablet viewport (1024x768): docked FilmLabWorkspace
        // keeps compact icon-only circles inside its 380dp right sidebar (avoiding
        // clipped labels) alongside Done, while full-width >=840dp bars (Darkroom)
        // switch to adaptive Icon + Text labels.
        tester.view.physicalSize = const Size(1024, 768);
        await tester.pumpAndSettle();
        expect(
          find.byKey(const Key('film_lab_tablet_split_layout')),
          findsOneWidget,
        );
        expect(find.byKey(FilmicFilmLabKeys.filmLabUndoButton), findsOneWidget);
        expect(find.byKey(FilmicFilmLabKeys.filmLabRedoButton), findsOneWidget);
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabSaveNewRenderButton),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('film_lab_toggle_split_button')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('film_lab_photo_revert_button')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('film_lab_photo_done_button')),
          findsOneWidget,
        );
        expect(find.text('Done'), findsNothing);

        await tester.tap(find.byKey(const Key('film_lab_photo_done_button')));
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.darkroom),
        );
        // Darkroom toolbar stays 100% icon-only across all viewports (including 1024x768).
        expect(find.text('Edit'), findsNothing);
        expect(find.text('Share'), findsNothing);
        expect(find.text('More'), findsNothing);
        expect(
          find.byKey(const Key('darkroom_open_in_film_lab_button')),
          findsOneWidget,
        );
        expect(find.byKey(const Key('darkroom_share_button')), findsOneWidget);
        expect(find.byKey(const Key('darkroom_more_button')), findsOneWidget);

        await tester.tap(
          find.byKey(const Key('darkroom_open_in_film_lab_button')),
        );
        await tester.pumpAndSettle();

        // 6. Export a photo to disk, then import it back into FilmLab for standalone image grading.
        final exportedBundle = await tester.runAsync(
          () => controller.exportSelectedCaptureBundle(),
        );
        expect(exportedBundle, isNotNull);
        controller.setFilmLabGradesSelectedPhoto(false);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .filmLabGradesSelectedPhoto,
          isFalse,
        );

        final importedOk = await tester.runAsync(
          () async => controller.importExternalPhotoIntoFilmLab(
            exportedBundle!.jpgPath,
          ),
        );
        expect(importedOk, isTrue);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .filmLabGradesSelectedPhoto,
          isTrue,
        );
        expect(
          find.byKey(const Key('film_lab_photo_grading_canvas')),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'Empty roll surfaces 1-tap external photo import actions in Darkroom and Film Lab, and hides Undo/Redo/History until an edit is made',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        final container = createTestContainer();
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        // 1. Open Darkroom with an empty roll: the empty-roll center plate import button
        //    and More -> Import Photo / RAW are immediately reachable without bottom-bar duplication.
        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();
        expect(
          find.byKey(const Key('empty_roll_import_photo_button')),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('darkroom_quick_import_photo_button')),
          findsNothing,
        );
        await tester.tap(find.byKey(const Key('darkroom_more_button')));
        await tester.pumpAndSettle();
        expect(
          find.byKey(const Key('darkroom_more_import_photo_button')),
          findsOneWidget,
        );

        // 2. Open Film Lab before any edits: Undo, Redo, and History are hidden
        //    to keep the header bar clean, and appear once an edit is made.
        controller.selectWorkspace(WorkspaceTab.filmLab);
        await tester.pumpAndSettle();
        expect(find.byKey(const Key('film_lab_undo_button')), findsNothing);
        expect(find.byKey(const Key('film_lab_redo_button')), findsNothing);
        expect(find.byKey(const Key('film_lab_history_button')), findsNothing);
        expect(find.byKey(FilmicFilmLabKeys.resetRecipeButton), findsNothing);

        controller.selectFilmStock(FilmStockId.tungsten800T);
        await tester.pumpAndSettle();
        expect(find.byKey(const Key('film_lab_undo_button')), findsOneWidget);
        expect(find.byKey(const Key('film_lab_redo_button')), findsOneWidget);
        // Separate History icon stays hidden until opened via Undo long-press.
        expect(find.byKey(const Key('film_lab_history_button')), findsNothing);
        await tester.longPress(find.byKey(FilmicFilmLabKeys.filmLabUndoButton));
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabHistoryButton),
          findsOneWidget,
        );
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.closeFilmLabHistoryButton),
        );
        await tester.pumpAndSettle();
        expect(
          find.byKey(FilmicFilmLabKeys.filmLabHistoryButton),
          findsNothing,
        );

        // 3. Verify NativeShareService channel contract for shareSelectedCapture and shareActiveRecipe.
        final recordedShareCalls = <MethodCall>[];
        const shareChannel = MethodChannel(AppConstants.cameraMethodChannel);
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(shareChannel, (call) async {
              recordedShareCalls.add(call);
              return true;
            });
        NativeShareService.debugForceEnableChannel = true;
        addTearDown(() {
          NativeShareService.debugForceEnableChannel = false;
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(shareChannel, null);
        });

        await selectCalibrationBench(container);
        await tester.runAsync(() => controller.triggerShutterCapture());
        final sharedPhotoOk = await tester.runAsync(
          () => controller.shareSelectedCapture(),
        );
        expect(sharedPhotoOk, isTrue);
        expect(recordedShareCalls, hasLength(1));
        expect(recordedShareCalls.first.method, AppConstants.methodShareFiles);
        final sharedPaths =
            (recordedShareCalls.first.arguments
                    as Map<Object?, Object?>)[AppConstants.argSharePaths]!
                as List<Object?>;
        expect(sharedPaths, hasLength(1));
        expect(sharedPaths.single.toString(), endsWith('.jpg'));

        final sharedRecipeOk = await tester.runAsync(
          () => controller.shareActiveRecipe(),
        );
        expect(sharedRecipeOk, isTrue);
        expect(recordedShareCalls, hasLength(2));
        expect(recordedShareCalls.last.method, AppConstants.methodShareText);
      },
    );

    testWidgets(
      'Film Sim E2E flow: animated SVG vector icons, Film Sim extraction, 1-tap Library Share, and Clipboard Paste import',
      (tester) async {
        tester.view.physicalSize = const Size(430, 932);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        String clipboardStore = '';
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(SystemChannels.platform, (call) async {
              if (call.method == 'Clipboard.setData') {
                final args = call.arguments as Map<Object?, Object?>;
                clipboardStore = (args['text'] as String?) ?? '';
                return null;
              }
              if (call.method == 'Clipboard.getData') {
                return <String, Object?>{'text': clipboardStore};
              }
              return null;
            });
        addTearDown(() {
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
              .setMockMethodCallHandler(SystemChannels.platform, null);
        });

        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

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

        // 1. Verify borderless Stocks exposes distinct PresetBookmark, Import tray, Share, and footer CubeLut icons.
        expect(find.byType(PresetBookmarkVectorIcon), findsOneWidget);
        expect(find.byType(RecipeSaveVectorIcon), findsOneWidget);
        expect(find.byType(ExportShareVectorIcon), findsOneWidget);
        expect(find.byType(CubeLut3dVectorIcon), findsOneWidget);

        // 2. Customize exposure, contrast, and grain, then save directly via Save Recipe shelf!
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(
                exposureCompensation: 1.35,
                contrast: 1.32,
                grainAmount: 0.44,
              ),
        );
        await tester.pumpAndSettle();

        await tester.tap(
          find.byKey(FilmicFilmLabKeys.stocksQuickSavePresetButton),
        );
        await tester.pumpAndSettle();
        await tester.enterText(
          find.byKey(FilmicFilmLabKeys.recipeNameInput),
          'Nordic Silver Sim',
        );
        await tester.pump();
        final saveBtn = find.byKey(FilmicFilmLabKeys.saveFilmicRecipeButton);
        await tester.ensureVisible(saveBtn);
        await tester.tap(saveBtn);
        await tester.pumpAndSettle();

        final savedState = container.read(filmicStudioControllerProvider);
        expect(savedState.activeRecipe.name, equals('Nordic Silver Sim'));
        expect(savedState.activeRecipe.defaultExposureEv, closeTo(1.35, 1e-4));
        expect(
          savedState.activeRecipe.exposureCompensation,
          closeTo(1.35, 1e-4),
        );
        expect(savedState.activeRecipe.contrast, closeTo(1.32, 1e-4));
        expect(savedState.activeRecipe.grainAmount, closeTo(0.44, 1e-4));

        // 3. Verify saved preset appears in the unified grid and tap 1-tap Share in the thumb dock.
        expect(
          find.byKey(const Key('load_saved_filmic_nordic-silver-sim.filmic')),
          findsOneWidget,
        );
        final shareSavedBtn = find.byKey(
          FilmicFilmLabKeys.stocksQuickSharePresetButton,
        );
        expect(shareSavedBtn, findsOneWidget);
        await tester.ensureVisible(shareSavedBtn);
        await tester.tap(shareSavedBtn);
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
          clipboardStore,
          startsWith('https://domenukk.github.io/filmic/app/?recipe='),
        );
        Navigator.of(
          tester.element(
            find.byKey(FilmicQrAndExposureKeys.shareRecipeQrSheet),
          ),
        ).pop();
        await tester.pumpAndSettle();

        // 4. Switch to a different stock, open Import shelf, and tap Paste to import in 1 tap.
        final initialStockId = container
            .read(filmicStudioControllerProvider)
            .activeStockId;
        controller.selectFilmStock(FilmStockId.golden200);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.name,
          isNot(equals('Nordic Silver Sim')),
        );
        expect(
          container.read(filmicStudioControllerProvider).activeStockId,
          equals(FilmStockId.golden200),
        );

        await tester.tap(find.byKey(FilmicFilmLabKeys.stocksQuickImportButton));
        await tester.pumpAndSettle();
        expect(find.byType(ClipboardPasteVectorIcon), findsOneWidget);
        expect(find.byType(FileOpenVectorIcon), findsOneWidget);
        expect(find.byType(PhotoXmpExtractVectorIcon), findsOneWidget);

        final pasteBtn = find.byKey(FilmicFilmLabKeys.pasteFilmicRecipeButton);
        await tester.ensureVisible(pasteBtn);
        await tester.tap(pasteBtn);
        await tester.pumpAndSettle();

        final pastedState = container.read(filmicStudioControllerProvider);
        expect(pastedState.activeRecipe.name, equals('Nordic Silver Sim'));
        expect(pastedState.activeRecipe.contrast, closeTo(1.32, 1e-4));
        expect(pastedState.activeStockId, equals(initialStockId));

        // 4b. Saving a renamed recipe and tapping 1-tap Share exports the new name into the filmic:// payload.
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.stocksQuickSavePresetButton),
        );
        await tester.pumpAndSettle();
        await tester.enterText(
          find.byKey(FilmicFilmLabKeys.recipeNameInput),
          'Unfocused Share Look',
        );
        await tester.pump();
        await tester.tap(find.byKey(FilmicFilmLabKeys.saveFilmicRecipeButton));
        await tester.pumpAndSettle();

        await tester.tap(
          find.byKey(FilmicFilmLabKeys.stocksQuickSharePresetButton),
        );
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
          container.read(filmicStudioControllerProvider).activeRecipe.name,
          equals('Unfocused Share Look'),
        );
        expect(
          clipboardStore,
          startsWith('https://domenukk.github.io/filmic/app/?recipe='),
        );
        expect(
          const FilmicBridgeService().decodeDeepLink(clipboardStore).name,
          equals('Unfocused Share Look'),
        );
        Navigator.of(
          tester.element(
            find.byKey(FilmicQrAndExposureKeys.shareRecipeQrSheet),
          ),
        ).pop();
        await tester.pumpAndSettle();

        // 4c. Re-open Import shelf and apply a saved .filmic file path via 1-tap Paste without error.
        await tester.tap(find.byKey(FilmicFilmLabKeys.stocksQuickImportButton));
        await tester.pumpAndSettle();
        final savedEntry = container
            .read(filmicStudioControllerProvider)
            .savedFilmicRecipes
            .firstWhere(
              (entry) => entry.fileName == 'nordic-silver-sim.filmic',
            );
        await Clipboard.setData(ClipboardData(text: savedEntry.filePath));
        final loadBtn = find.byKey(FilmicFilmLabKeys.pasteFilmicRecipeButton);
        await tester.ensureVisible(loadBtn);
        await tester.tap(loadBtn);
        await tester.pumpAndSettle();
        final loadedFromPathState = container.read(
          filmicStudioControllerProvider,
        );
        expect(
          loadedFromPathState.captureStatus,
          isA<CaptureStatusSucceeded>(),
        );
        expect(
          loadedFromPathState.activeRecipe.name,
          equals('Nordic Silver Sim'),
        );

        // 6. Verify QuickFilmStockStrip omits redundant recipe share button and prose tooltips,
        // while shareActiveRecipe copies deep-link cleanly.
        clipboardStore = '';
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: MaterialApp(
              home: Scaffold(
                body: QuickFilmStockStrip(
                  catalog: pastedState.filmStockCatalog,
                  activeStockId: pastedState.activeStockId,
                  savedFilmicRecipes: pastedState.savedFilmicRecipes,
                  activeRecipeName: pastedState.activeRecipe.name,
                  onSelectStock: controller.selectFilmStock,
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        expect(
          find.byKey(const Key('viewfinder_quick_recipe_share_button')),
          findsNothing,
        );
        expect(find.byType(Tooltip), findsNothing);
        final copiedLink = await controller
            .copyActiveRecipeDeepLinkToClipboard();
        expect(copiedLink, startsWith('filmic://recipe?json='));
        expect(clipboardStore, startsWith('filmic://recipe?json='));
      },
    );
  });
}
