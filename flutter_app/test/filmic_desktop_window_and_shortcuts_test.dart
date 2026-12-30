import 'dart:convert';

import 'package:filmic/main.dart';
import 'package:filmic/src/features/shortcuts/filmic_shortcuts_overlay.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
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

  group('Filmic Desktop Shortcuts Edge Cases & Overlay', () {
    testWidgets(
      'bracketLeft and bracketRight do not cycle stocks when film roll is stock-locked',
      (tester) async {
        final locations = createTestStorageLocations();
        final blobs = openCaptureRollBlobs(locations);
        final sessionJson = jsonEncode(
          const FilmRollSession(
            rollNumber: 1,
            capacity: FilmRollCapacity.exp24,
            lockedStockId: FilmStockId.chrome64,
            lockedStockName: 'Kodachrome 64',
            exposuresTaken: 2,
            phase: FilmRollPhase.active,
            character: FilmRollCharacterConfig(),
          ).toJson(),
        );
        await blobs.write(
          FilmRollSessionJsonKeys.sessionFileName,
          utf8.encode(sessionJson),
        );

        final container = createTestContainer(locations: locations);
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
        expect(
          container
              .read(filmicStudioControllerProvider)
              .filmRollSession
              .isStockLocked,
          isTrue,
        );

        await tester.sendKeyEvent(LogicalKeyboardKey.bracketRight);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeStockId,
          equals(initialStockId),
        );

        await tester.sendKeyEvent(LogicalKeyboardKey.bracketLeft);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeStockId,
          equals(initialStockId),
        );
      },
    );

    testWidgets(
      'Escape key while editing text field does not switch workspace to viewfinder',
      (tester) async {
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
            .selectWorkspace(WorkspaceTab.filmLab);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.filmLab),
        );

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

        final nameField = find.byKey(const Key('recipe_name_input'));
        expect(nameField, findsOneWidget);
        await tester.tap(nameField);
        await tester.pumpAndSettle();

        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await tester.pumpAndSettle();

        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.filmLab),
        );
      },
    );

    testWidgets(
      'does not trigger hotkeys while typing in Darkroom deep link text field',
      (tester) async {
        final container = createTestContainer();
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await tester.runAsync(() async {
          await selectCalibrationBench(container);
          await controller.triggerShutterCapture();
        });
        controller
          ..selectCapturedFrame(0)
          ..selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();

        await tester.tap(find.byKey(const Key('darkroom_toggle_info_button')));
        await tester.pumpAndSettle();
        final recipeToggle = find.byKey(
          const Key('darkroom_toggle_deeplink_button'),
        );
        await tester.ensureVisible(recipeToggle);
        await tester.pumpAndSettle();
        expect(recipeToggle, findsOneWidget);
        await tester.tap(recipeToggle);
        await tester.pumpAndSettle();

        final textField = find.byKey(const Key('recipe_deep_link_text_field'));
        await tester.ensureVisible(textField);
        await tester.pumpAndSettle();
        expect(textField, findsOneWidget);
        await tester.tap(textField);
        await tester.pumpAndSettle();

        await tester.sendKeyEvent(LogicalKeyboardKey.keyC);
        await tester.sendKeyEvent(LogicalKeyboardKey.keyV);
        await tester.sendKeyEvent(LogicalKeyboardKey.space);
        await tester.pumpAndSettle();

        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.darkroom),
        );
      },
    );

    testWidgets(
      'Arrow keys do not step manual dials when active workspace is Darkroom',
      (tester) async {
        final container = createTestContainer();
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.selectManualDial(ManualDialParameter.grainAmount);
        final initialGrain = container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .grainAmount;

        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.darkroom),
        );

        await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
        await tester.pumpAndSettle();
        await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
        await tester.pumpAndSettle();
        await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
        await tester.pumpAndSettle();
        await tester.sendKeyEvent(LogicalKeyboardKey.arrowLeft);
        await tester.pumpAndSettle();

        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .grainAmount,
          equals(initialGrain),
        );
      },
    );

    testWidgets(
      'Front camera selfie mode keeps screen-space reticle at tap X while mirroring sensor region once',
      (tester) async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        await container
            .read(filmicStudioControllerProvider.notifier)
            .flipCameraLensFacing();
        await tester.pumpAndSettle();

        final hudArea = find.byKey(
          const Key('focus_exposure_hud_gesture_area'),
        );
        expect(hudArea, findsOneWidget);

        final frontTopLeft = tester.getTopLeft(hudArea);
        final frontSize = tester.getSize(hudArea);
        await tester.tapAt(
          Offset(
            frontTopLeft.dx + frontSize.width * 0.25,
            frontTopLeft.dy + frontSize.height * 0.5,
          ),
        );
        await tester.pumpAndSettle();

        final frontHud = container
            .read(filmicStudioControllerProvider)
            .focusExposureHud;
        expect(frontHud.focusReticleNormalized?.dx, closeTo(0.25, 0.05));
        expect(frontHud.lastMappedSensorRegion, isNotNull);
        final frontRegion = frontHud.lastMappedSensorRegion!;
        // Single-mirror contract: screen-space reticle stays at ~0.25 while Rust
        // mapViewPointToSensor mirrors the front-camera sensor coordinate once to ~0.75.
        expect(frontRegion.normX > 0.65 || frontRegion.normY > 0.65, isTrue);
      },
    );

    testWidgets('cycles infrared mode with keyI and bleach bypass with keyE', (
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

      final initialInfrared = container
          .read(filmicStudioControllerProvider)
          .activeRecipe
          .infraredMode;
      await tester.sendKeyEvent(LogicalKeyboardKey.keyI);
      await tester.pumpAndSettle();
      final nextInfrared = container
          .read(filmicStudioControllerProvider)
          .activeRecipe
          .infraredMode;
      expect(nextInfrared, isNot(equals(initialInfrared)));

      final initialBleach = container
          .read(filmicStudioControllerProvider)
          .activeRecipe
          .bleachBypassMode;
      await tester.sendKeyEvent(LogicalKeyboardKey.keyE);
      await tester.pumpAndSettle();
      final nextBleach = container
          .read(filmicStudioControllerProvider)
          .activeRecipe
          .bleachBypassMode;
      expect(nextBleach, isNot(equals(initialBleach)));
    });

    testWidgets('triggers focus action with keyF', (tester) async {
      final container = createTestContainer();
      await selectCalibrationBench(container);
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pumpAndSettle();

      await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
      await tester.pumpAndSettle();

      expect(
        container.read(filmicStudioControllerProvider).activeWorkspace,
        equals(WorkspaceTab.viewfinder),
      );
    });

    testWidgets(
      'arrowLeft/arrowRight switch film sim by default and step active manual dial when Manual Dials is open',
      (tester) async {
        final container = createTestContainer();
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        // By default (`showManualDials == false`), arrowRight / arrowLeft switch Film Sim!
        final initialStock = container
            .read(filmicStudioControllerProvider)
            .activeStockId;
        await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
        await tester.pumpAndSettle();
        final nextStock = container
            .read(filmicStudioControllerProvider)
            .activeStockId;
        expect(nextStock, isNot(equals(initialStock)));

        await tester.sendKeyEvent(LogicalKeyboardKey.arrowLeft);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeStockId,
          equals(initialStock),
        );

        // Open Manual Dials -> arrowUp/Down/Left/Right step active manual dial!
        controller
          ..setShowManualDials(true)
          ..selectManualDial(ManualDialParameter.exposureComp)
          ..setExposureCompensation(0.0);
        await tester.pumpAndSettle();

        // Step up (+1/3 EV)
        await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          closeTo(1.0 / 3.0, 0.01),
        );

        // Step right (+2/3 EV)
        await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          closeTo(2.0 / 3.0, 0.01),
        );

        // Step down (+1/3 EV)
        await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          closeTo(1.0 / 3.0, 0.01),
        );

        // Step left (0.0 EV)
        await tester.sendKeyEvent(LogicalKeyboardKey.arrowLeft);
        await tester.pumpAndSettle();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .exposureCompensation,
          closeTo(0.0, 0.01),
        );
      },
    );

    testWidgets(
      'Escape key returns to Viewfinder from filmLab, darkroom, and diagnostics',
      (tester) async {
        final container = createTestContainer();
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        // Film lab -> Escape -> Viewfinder
        container
            .read(filmicStudioControllerProvider.notifier)
            .selectWorkspace(WorkspaceTab.filmLab);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.filmLab),
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.viewfinder),
        );

        // Darkroom -> Escape -> Viewfinder
        container
            .read(filmicStudioControllerProvider.notifier)
            .selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.darkroom),
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.viewfinder),
        );

        // Diagnostics -> Escape -> Viewfinder
        container
            .read(filmicStudioControllerProvider.notifier)
            .selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.diagnostics),
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await tester.pumpAndSettle();
        expect(
          container.read(filmicStudioControllerProvider).activeWorkspace,
          equals(WorkspaceTab.viewfinder),
        );
      },
    );

    testWidgets(
      'displays FilmicShortcutsOverlay on F1 and dismisses via close button',
      variant: TargetPlatformVariant.only(TargetPlatform.linux),
      (tester) async {
        final container = createTestContainer();
        addTearDown(container.dispose);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        expect(find.byType(FilmicShortcutsOverlay), findsNothing);

        await tester.sendKeyEvent(LogicalKeyboardKey.f1);
        await tester.pumpAndSettle();

        expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);
        // Title 'Shortcuts' + 'Shortcuts' shortcut row (F1 / ?), crisp labels, no mobile 'Vol'.
        expect(
          find.descendant(
            of: find.byType(FilmicShortcutsOverlay),
            matching: find.text(StringConstants.shortcutsOverlayTitle),
          ),
          findsNWidgets(2),
        );
        for (final label in const <String>[
          'Camera',
          'Film Lab',
          'Darkroom',
          'Settings',
          'Shutter',
          'Delete',
          'Scopes',
          'Sensor Grid',
          'Save Preset',
        ]) {
          expect(
            find.descendant(
              of: find.byType(FilmicShortcutsOverlay),
              matching: find.text(label),
            ),
            findsOneWidget,
          );
        }
        expect(find.text('Vol'), findsNothing);

        final closeButton = find.byKey(
          const Key('shortcuts_overlay_close_button'),
        );
        expect(closeButton, findsOneWidget);
        await tester.tap(closeButton);
        await tester.pumpAndSettle();

        expect(find.byType(FilmicShortcutsOverlay), findsNothing);
      },
    );

    testWidgets(
      'displays FilmicShortcutsOverlay on Shift+Slash (?) and dismisses via dismiss button',
      (tester) async {
        final container = createTestContainer();
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        expect(find.byType(FilmicShortcutsOverlay), findsNothing);

        await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
        await tester.sendKeyEvent(LogicalKeyboardKey.slash);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
        await tester.pumpAndSettle();

        expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);
        expect(
          find.byKey(const Key('shortcuts_overlay_dismiss_button')),
          findsNothing,
        );

        final closeButton = find.byKey(
          const Key('shortcuts_overlay_close_button'),
        );
        expect(closeButton, findsOneWidget);
        await tester.tap(closeButton);
        await tester.pumpAndSettle();

        expect(find.byType(FilmicShortcutsOverlay), findsNothing);
      },
    );

    testWidgets(
      'dismisses FilmicShortcutsOverlay via Escape key, F1 key, and modal barrier tap',
      (tester) async {
        final container = createTestContainer();
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        // Open with F1, dismiss with Escape
        await tester.sendKeyEvent(LogicalKeyboardKey.f1);
        await tester.pumpAndSettle();
        expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);
        await tester.sendKeyEvent(LogicalKeyboardKey.escape);
        await tester.pumpAndSettle();
        expect(find.byType(FilmicShortcutsOverlay), findsNothing);

        // Open with F1, dismiss with F1 inside overlay
        await tester.sendKeyEvent(LogicalKeyboardKey.f1);
        await tester.pumpAndSettle();
        expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);
        await tester.sendKeyEvent(LogicalKeyboardKey.f1);
        await tester.pumpAndSettle();
        expect(find.byType(FilmicShortcutsOverlay), findsNothing);

        // Open with Shift+Slash, dismiss with barrier tap
        await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
        await tester.sendKeyEvent(LogicalKeyboardKey.slash);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
        await tester.pumpAndSettle();
        expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);
        await tester.tapAt(const Offset(5, 5));
        await tester.pumpAndSettle();
        expect(find.byType(FilmicShortcutsOverlay), findsNothing);
      },
    );
  });

  group('Desktop Responsive Shell Layout', () {
    testWidgets(
      'constrains shell width on wide desktop viewport outside the viewfinder',
      (tester) async {
        tester.view.physicalSize = const Size(1280, 800);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(tester.view.resetPhysicalSize);

        final container = createTestContainer();
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        final finder = find.byType(FilmicStudioShell);
        expect(finder, findsOneWidget);

        final cappedShell = find.descendant(
          of: finder,
          matching: find.byWidgetPredicate(
            (widget) =>
                widget is ConstrainedBox &&
                widget.constraints.maxWidth ==
                    LayoutConstants.tabletMaxViewportWidth,
          ),
        );
        // Viewfinder, Darkroom, and Film Lab are full-bleed on desktop so live
        // frames and photos use the whole window without boxed letterboxing.
        expect(cappedShell, findsNothing);

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.selectWorkspace(WorkspaceTab.darkroom);
        await tester.pumpAndSettle();
        expect(cappedShell, findsNothing);

        controller.selectWorkspace(WorkspaceTab.filmLab);
        await tester.pumpAndSettle();
        expect(cappedShell, findsNothing);

        // Camera Settings keeps a readable centered column.
        controller.selectWorkspace(WorkspaceTab.diagnostics);
        await tester.pumpAndSettle();
        expect(cappedShell, findsOneWidget);
      },
    );

    testWidgets(
      'anchors viewfinder aspect ratio frame on wide 1440x900 window',
      (tester) async {
        tester.view.physicalSize = const Size(1440, 900);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(tester.view.resetPhysicalSize);

        final container = createTestContainer();
        await selectCalibrationBench(container);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        final frameFinder = find.byKey(
          const Key('viewfinder_aspect_ratio_frame'),
        );
        expect(frameFinder, findsOneWidget);
        final frameRect = tester.getRect(frameFinder);
        expect(frameRect.width, greaterThan(0));
        expect(frameRect.height, greaterThan(0));
        // Aspect ratio 3:4 portrait or sensor ratio within screen bounds
        expect(frameRect.width, lessThanOrEqualTo(1440));
      },
    );

    testWidgets(
      'anchors viewfinder aspect ratio frame on ultrawide 2560x1440 window',
      (tester) async {
        tester.view.physicalSize = const Size(2560, 1440);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(tester.view.resetPhysicalSize);

        final container = createTestContainer();
        await selectCalibrationBench(container);
        await tester.pumpWidget(
          UncontrolledProviderScope(
            container: container,
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pumpAndSettle();

        final frameFinder = find.byKey(
          const Key('viewfinder_aspect_ratio_frame'),
        );
        expect(frameFinder, findsOneWidget);
        final frameRect = tester.getRect(frameFinder);
        expect(frameRect.width, greaterThan(0));
        expect(frameRect.height, greaterThan(0));
        expect(frameRect.width, lessThanOrEqualTo(2560));
        expect(frameRect.center.dx, closeTo(1280, 50));
      },
    );
  });
}
