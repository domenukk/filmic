import 'package:filmic/main.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  group('Filmic Desktop Keyboard Shortcuts', () {
    testWidgets('cycles film stocks with bracketLeft and bracketRight keys', (
      tester,
    ) async {
      final container = createTestContainer();
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pumpAndSettle();

      final initialStockId = container
          .read(filmicStudioControllerProvider)
          .activeStockId;

      // Send bracketRight (']') to cycle forward
      await tester.sendKeyEvent(LogicalKeyboardKey.bracketRight);
      await tester.pumpAndSettle();

      final nextStockId = container
          .read(filmicStudioControllerProvider)
          .activeStockId;
      expect(nextStockId, isNot(equals(initialStockId)));

      // Send bracketLeft ('[') to cycle backward
      await tester.sendKeyEvent(LogicalKeyboardKey.bracketLeft);
      await tester.pumpAndSettle();

      final returnedStockId = container
          .read(filmicStudioControllerProvider)
          .activeStockId;
      expect(returnedStockId, equals(initialStockId));
    });

    testWidgets('toggles zebra stripes with keyZ', (tester) async {
      final container = createTestContainer();
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pumpAndSettle();

      final initialZebra = container
          .read(filmicStudioControllerProvider)
          .activeRecipe
          .zebraStripesEnabled;

      await tester.sendKeyEvent(LogicalKeyboardKey.keyZ);
      await tester.pumpAndSettle();

      final toggledZebra = container
          .read(filmicStudioControllerProvider)
          .activeRecipe
          .zebraStripesEnabled;
      expect(toggledZebra, equals(!initialZebra));
    });

    testWidgets('cycles scopes with keyW', (tester) async {
      final container = createTestContainer();
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pumpAndSettle();

      final initialScope = container
          .read(filmicStudioControllerProvider)
          .scopeDisplayMode;

      await tester.sendKeyEvent(LogicalKeyboardKey.keyW);
      await tester.pumpAndSettle();

      final nextScope = container
          .read(filmicStudioControllerProvider)
          .scopeDisplayMode;
      expect(nextScope, isNot(equals(initialScope)));
    });

    testWidgets('cycles focus peaking with keyP', (tester) async {
      final container = createTestContainer();
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pumpAndSettle();

      final initialPeakingSens = container
          .read(filmicStudioControllerProvider)
          .activeRecipe
          .peakingSensitivity;

      await tester.sendKeyEvent(LogicalKeyboardKey.keyP);
      await tester.pumpAndSettle();

      final nextPeakingSens = container
          .read(filmicStudioControllerProvider)
          .activeRecipe
          .peakingSensitivity;
      expect(nextPeakingSens, isNot(equals(initialPeakingSens)));
    });

    testWidgets('switches workspace tabs with C, V, L, D, S keys', (
      tester,
    ) async {
      final container = createTestContainer();
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pumpAndSettle();

      // Press 'L' to switch to film lab
      await tester.sendKeyEvent(LogicalKeyboardKey.keyL);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).activeWorkspace,
        equals(WorkspaceTab.filmLab),
      );

      // Press 'D' to switch to darkroom
      await tester.sendKeyEvent(LogicalKeyboardKey.keyD);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).activeWorkspace,
        equals(WorkspaceTab.darkroom),
      );

      // Press 'S' to switch to diagnostics / settings
      await tester.sendKeyEvent(LogicalKeyboardKey.keyS);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).activeWorkspace,
        equals(WorkspaceTab.diagnostics),
      );

      // Press 'C' or 'V' to return to viewfinder
      await tester.sendKeyEvent(LogicalKeyboardKey.keyC);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).activeWorkspace,
        equals(WorkspaceTab.viewfinder),
      );
    });

    testWidgets('cycles chemical toner with keyT', (tester) async {
      final container = createTestContainer();
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pumpAndSettle();

      final initialToner = container
          .read(filmicStudioControllerProvider)
          .activeRecipe
          .darkroomToner;

      await tester.sendKeyEvent(LogicalKeyboardKey.keyT);
      await tester.pumpAndSettle();

      final nextToner = container
          .read(filmicStudioControllerProvider)
          .activeRecipe
          .darkroomToner;
      expect(nextToner, isNot(equals(initialToner)));
    });

    testWidgets('toggles precision horizon level HUD with keyH', (
      tester,
    ) async {
      final container = createTestContainer();
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pumpAndSettle();

      final initialLevel = container
          .read(filmicStudioControllerProvider)
          .showLevelIndicator;

      await tester.sendKeyEvent(LogicalKeyboardKey.keyH);
      await tester.pumpAndSettle();

      final nextLevel = container
          .read(filmicStudioControllerProvider)
          .showLevelIndicator;
      expect(nextLevel, equals(!initialLevel));
    });

    testWidgets('cycles capture modes with digits 1 through 5', (tester) async {
      final container = createTestContainer();
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pumpAndSettle();

      await tester.sendKeyEvent(LogicalKeyboardKey.digit1);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).captureMode,
        equals(CaptureMode.singleRawDng),
      );

      await tester.sendKeyEvent(LogicalKeyboardKey.digit2);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).captureMode,
        equals(CaptureMode.singleFilmJpeg),
      );

      await tester.sendKeyEvent(LogicalKeyboardKey.digit3);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).captureMode,
        equals(CaptureMode.burstStack4x),
      );

      await tester.sendKeyEvent(LogicalKeyboardKey.digit4);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).captureMode,
        equals(CaptureMode.bracketHdr3x),
      );

      await tester.sendKeyEvent(LogicalKeyboardKey.digit5);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).captureMode,
        equals(CaptureMode.multiExposure2x),
      );

      // Verify Numpad keys 1 through 5 also trigger capture modes
      await tester.sendKeyEvent(LogicalKeyboardKey.numpad1);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).captureMode,
        equals(CaptureMode.singleRawDng),
      );

      await tester.sendKeyEvent(LogicalKeyboardKey.numpad3);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).captureMode,
        equals(CaptureMode.burstStack4x),
      );

      await tester.sendKeyEvent(LogicalKeyboardKey.numpad2);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).captureMode,
        equals(CaptureMode.singleFilmJpeg),
      );
    });

    testWidgets(
      'cycles framing aspect ratio, anamorphic, and mask opacity with A, X, O keys',
      (tester) async {
        final container = createTestContainer();
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        final initialMask = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .framingMask;
        await tester.sendKeyEvent(LogicalKeyboardKey.keyA);
        await tester.pumpAndSettle();
        final nextMask = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .framingMask;
        expect(nextMask, isNot(equals(initialMask)));

        final initialDesqueeze = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .desqueezeRatio;
        await tester.sendKeyEvent(LogicalKeyboardKey.keyX);
        await tester.pumpAndSettle();
        final nextDesqueeze = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .desqueezeRatio;
        expect(nextDesqueeze, isNot(equals(initialDesqueeze)));

        // Undocumented KeyO shortcut was removed; pressing O leaves mask opacity untouched.
        final initialOpacity = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .framingMaskMode;
        await tester.sendKeyEvent(LogicalKeyboardKey.keyO);
        await tester.pumpAndSettle();
        final nextOpacity = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .framingMaskMode;
        expect(nextOpacity, equals(initialOpacity));
      },
    );

    testWidgets('toggles multi-exposure ghost overlay with keyG', (
      tester,
    ) async {
      final container = createTestContainer();
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pumpAndSettle();

      final initialGhost = container
          .read(filmicStudioControllerProvider)
          .multiExposureSession
          .showGhostOverlay;
      await tester.sendKeyEvent(LogicalKeyboardKey.keyG);
      await tester.pumpAndSettle();
      final nextGhost = container
          .read(filmicStudioControllerProvider)
          .multiExposureSession
          .showGhostOverlay;
      expect(nextGhost, equals(!initialGhost));
    });

    testWidgets('cycles multi-exposure blend mode with keyM', (tester) async {
      final container = createTestContainer();
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pumpAndSettle();

      final initialBlend = container
          .read(filmicStudioControllerProvider)
          .multiExposureSession
          .blendMode;
      await tester.sendKeyEvent(LogicalKeyboardKey.keyM);
      await tester.pumpAndSettle();
      final nextBlend = container
          .read(filmicStudioControllerProvider)
          .multiExposureSession
          .blendMode;
      expect(nextBlend, isNot(equals(initialBlend)));
    });

    testWidgets('resets recipe with Ctrl+R and saves with Ctrl+S', (
      tester,
    ) async {
      final container = createTestContainer();
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pumpAndSettle();

      // Modify a parameter
      container
          .read(filmicStudioControllerProvider.notifier)
          .setGrainAmount(0.95);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).activeRecipe.grainAmount,
        closeTo(0.95, 0.001),
      );

      // Trigger Ctrl+R to reset recipe to stock default
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyR);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).activeRecipe.grainAmount,
        isNot(closeTo(0.95, 0.001)),
      );

      // Trigger Ctrl+S to save recipe
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyS);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).lastSavedFilmicPath,
        isNotNull,
      );

      // Trigger Ctrl+E to export selected capture
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyE);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await tester.pumpAndSettle();
    });

    testWidgets('resets active dial with Backspace or Delete key', (
      tester,
    ) async {
      final container = createTestContainer();
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pumpAndSettle();

      container
          .read(filmicStudioControllerProvider.notifier)
          .selectManualDial(ManualDialParameter.grainAmount);
      container
          .read(filmicStudioControllerProvider.notifier)
          .setGrainAmount(0.88);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).activeRecipe.grainAmount,
        closeTo(0.88, 0.001),
      );

      await tester.sendKeyEvent(LogicalKeyboardKey.backspace);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).activeRecipe.grainAmount,
        isNot(closeTo(0.88, 0.001)),
      );
    });

    testWidgets(
      'does not trigger single-character shortcuts while typing in EditableText',
      (tester) async {
        final container = createTestContainer();
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        // Switch to Film Lab workspace
        container
            .read(filmicStudioControllerProvider.notifier)
            .selectWorkspace(WorkspaceTab.filmLab);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.filmLab),
        );

        // Open inline Save Recipe shelf in Stocks.
        container
            .read(filmicStudioControllerProvider.notifier)
            .selectFilmLabSection(FilmLabSection.filmStocks);
        await tester.pumpAndSettle();
        final saveRecipeButton = find.byKey(
          const Key('stocks_quick_save_preset_button'),
        );
        await tester.ensureVisible(saveRecipeButton);
        expect(saveRecipeButton, findsOneWidget);
        await tester.tap(saveRecipeButton);
        await tester.pumpAndSettle();

        // Find the recipe name text field
        final nameField = find.byKey(const Key('recipe_name_input'));
        expect(nameField, findsOneWidget);
        await tester.tap(nameField);
        await tester.pumpAndSettle();

        // Type characters 'L', 'S', 'D', 'C', '1' into the focused text field
        await tester.enterText(nameField, 'Custom 1');
        await tester.pumpAndSettle();

        // Explicitly send physical hotkeys while focus remains in the editable text field
        await tester.sendKeyEvent(LogicalKeyboardKey.keyD);
        await tester.pumpAndSettle();
        await tester.sendKeyEvent(LogicalKeyboardKey.keyS);
        await tester.pumpAndSettle();
        await tester.sendKeyEvent(LogicalKeyboardKey.space);
        await tester.pumpAndSettle();
        await tester.sendKeyEvent(LogicalKeyboardKey.digit1);
        await tester.pumpAndSettle();
        await tester.sendKeyEvent(LogicalKeyboardKey.numpad1);
        await tester.pumpAndSettle();

        // Workspace should NOT have changed (should still be filmLab)
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.filmLab),
        );
      },
    );

    testWidgets('resets recipe with Meta+R and saves with Meta+S', (
      tester,
    ) async {
      final container = createTestContainer();
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pumpAndSettle();

      container
          .read(filmicStudioControllerProvider.notifier)
          .setGrainAmount(0.95);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).activeRecipe.grainAmount,
        closeTo(0.95, 0.001),
      );

      await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyR);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).activeRecipe.grainAmount,
        isNot(closeTo(0.95, 0.001)),
      );

      await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyS);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
      await tester.pumpAndSettle();
      expect(
        container.read(filmicStudioControllerProvider).lastSavedFilmicPath,
        isNotNull,
      );

      await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyE);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
      await tester.pumpAndSettle();
    });
  });
}
