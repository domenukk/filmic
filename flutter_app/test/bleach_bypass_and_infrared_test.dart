import 'package:filmic/main.dart';
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/features/dials/tactile_dial_row.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
    installDefaultMockCameraChannel();
  });

  group('Bleach Bypass & Infrared Optical Enums', () {
    test('BleachBypassMode enum codes, labels, and conversions', () {
      expect(BleachBypassMode.values.length, equals(4));
      expect(BleachBypassMode.none.code, equals(0));
      expect(BleachBypassMode.subtle25.code, equals(1));
      expect(BleachBypassMode.moderate50.code, equals(2));
      expect(BleachBypassMode.full100.code, equals(3));

      expect(BleachBypassMode.fromCode(0), equals(BleachBypassMode.none));
      expect(BleachBypassMode.fromCode(1), equals(BleachBypassMode.subtle25));
      expect(BleachBypassMode.fromCode(2), equals(BleachBypassMode.moderate50));
      expect(BleachBypassMode.fromCode(3), equals(BleachBypassMode.full100));
      expect(BleachBypassMode.fromCode(-1), equals(BleachBypassMode.none));
      expect(BleachBypassMode.fromCode(99), equals(BleachBypassMode.none));

      expect(BleachBypassMode.none.tag, equals('NONE'));
      expect(BleachBypassMode.subtle25.tag, equals('BB-25'));
      expect(BleachBypassMode.moderate50.tag, equals('BB-50'));
      expect(BleachBypassMode.full100.tag, equals('BB-100'));

      expect(BleachBypassMode.none.shortLabel, equals('Off'));
      expect(BleachBypassMode.subtle25.shortLabel, equals('25%'));
      expect(BleachBypassMode.moderate50.shortLabel, equals('50%'));
      expect(BleachBypassMode.full100.shortLabel, equals('100%'));

      expect(BleachBypassMode.none.defaultBeta, closeTo(0.0, 1e-4));
      expect(BleachBypassMode.subtle25.defaultBeta, closeTo(0.25, 1e-4));
      expect(BleachBypassMode.moderate50.defaultBeta, closeTo(0.50, 1e-4));
      expect(BleachBypassMode.full100.defaultBeta, closeTo(1.00, 1e-4));
    });

    test('InfraredMode enum codes, labels, and conversions', () {
      expect(InfraredMode.values.length, equals(4));
      expect(InfraredMode.none.code, equals(0));
      expect(InfraredMode.aerochromeEir.code, equals(1));
      expect(InfraredMode.woodEffectBw.code, equals(2));
      expect(InfraredMode.superColor590.code, equals(3));

      expect(InfraredMode.fromCode(0), equals(InfraredMode.none));
      expect(InfraredMode.fromCode(1), equals(InfraredMode.aerochromeEir));
      expect(InfraredMode.fromCode(2), equals(InfraredMode.woodEffectBw));
      expect(InfraredMode.fromCode(3), equals(InfraredMode.superColor590));
      expect(InfraredMode.fromCode(-1), equals(InfraredMode.none));
      expect(InfraredMode.fromCode(99), equals(InfraredMode.none));

      expect(InfraredMode.none.shortLabel, equals('Off'));
      expect(InfraredMode.aerochromeEir.shortLabel, equals('False Color'));
      expect(InfraredMode.woodEffectBw.shortLabel, equals('Wood'));
      expect(InfraredMode.superColor590.shortLabel, equals('590 nm'));

      expect(InfraredMode.none.tag, equals('VIS'));
      expect(InfraredMode.aerochromeEir.tag, equals('EIR'));
      expect(InfraredMode.woodEffectBw.tag, equals('WOOD'));
      expect(InfraredMode.superColor590.tag, equals('IR-590'));
    });
  });

  group('FilmRecipe Extensions for Emulsion Simulation', () {
    test('Recipe copyWith and mutator extensions', () {
      const bridge = FilmicBridgeService();
      final defaultRecipe = bridge.defaultRecipe();

      expect(
        defaultRecipe.typedBleachBypassMode,
        equals(BleachBypassMode.none),
      );
      expect(defaultRecipe.bleachBypassIntensity, closeTo(0.0, 1e-4));
      expect(defaultRecipe.typedInfraredMode, equals(InfraredMode.none));
      expect(defaultRecipe.infraredIntensity, closeTo(0.0, 1e-4));

      final withBb = defaultRecipe
          .withBleachBypassMode(BleachBypassMode.moderate50)
          .withBleachBypassIntensity(0.65);
      expect(
        withBb.bleachBypassMode,
        equals(BleachBypassMode.moderate50.toRust()),
      );
      expect(withBb.typedBleachBypassMode, equals(BleachBypassMode.moderate50));
      expect(withBb.bleachBypassIntensity, closeTo(0.65, 1e-4));
      expect(withBb.effectiveBleachBypassBeta, closeTo(0.325, 1e-4));

      // Named mode without explicit intensity seeds 1.0 (no beta^2 squaring).
      final seededSubtle = defaultRecipe.withBleachBypassMode(
        BleachBypassMode.subtle25,
      );
      expect(seededSubtle.bleachBypassIntensity, closeTo(1.0, 1e-4));
      expect(seededSubtle.effectiveBleachBypassBeta, closeTo(0.25, 1e-4));

      // Continuous slider helper writes (full100, beta) or (none, 0.0).
      final continuous = defaultRecipe.withBleachBypassAmount(0.42);
      expect(
        continuous.typedBleachBypassMode,
        equals(BleachBypassMode.full100),
      );
      expect(continuous.bleachBypassIntensity, closeTo(0.42, 1e-4));
      expect(continuous.effectiveBleachBypassBeta, closeTo(0.42, 1e-4));
      final cleared = continuous.withBleachBypassAmount(0.0);
      expect(cleared.typedBleachBypassMode, equals(BleachBypassMode.none));
      expect(cleared.bleachBypassIntensity, closeTo(0.0, 1e-4));

      final withIr = withBb
          .withInfraredMode(InfraredMode.aerochromeEir)
          .withInfraredIntensity(0.95);
      expect(withIr.infraredMode, equals(InfraredMode.aerochromeEir.toRust()));
      expect(withIr.typedInfraredMode, equals(InfraredMode.aerochromeEir));
      expect(withIr.infraredIntensity, closeTo(0.95, 1e-4));
    });
  });

  group('FilmicStudioController Emulsion State Transitions', () {
    testWidgets('cycles bleach bypass and infrared modes in controller', (
      tester,
    ) async {
      final locations = createTestStorageLocations();
      final container = ProviderContainer(
        overrides: <Override>[storageOverride(locations)],
      );
      addTearDown(container.dispose);

      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );

      // Verify cycling Bleach Bypass: none -> subtle25 -> moderate50 -> full100 -> none
      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .typedBleachBypassMode,
        equals(BleachBypassMode.none),
      );
      controller.cycleBleachBypassMode();
      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .typedBleachBypassMode,
        equals(BleachBypassMode.subtle25),
      );
      controller.cycleBleachBypassMode();
      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .typedBleachBypassMode,
        equals(BleachBypassMode.moderate50),
      );
      controller.cycleBleachBypassMode();
      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .typedBleachBypassMode,
        equals(BleachBypassMode.full100),
      );
      controller.cycleBleachBypassMode();
      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .typedBleachBypassMode,
        equals(BleachBypassMode.none),
      );

      // Verify cycling Infrared Mode: none -> aerochromeEir -> woodEffectBw -> superColor590 -> none
      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .typedInfraredMode,
        equals(InfraredMode.none),
      );
      controller.cycleInfraredMode();
      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .typedInfraredMode,
        equals(InfraredMode.aerochromeEir),
      );
      controller.cycleInfraredMode();
      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .typedInfraredMode,
        equals(InfraredMode.woodEffectBw),
      );
      controller.cycleInfraredMode();
      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .typedInfraredMode,
        equals(InfraredMode.superColor590),
      );
      controller.cycleInfraredMode();
      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .typedInfraredMode,
        equals(InfraredMode.none),
      );
    });
  });

  group('Viewfinder GTK Hardware Keyboard Shortcuts KeyI & KeyE', () {
    testWidgets('KeyI cycles infrared mode and KeyE cycles bleach bypass mode', (
      tester,
    ) async {
      await tester.binding.setSurfaceSize(const Size(430, 932));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final locations = createTestStorageLocations();
      await tester.pumpWidget(
        ProviderScope(
          overrides: <Override>[storageOverride(locations)],
          child: const FilmicCameraApp(),
        ),
      );
      await tester.pump();

      final element = tester.element(find.byType(FilmicCameraApp));
      final container = ProviderScope.containerOf(element);

      // Press KeyI to cycle infrared mode
      await tester.sendKeyEvent(LogicalKeyboardKey.keyI);
      await tester.pump();

      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .typedInfraredMode,
        equals(InfraredMode.aerochromeEir),
      );

      // Without a live viewfinder frame, the empty-camera plate hides floating filter strips.
      expect(
        find.byKey(const Key('infrared_filter_glass_strip')),
        findsNothing,
      );

      // Once a live viewfinder frame is active, _InfraredFilterGlassStrip appears in the bottom deck.
      container
          .read(filmicStudioControllerProvider.notifier)
          .selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);
      await tester.pump();

      expect(
        find.byKey(const Key('infrared_filter_glass_strip')),
        findsOneWidget,
      );

      // Tap the WOOD mode chip on the glass strip
      final woodChip = find.byKey(const Key('ir_mode_chip_woodEffectBw'));
      expect(woodChip, findsOneWidget);
      await tester.tap(woodChip);
      await tester.pump();

      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .typedInfraredMode,
        equals(InfraredMode.woodEffectBw),
      );

      // Press KeyE to cycle bleach bypass mode
      await tester.sendKeyEvent(LogicalKeyboardKey.keyE);
      await tester.pump();

      expect(
        container
            .read(filmicStudioControllerProvider)
            .activeRecipe
            .typedBleachBypassMode,
        equals(BleachBypassMode.subtle25),
      );
    });
  });

  group('Film Lab UI Controls for Bleach Bypass & Infrared', () {
    testWidgets(
      'renders continuous Bleach Bypass slider and Infrared chips in Chemistry panel',
      (tester) async {
        await tester.binding.setSurfaceSize(const Size(430, 932));
        addTearDown(() => tester.binding.setSurfaceSize(null));

        final locations = createTestStorageLocations();
        await tester.pumpWidget(
          ProviderScope(
            overrides: <Override>[storageOverride(locations)],
            child: const FilmicCameraApp(),
          ),
        );
        await tester.pump();

        final element = tester.element(find.byType(FilmicCameraApp));
        final container = ProviderScope.containerOf(element);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        // 1. Film Lab -> Chemistry Panel (Bleach Bypass + Infrared consolidated in S59.3)
        controller.selectWorkspace(WorkspaceTab.filmLab);
        await tester.pumpAndSettle();

        controller.selectFilmLabSection(FilmLabSection.splitToning);
        await tester.pumpAndSettle();

        // Discrete chips were replaced by a single continuous 0%..100% slider.
        expect(
          find.byKey(
            FilmicFilmLabKeys.bleachBypassChip(
              BleachBypassMode.moderate50.label,
            ),
          ),
          findsNothing,
        );
        final bbDialFinder = find.byWidgetPredicate(
          (w) =>
              w is TactileDialRow &&
              w.dialKey == FilmicFilmLabKeys.chemistryDialBleachBypass,
        );
        expect(bbDialFinder, findsOneWidget);
        await tester.ensureVisible(bbDialFinder);
        await tester.pumpAndSettle();

        // Legacy recipe (moderate50, 0.50) displays truthful effective beta = 0.25.
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .withBleachBypassMode(BleachBypassMode.moderate50)
              .withBleachBypassIntensity(0.50),
        );
        await tester.pump();
        expect(
          tester.widget<TactileDialRow>(bbDialFinder).value,
          closeTo(0.25, 1e-4),
        );

        // Adjusting the slider writes (full100, beta) without squaring beta.
        tester.widget<TactileDialRow>(bbDialFinder).onChanged(0.50);
        await tester.pump();
        final updated = container
            .read(filmicStudioControllerProvider)
            .activeRecipe;
        expect(updated.typedBleachBypassMode, equals(BleachBypassMode.full100));
        expect(updated.bleachBypassIntensity, closeTo(0.50, 1e-4));
        expect(updated.effectiveBleachBypassBeta, closeTo(0.50, 1e-4));

        // Cross Process shows 'Rich Dye' (not 'Slide') and hides legacy 'Portrait' by default.
        expect(CrossProcessMode.colorChrome.shortLabel, equals('Rich Dye'));
        expect(
          find.byKey(
            FilmicFilmLabKeys.crossProcessChip(
              CrossProcessMode.lumaSkinPro.label,
            ),
          ),
          findsNothing,
        );
        // Loading a legacy recipe with lumaSkinPro still surfaces the chip so users can switch off.
        controller.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .withCrossProcessMode(CrossProcessMode.lumaSkinPro),
        );
        await tester.pump();
        expect(
          find.byKey(
            FilmicFilmLabKeys.crossProcessChip(
              CrossProcessMode.lumaSkinPro.label,
            ),
          ),
          findsOneWidget,
        );

        final specialFx = find.byKey(
          S92UiPolishKeys.chemistrySpecialEffectsDisclosure,
        );
        await tester.ensureVisible(specialFx);
        await tester.tap(specialFx);
        await tester.pumpAndSettle();

        final aerochromePill = find.byKey(
          const Key('ir_mode_pill_aerochromeEir'),
        );
        expect(aerochromePill, findsOneWidget);
        await tester.ensureVisible(aerochromePill);
        await tester.pumpAndSettle();
        await tester.tap(aerochromePill);
        await tester.pump();

        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .typedInfraredMode,
          equals(InfraredMode.aerochromeEir),
        );
      },
    );
  });
}
