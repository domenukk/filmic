import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_panel.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Optics & Flare Models and Enums Unit Tests', () {
    test('FlareAnamorphicTint enum mapping and colors', () {
      expect(
        FlareAnamorphicTint.fromCode(0),
        equals(FlareAnamorphicTint.cookeBlue),
      );
      expect(
        FlareAnamorphicTint.fromCode(1),
        equals(FlareAnamorphicTint.vintageAmber),
      );
      expect(
        FlareAnamorphicTint.fromCode(2),
        equals(FlareAnamorphicTint.magentaSciFi),
      );
      expect(
        FlareAnamorphicTint.fromCode(3),
        equals(FlareAnamorphicTint.neutralWhite),
      );
      // Fallback on invalid code
      expect(
        FlareAnamorphicTint.fromCode(99),
        equals(FlareAnamorphicTint.cookeBlue),
      );

      expect(FlareAnamorphicTint.cookeBlue.code, equals(0));
      expect(FlareAnamorphicTint.vintageAmber.code, equals(1));
      expect(FlareAnamorphicTint.magentaSciFi.code, equals(2));
      expect(FlareAnamorphicTint.neutralWhite.code, equals(3));
    });

    test('ApertureBladeCount enum starburst ray counts and blade mappings', () {
      expect(
        ApertureBladeCount.fromBladeCount(0),
        equals(ApertureBladeCount.circular),
      );
      expect(
        ApertureBladeCount.fromBladeCount(5),
        equals(ApertureBladeCount.blades5),
      );
      expect(
        ApertureBladeCount.fromBladeCount(6),
        equals(ApertureBladeCount.blades6),
      );
      expect(
        ApertureBladeCount.fromBladeCount(7),
        equals(ApertureBladeCount.blades7),
      );
      expect(
        ApertureBladeCount.fromBladeCount(8),
        equals(ApertureBladeCount.blades8),
      );
      expect(
        ApertureBladeCount.fromBladeCount(9),
        equals(ApertureBladeCount.blades9),
      );
      // Fallback on unknown blade count
      expect(
        ApertureBladeCount.fromBladeCount(4),
        equals(ApertureBladeCount.circular),
      );

      // Starburst ray count invariants: 2N if odd, N if even, 0 if circular
      expect(ApertureBladeCount.circular.starburstRayCount, equals(0));
      expect(ApertureBladeCount.blades5.starburstRayCount, equals(10));
      expect(ApertureBladeCount.blades6.starburstRayCount, equals(6));
      expect(ApertureBladeCount.blades7.starburstRayCount, equals(14));
      expect(ApertureBladeCount.blades8.starburstRayCount, equals(8));
      expect(ApertureBladeCount.blades9.starburstRayCount, equals(18));
    });

    test('FilmRecipe typed accessors and copyWith for optical parameters', () {
      const bridge = FilmicBridgeService();
      final defaultPreset = bridge.presetForStock(FilmStockId.chrome64);
      final recipe = defaultPreset.recipe;

      expect(
        recipe.typedFlareStreakTint,
        equals(FlareAnamorphicTint.cookeBlue),
      );
      expect(recipe.typedApertureBlades, equals(ApertureBladeCount.circular));

      final modified = recipe.copyWith(
        flareAnamorphicStreak: 0.65,
        flareStreakTint: FlareAnamorphicTint.vintageAmber.toRust(),
        flareGhostIntensity: 0.40,
        spectralDispersionAmount: 0.50,
        apertureBlades: ApertureBladeCount.blades7.toRust(),
      );

      expect(modified.flareAnamorphicStreak, closeTo(0.65, 1e-4));
      expect(
        modified.typedFlareStreakTint,
        equals(FlareAnamorphicTint.vintageAmber),
      );
      expect(modified.flareGhostIntensity, closeTo(0.40, 1e-4));
      expect(modified.spectralDispersionAmount, closeTo(0.50, 1e-4));
      expect(modified.typedApertureBlades, equals(ApertureBladeCount.blades7));
    });
  });

  group('FilmicStudioController Optical Mutator Tests', () {
    test(
      'Optical controller mutators update activeRecipe and clamp bounds',
      () async {
        final container = createTestContainer();
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        // Anamorphic Streak
        controller.setAnamorphicStreak(0.75);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .flareAnamorphicStreak,
          closeTo(0.75, 1e-4),
        );

        // Clamping anamorphic streak > 1.0 to 1.0
        controller.setAnamorphicStreak(1.5);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .flareAnamorphicStreak,
          closeTo(1.0, 1e-4),
        );

        // Streak Tint
        controller.setFlareAnamorphicTint(FlareAnamorphicTint.magentaSciFi);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .typedFlareStreakTint,
          equals(FlareAnamorphicTint.magentaSciFi),
        );

        // Iris Ghosts
        controller.setIrisGhosts(0.35);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .flareGhostIntensity,
          closeTo(0.35, 1e-4),
        );

        // Spectral Dispersion
        controller.setSpectralDispersion(0.42);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .spectralDispersionAmount,
          closeTo(0.42, 1e-4),
        );

        // Aperture Blade Count
        controller.setApertureBladeCount(ApertureBladeCount.blades6);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .typedApertureBlades,
          equals(ApertureBladeCount.blades6),
        );
      },
    );
  });

  group('GrainAndOpticsPanel Widget Tests', () {
    testWidgets(
      'Renders all sub-sections and updates optical parameters via UI',
      (tester) async {
        const bridge = FilmicBridgeService();
        final preset = bridge.presetForStock(FilmStockId.chrome64);
        var currentRecipe = preset.recipe;

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SingleChildScrollView(
                child: StatefulBuilder(
                  builder: (context, setState) {
                    return GrainAndOpticsPanel(
                      recipe: currentRecipe,
                      onUpdateRecipe: (updated) {
                        setState(() {
                          currentRecipe = updated;
                        });
                      },
                    );
                  },
                ),
              ),
            ),
          ),
        );

        await tester.pumpAndSettle();

        // Verify Film Format gauge chips exist and can be tapped
        final super8Gauge = find.byKey(const Key('film_format_gauge_super8'));
        expect(super8Gauge, findsOneWidget);
        await tester.ensureVisible(super8Gauge);
        await tester.tap(super8Gauge);
        await tester.pumpAndSettle();
        expect(
          currentRecipe.typedFilmFormatGauge,
          equals(FilmFormatGaugeOption.super8),
        );

        // Verify Flare & Sunstars disclosure opens cleanly and chips can be selected
        final flareDisclosure = find.byKey(
          S92UiPolishKeys.opticsFlareDisclosure,
        );
        await tester.ensureVisible(flareDisclosure);
        await tester.tap(flareDisclosure);
        await tester.pumpAndSettle();
        final amberTintChip = find.byKey(const Key('flare_tint_vintageAmber'));
        expect(amberTintChip, findsOneWidget);
        await tester.ensureVisible(amberTintChip);
        await tester.tap(amberTintChip);
        await tester.pumpAndSettle();
        expect(
          currentRecipe.typedFlareStreakTint,
          equals(FlareAnamorphicTint.vintageAmber),
        );

        // Verify Aperture blade chips exist and can be selected
        final blades8Chip = find.byKey(const Key('aperture_blades_blades8'));
        expect(blades8Chip, findsOneWidget);
        await tester.ensureVisible(blades8Chip);
        await tester.tap(blades8Chip);
        await tester.pumpAndSettle();
        expect(
          currentRecipe.typedApertureBlades,
          equals(ApertureBladeCount.blades8),
        );

        // Verify optical dials exist
        expect(
          find.byKey(const Key('optic_dial_anamorphic_streak')),
          findsOneWidget,
        );
        expect(find.byKey(const Key('optic_dial_iris_ghosts')), findsOneWidget);
        expect(
          find.byKey(const Key('optic_dial_spectral_dispersion')),
          findsOneWidget,
        );
      },
    );

    testWidgets(
      'Renders cleanly on narrow 360dp phone viewport without overflow',
      (tester) async {
        tester.view.physicalSize = const Size(360, 800);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(() {
          tester.view.resetPhysicalSize();
          tester.view.resetDevicePixelRatio();
        });

        const bridge = FilmicBridgeService();
        final preset = bridge.presetForStock(FilmStockId.chrome64);

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SingleChildScrollView(
                child: GrainAndOpticsPanel(
                  recipe: preset.recipe,
                  onUpdateRecipe: (_) {},
                ),
              ),
            ),
          ),
        );

        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
      },
    );
  });
}
