import 'dart:io';

import 'package:filmic_flutter/src/app.dart';
import 'package:filmic_flutter/src/core/models/camera_enums.dart';
import 'package:filmic_flutter/src/core/models/camera_state.dart';
import 'package:filmic_flutter/src/rust/presets.dart';
import 'package:filmic_flutter/src/services/filmic_bridge_service.dart';
import 'package:filmic_flutter/src/services/storage_locations.dart';
import 'package:filmic_flutter/src/services/storage_locations_io.dart';
import 'package:filmic_flutter/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  late Directory tempRoot;
  late StorageLocations testLocations;

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    tempRoot = Directory.systemTemp.createTempSync('filmic_mono_lut_test_');
    testLocations = createStorageLocationsUnder(
      supportDir: '${tempRoot.path}/support',
      documentsDir: '${tempRoot.path}/documents',
    );
  });

  tearDown(() {
    if (tempRoot.existsSync()) {
      tempRoot.deleteSync(recursive: true);
    }
  });

  testWidgets(
    'S9: mono_contrast_filter_strip is hidden on color stocks and shown on monochrome stocks, updating monoContrastFilter and recipe colorMatrix',
    (WidgetTester tester) async {
      await tester.binding.setSurfaceSize(const Size(1280, 900));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final container = ProviderContainer(
        overrides: <Override>[
          storageLocationsProvider.overrideWithValue(testLocations),
        ],
      );
      addTearDown(container.dispose);

      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pump();

      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );

      // Select a color negative stock (Nostalgic Sun 160 / Portra-style color stock).
      controller.selectFilmStock(FilmStockId.nostalgicSun);
      await tester.pump();

      expect(
        container.read(filmicStudioControllerProvider).activeRecipe.monochromeMode,
        isFalse,
      );
      expect(
        find.byKey(const Key('mono_contrast_filter_strip')),
        findsNothing,
      );

      // Select a monochrome stock (Classic B&W 100 / Acros 100 & Iron & Silver 400).
      controller.selectFilmStock(FilmStockId.classicBw);
      await tester.pump();

      expect(
        container.read(filmicStudioControllerProvider).activeRecipe.monochromeMode,
        isTrue,
      );
      expect(
        find.byKey(const Key('mono_contrast_filter_strip')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('mono_filter_chip_red')),
        findsOneWidget,
      );

      // Tap the Red (R25) contrast glass filter chip.
      await tester.tap(find.byKey(const Key('mono_filter_chip_red')));
      await tester.pump();

      final stateAfterRed = container.read(filmicStudioControllerProvider);
      expect(stateAfterRed.monoContrastFilter, MonoContrastGlassFilter.red);
      expect(
        stateAfterRed.activeRecipe.colorMatrix[0],
        closeTo(MonoContrastGlassFilter.red.weights[0], 1e-4),
      );
      expect(
        stateAfterRed.activeRecipe.colorMatrix[5],
        closeTo(MonoContrastGlassFilter.red.weights[1], 1e-4),
      );
      expect(
        stateAfterRed.activeRecipe.colorMatrix[10],
        closeTo(MonoContrastGlassFilter.red.weights[2], 1e-4),
      );

      // Switch to Iron & Silver 400 (second monochrome stock) and verify strip remains visible.
      controller.selectFilmStock(FilmStockId.ironAndSilver);
      await tester.pump();
      expect(
        find.byKey(const Key('mono_contrast_filter_strip')),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'S7b: exportLookCubeLutFile and export_look_cube_lut_button write a valid 33^3 .cube LUT parsed cleanly by FilmicBridgeService',
    (WidgetTester tester) async {
      await tester.binding.setSurfaceSize(const Size(1280, 900));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final container = ProviderContainer(
        overrides: <Override>[
          storageLocationsProvider.overrideWithValue(testLocations),
        ],
      );
      addTearDown(container.dispose);

      const bridge = FilmicBridgeService();
      final ioService = container.read(filmicRecipeIoServiceProvider);
      final initialState = container.read(filmicStudioControllerProvider);

      // Direct service call verification.
      final directPath = await ioService.exportLookCubeLutFile(
        recipe: initialState.activeRecipe,
        recipeName: 'Kodachrome 64 Look',
      );
      final directFile = File(directPath);
      expect(directFile.existsSync(), isTrue);
      final directContent = directFile.readAsStringSync();
      expect(directContent, contains('LUT_3D_SIZE 33'));
      final parsedDirect = bridge.parseCustomCubeLut(directContent);
      expect(parsedDirect.dimension, 33);
      expect(parsedDirect.latticePoints, 33 * 33 * 33);

      // UI button verification inside Film Lab -> Stocks / Recipes.
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));

      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      controller.selectWorkspace(WorkspaceTab.filmLab);
      controller.selectFilmLabSection(FilmLabSection.filmStocks);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 50));

      final recipeStudioBtn = find.byKey(
        const Key('toggle_filmic_recipe_studio_button'),
      );
      await tester.ensureVisible(recipeStudioBtn);
      await tester.tap(recipeStudioBtn);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));

      final exportButtonFinder = find.byKey(
        const Key('export_look_cube_lut_button'),
      );
      expect(exportButtonFinder, findsOneWidget);

      await tester.ensureVisible(exportButtonFinder);
      await tester.tap(exportButtonFinder);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));

      final updatedState = container.read(filmicStudioControllerProvider);
      expect(updatedState.captureStatus, isA<CaptureStatusSucceeded>());
      final statusSummary =
          (updatedState.captureStatus as CaptureStatusSucceeded).summary;
      expect(statusSummary, contains('.cube'));

      final exportedPath = updatedState.lastSavedFilmicPath;
      expect(exportedPath, isNotNull);
      final exportedFile = File(exportedPath!);
      expect(exportedFile.existsSync(), isTrue);

      final cubeText = exportedFile.readAsStringSync();
      expect(cubeText, contains('LUT_3D_SIZE 33'));
      final summary = bridge.parseCustomCubeLut(cubeText);
      expect(summary.dimension, 33);
      expect(summary.latticePoints, 35937);
    },
  );
}
