import 'package:filmic/src/app.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

Future<ProviderContainer> _containerWithOnePhoto(WidgetTester tester) async {
  late final ProviderContainer container;
  await tester.runAsync(() async {
    container = createTestContainer();
    await selectCalibrationBench(container);
    await container
        .read(filmicStudioControllerProvider.notifier)
        .triggerShutterCapture();
  });
  container
      .read(filmicStudioControllerProvider.notifier)
      .selectCapturedFrame(0);
  return container;
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Darkroom photo edit session', () {
    testWidgets(
      'editing a photo loads its own look, edits the photo, and restores '
      'the camera look when leaving',
      _testEditingPhotoLoadsAndRestoresCameraLook,
    );

    testWidgets(
      'Revert restores the photo look from before editing',
      _testRevertRestoresPhotoLook,
    );

    testWidgets(
      'switching workspace always leaves photo-edit mode',
      _testSwitchingWorkspaceLeavesPhotoEditMode,
    );

    testWidgets(
      'Film Sim <-> RAW Editor flow: switching stocks in RAW editor preserves '
      'per-shot RAW development, and saving as Film Sim strips per-shot RAW adjustments',
      _testFilmSimRawEditorFlow,
    );

    testWidgets(
      'Multi-device viewport matrix (360x640 phone, 390x844, 430x932, 844x390 landscape, '
      '673x841 foldable, 800x1280 tablet, 1440x900 desktop) renders all workspaces, '
      'Recipe Studio Film Sim button, and History panel with zero overflows',
      _testMultiDeviceViewportMatrix,
    );
  });
}

Future<void> _testEditingPhotoLoadsAndRestoresCameraLook(
  WidgetTester tester,
) async {
  final container = await _containerWithOnePhoto(tester);
  final controller = container.read(filmicStudioControllerProvider.notifier);
  FilmicStudioState read() => container.read(filmicStudioControllerProvider);

  final photoStock = read().selectedCapture!.stockPreset.id;
  final cameraStock = photoStock == FilmStockId.tungsten800T
      ? FilmStockId.classicBw
      : FilmStockId.tungsten800T;
  controller.selectFilmStock(cameraStock);
  final cameraContrast = read().activeRecipe.contrast;

  controller.openSelectedPhotoInFilmLab();
  expect(read().filmLabGradesSelectedPhoto, isTrue);
  expect(read().activeWorkspace, WorkspaceTab.filmLab);
  expect(
    read().activeStockId,
    photoStock,
    reason: 'editor must show the photo look, not the camera look',
  );

  await tester.runAsync(() async {
    controller.updateRecipe(
      read().activeRecipe.copyWith(contrast: cameraContrast + 0.4),
    );
    await Future<void>.delayed(const Duration(milliseconds: 50));
  });
  expect(
    read().selectedCapture!.recipeSnapshot.contrast,
    closeTo(cameraContrast + 0.4, 1e-3),
    reason: 'slider changes must be reflected on the edited photo',
  );

  await tester.runAsync(() async {
    controller.finishPhotoEdit(keepChanges: true);
    await Future<void>.delayed(const Duration(milliseconds: 50));
  });
  expect(read().filmLabGradesSelectedPhoto, isFalse);
  expect(read().activeWorkspace, WorkspaceTab.darkroom);
  expect(
    read().activeStockId,
    cameraStock,
    reason: 'camera look is restored after editing a photo',
  );
  expect(read().activeRecipe.contrast, closeTo(cameraContrast, 1e-3));
  expect(
    read().selectedCapture!.recipeSnapshot.contrast,
    closeTo(cameraContrast + 0.4, 1e-3),
    reason: 'committed edit persists on the photo',
  );
}

Future<void> _testRevertRestoresPhotoLook(WidgetTester tester) async {
  final container = await _containerWithOnePhoto(tester);
  final controller = container.read(filmicStudioControllerProvider.notifier);
  FilmicStudioState read() => container.read(filmicStudioControllerProvider);
  final originalContrast = read().selectedCapture!.recipeSnapshot.contrast;

  controller.openSelectedPhotoInFilmLab();
  await tester.runAsync(() async {
    controller.updateRecipe(
      read().activeRecipe.copyWith(contrast: originalContrast + 0.5),
    );
    await Future<void>.delayed(const Duration(milliseconds: 50));
  });
  controller.revertPhotoEdit();
  expect(read().activeRecipe.contrast, closeTo(originalContrast, 1e-3));
  expect(
    read().selectedCapture!.recipeSnapshot.contrast,
    closeTo(originalContrast, 1e-3),
  );
}

Future<void> _testSwitchingWorkspaceLeavesPhotoEditMode(
  WidgetTester tester,
) async {
  final container = await _containerWithOnePhoto(tester);
  final controller = container.read(filmicStudioControllerProvider.notifier);
  FilmicStudioState read() => container.read(filmicStudioControllerProvider);

  controller.openSelectedPhotoInFilmLab();
  expect(read().filmLabGradesSelectedPhoto, isTrue);
  await tester.runAsync(() async {
    controller.selectWorkspace(WorkspaceTab.viewfinder);
    await Future<void>.delayed(const Duration(milliseconds: 50));
  });
  expect(read().filmLabGradesSelectedPhoto, isFalse);
  expect(read().activeWorkspace, WorkspaceTab.viewfinder);

  controller.selectWorkspace(WorkspaceTab.filmLab);
  expect(
    read().filmLabGradesSelectedPhoto,
    isFalse,
    reason: 'Film Lab opened from the camera grades the live feed',
  );
}

Future<void> _testFilmSimRawEditorFlow(WidgetTester tester) async {
  final container = await _containerWithOnePhoto(tester);
  final controller = container.read(filmicStudioControllerProvider.notifier);
  FilmicStudioState read() => container.read(filmicStudioControllerProvider);

  controller.openSelectedPhotoInFilmLab();
  expect(read().filmLabGradesSelectedPhoto, isTrue);

  await tester.runAsync(() async {
    controller.updateRecipe(
      read().activeRecipe.copyWith(
            smartAwb: false,
            temperature: 3400.0,
            tint: -12.0,
            exposureCompensation: 1.25,
            shadowLift: 0.35,
            highlightRolloff: 0.40,
            blackLevel: 0.04,
            localTonemapStrength: 0.45,
            denoiseLuma: 0.30,
            denoiseChroma: 0.25,
            contrast: 1.40,
            saturation: 1.22,
            grainAmount: 0.48,
            halationAmount: 0.32,
          ),
    );
    await Future<void>.delayed(const Duration(milliseconds: 50));
  });

  // 1. Switching Film Stock inside the RAW Editor preserves per-shot RAW dev
  //    while adopting the new stock's creative Film Sim look.
  final targetStock = read().activeStockId == FilmStockId.chrome64
      ? FilmStockId.classicBw
      : FilmStockId.chrome64;
  controller.selectFilmStock(targetStock);
  final afterStockSwitch = read().activeRecipe;
  expect(read().activeStockId, targetStock);
  expect(afterStockSwitch.smartAwb, isFalse);
  expect(afterStockSwitch.temperature, closeTo(3400.0, 1e-3));
  expect(afterStockSwitch.tint, closeTo(-12.0, 1e-3));
  expect(afterStockSwitch.exposureCompensation, closeTo(1.25, 1e-3));
  expect(afterStockSwitch.shadowLift, closeTo(0.35, 1e-3));
  expect(afterStockSwitch.highlightRolloff, closeTo(0.40, 1e-3));
  expect(afterStockSwitch.blackLevel, closeTo(0.04, 1e-3));
  expect(afterStockSwitch.localTonemapStrength, closeTo(0.45, 1e-3));
  // Film Sim denoise fields adopt the new stock's preset defaults when switching stocks:
  final targetPresetRecipe = read().activeStockPreset.recipe;
  expect(
    afterStockSwitch.denoiseLuma,
    closeTo(targetPresetRecipe.denoiseLuma, 1e-3),
  );
  expect(
    afterStockSwitch.denoiseChroma,
    closeTo(targetPresetRecipe.denoiseChroma, 1e-3),
  );

  // 2. Customize creative look on top of the stock and export as a Film Sim.
  await tester.runAsync(() async {
    controller.updateRecipe(
      read().activeRecipe.copyWith(
            contrast: 1.45,
            grainAmount: 0.52,
            halationAmount: 0.36,
            denoiseLuma: 0.30,
            denoiseChroma: 0.25,
          ),
    );
    controller.saveActiveRecipeAsFilmicFile(
      customName: 'Custom Raw Extracted Sim',
      asFilmSim: true,
    );
  });

  // The photo being edited in the RAW Editor keeps its per-shot RAW adjustments:
  expect(read().activeRecipe.exposureCompensation, closeTo(1.25, 1e-3));
  expect(read().activeRecipe.temperature, closeTo(3400.0, 1e-3));

  // The saved Film Sim in the library has creative look parameters preserved
  // and per-shot RAW adjustments reset to neutral camera defaults:
  final savedSim = read()
      .savedFilmicRecipes
      .where((e) => e.recipe.name == 'Custom Raw Extracted Sim')
      .firstOrNull;
  expect(savedSim, isNotNull);
  expect(savedSim!.recipe.contrast, closeTo(1.45, 1e-3));
  expect(savedSim.recipe.grainAmount, closeTo(0.52, 1e-3));
  expect(savedSim.recipe.halationAmount, closeTo(0.36, 1e-3));
  expect(savedSim.recipe.smartAwb, isFalse);
  expect(savedSim.recipe.temperature, closeTo(3400.0, 1e-3));
  expect(savedSim.recipe.tint, closeTo(-12.0, 1e-3));
  expect(savedSim.recipe.defaultExposureEv, closeTo(1.25, 1e-3));
  expect(savedSim.recipe.exposureCompensation, closeTo(1.25, 1e-3));
  expect(savedSim.recipe.shadowLift, closeTo(0.0, 1e-3));
  expect(savedSim.recipe.highlightRolloff, closeTo(0.0, 1e-3));
  expect(savedSim.recipe.blackLevel, closeTo(0.0, 1e-3));
  expect(savedSim.recipe.localTonemapStrength, closeTo(0.0, 1e-3));
  // Saved Film Sim preserves first-class custom NR settings:
  expect(savedSim.recipe.denoiseLuma, closeTo(0.30, 1e-3));
  expect(savedSim.recipe.denoiseChroma, closeTo(0.25, 1e-3));
}

Future<void> _testMultiDeviceViewportMatrix(WidgetTester tester) async {
  final container = await _containerWithOnePhoto(tester);
  final controller = container.read(filmicStudioControllerProvider.notifier);

  const viewports = <Size>[
    Size(360, 640),
    Size(390, 844),
    Size(430, 932),
    Size(844, 390),
    Size(673, 841),
    Size(800, 1280),
    Size(1440, 900),
  ];

  tester.view.devicePixelRatio = 1.0;
  addTearDown(tester.view.resetPhysicalSize);
  addTearDown(tester.view.resetDevicePixelRatio);

  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: const FilmicCameraApp(),
    ),
  );
  await tester.pump(const Duration(milliseconds: 120));

  for (final size in viewports) {
    tester.view.physicalSize = size;
    controller.selectWorkspace(WorkspaceTab.viewfinder);
    await tester.pump(const Duration(milliseconds: 120));
    expect(tester.takeException(), isNull,
        reason: 'Viewfinder overflow at $size');

    controller.openSelectedPhotoInFilmLab();
    controller.updateRecipe(
      container
          .read(filmicStudioControllerProvider)
          .activeRecipe
          .copyWith(contrast: 1.18),
    );
    await tester.pump(const Duration(milliseconds: 120));
    expect(
      tester.takeException(),
      isNull,
      reason: 'Film Lab photo-edit overflow at $size',
    );

    // Open inline Save Recipe shelf in Stocks and verify Save button without overflow.
    controller.selectFilmLabSection(FilmLabSection.filmStocks);
    await tester.pump(const Duration(milliseconds: 120));
    final saveRecipeShelfBtn =
        find.byKey(const Key('stocks_quick_save_preset_button'));
    await tester.ensureVisible(saveRecipeShelfBtn);
    await tester.pump();
    await tester.tap(saveRecipeShelfBtn);
    await tester.pumpAndSettle();
    expect(
      tester.takeException(),
      isNull,
      reason: 'Stocks Save Recipe shelf overflow at $size',
    );
    expect(find.byKey(const Key('save_filmic_recipe_button')), findsOneWidget);

    // Open History panel via long-press on Undo and verify zero overflow.
    final undoBtn = find.byKey(const Key('film_lab_undo_button'));
    await tester.ensureVisible(undoBtn);
    await tester.pump();
    await tester.longPress(undoBtn);
    await tester.pump(const Duration(milliseconds: 120));
    expect(
      tester.takeException(),
      isNull,
      reason: 'History panel overflow at $size',
    );
    expect(find.byKey(const Key('film_lab_history_panel')), findsOneWidget);

    controller.selectWorkspace(WorkspaceTab.darkroom);
    await tester.pump(const Duration(milliseconds: 120));
    expect(tester.takeException(), isNull,
        reason: 'Darkroom overflow at $size');

    controller.selectWorkspace(WorkspaceTab.diagnostics);
    await tester.pump(const Duration(milliseconds: 120));
    expect(
      tester.takeException(),
      isNull,
      reason: 'Diagnostics overflow at $size',
    );
  }
}
