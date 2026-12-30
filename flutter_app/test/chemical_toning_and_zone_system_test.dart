import 'package:filmic/main.dart';
import 'package:filmic/src/core/widgets/filmic_brass_tally.dart';
import 'package:filmic/src/features/film_lab/split_toning_panel.dart';
import 'package:filmic/src/features/film_lab/tone_curves_panel.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('Chemical Darkroom Toners & Ansel Adams 11-Zone Enums Unit Tests', () {
    test('ChemicalTonerType enum mapping, codes, tags, and accent colors', () {
      expect(ChemicalTonerType.fromCode(0), equals(ChemicalTonerType.none));
      expect(ChemicalTonerType.fromCode(1), equals(ChemicalTonerType.selenium));
      expect(ChemicalTonerType.fromCode(2), equals(ChemicalTonerType.sepia));
      expect(
        ChemicalTonerType.fromCode(3),
        equals(ChemicalTonerType.cyanotype),
      );
      expect(
        ChemicalTonerType.fromCode(4),
        equals(ChemicalTonerType.platinumPalladium),
      );
      expect(
        ChemicalTonerType.fromCode(5),
        equals(ChemicalTonerType.goldChloride),
      );
      // Fallback on invalid code
      expect(ChemicalTonerType.fromCode(99), equals(ChemicalTonerType.none));

      expect(ChemicalTonerType.selenium.tag, equals('SE'));
      expect(ChemicalTonerType.sepia.tag, equals('SEPIA'));
      expect(ChemicalTonerType.cyanotype.tag, equals('FE'));
      expect(ChemicalTonerType.platinumPalladium.tag, equals('PT/PD'));
      expect(ChemicalTonerType.goldChloride.tag, equals('AU'));

      expect(ChemicalTonerType.selenium.code, equals(1));
      expect(ChemicalTonerType.none.shortLabel, equals('Neutral'));
      expect(ChemicalTonerType.selenium.shortLabel, equals('Selenium'));
      expect(ChemicalTonerType.sepia.shortLabel, equals('Sepia'));
      expect(ChemicalTonerType.cyanotype.shortLabel, equals('Cyanotype'));
      expect(
        ChemicalTonerType.platinumPalladium.shortLabel,
        equals('Platinum'),
      );
      expect(ChemicalTonerType.goldChloride.shortLabel, equals('Gold'));
      expect(ChemicalTonerType.goldChloride.accentColor, isNotNull);
    });
  });

  group('FilmRecipe Sensitometry & Toning Extensions Tests', () {
    test('Sensitometry mutators correctly produce modified recipe copies', () {
      const bridge = FilmicBridgeService();
      final preset = bridge.presetForStock(FilmStockId.classicBw);
      final recipe = preset.recipe;

      final modified = recipe
          .withChemicalToner(ChemicalTonerType.selenium)
          .withTonerIntensity(0.85)
          .withTonerBalance(-0.25)
          .withHdGamma(1.45)
          .withHdToe(-0.20)
          .withHdShoulder(0.15);

      expect(modified.typedDarkroomToner, equals(ChemicalTonerType.selenium));
      expect(
        modified.darkroomToner,
        equals(ChemicalTonerType.selenium.toRust()),
      );
      expect(modified.tonerIntensity, closeTo(0.85, 1e-4));
      expect(modified.tonerBalance, closeTo(-0.25, 1e-4));
      expect(modified.hdGamma, closeTo(1.45, 1e-4));
      expect(modified.hdToe, closeTo(-0.20, 1e-4));
      expect(modified.hdShoulder, closeTo(0.15, 1e-4));
    });
  });

  group('FilmicStudioController Sensitometry State Tests', () {
    test(
      'Controller mutates sensitometry and chemical toning parameters',
      () async {
        final container = createTestContainer();

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .typedDarkroomToner,
          equals(ChemicalTonerType.none),
        );

        // 1. Select Selenium
        controller.setChemicalToner(ChemicalTonerType.selenium);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .typedDarkroomToner,
          equals(ChemicalTonerType.selenium),
        );

        // 2. Set Toner Intensity & Balance
        controller.setTonerIntensity(0.75);
        controller.setTonerBalance(0.40);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .tonerIntensity,
          closeTo(0.75, 1e-4),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .tonerBalance,
          closeTo(0.40, 1e-4),
        );

        // 3. Set H&D Gamma, Toe, Shoulder
        controller.setHdGamma(1.60);
        controller.setHdToe(0.30);
        controller.setHdShoulder(-0.10);
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.hdGamma,
          closeTo(1.60, 1e-4),
        );
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.hdToe,
          closeTo(0.30, 1e-4),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .hdShoulder,
          closeTo(-0.10, 1e-4),
        );

        // 4. Cycle Toner
        controller.cycleChemicalToner();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .typedDarkroomToner,
          equals(ChemicalTonerType.sepia),
        );

        // 5. Reset Sensitometry & Toning
        controller.resetSensitometryAndToning();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .typedDarkroomToner,
          equals(ChemicalTonerType.none),
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .tonerIntensity,
          closeTo(0.0, 1e-4),
        );
        expect(
          container.read(filmicStudioControllerProvider).activeRecipe.hdGamma,
          closeTo(1.0, 1e-4),
        );
      },
    );
  });

  group('ToneCurvesPanel Widget & Sensitometry UI Tests', () {
    testWidgets(
      'Renders ToneCurvesPanel, selects toner pills, and updates recipe',
      (tester) async {
        const bridge = FilmicBridgeService();
        final preset = bridge.presetForStock(FilmStockId.classicBw);
        final curveSamples = bridge.evaluateToneCurves(preset.recipe);
        var currentRecipe = preset.recipe;

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SingleChildScrollView(
                child: StatefulBuilder(
                  builder: (context, setState) {
                    return ToneCurvesPanel(
                      recipe: currentRecipe,
                      curveSamples: curveSamples,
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

        // Verify Sensitometry dials exist in ToneCurvesPanel
        expect(find.text('Gamma'), findsOneWidget);
        expect(find.text('Toe Softness'), findsOneWidget);
        expect(find.text('Shoulder Roll'), findsOneWidget);

        // Verify Chemical Darkroom Toners live cleanly in SplitToningPanel (Chemistry tab)
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SingleChildScrollView(
                child: StatefulBuilder(
                  builder: (context, setState) {
                    return SplitToningPanel(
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

        expect(find.text('TONERS'), findsOneWidget);
        expect(
          find.descendant(
            of: find.byKey(
              FilmicFilmLabKeys.chemicalTonerChip(ChemicalTonerType.none.name),
            ),
            matching: find.text('Neutral'),
          ),
          findsOneWidget,
        );
        expect(find.text('Selenium'), findsOneWidget);
        expect(find.text('Sepia'), findsOneWidget);
        expect(find.text('Cyanotype'), findsOneWidget);
        expect(find.text('Platinum'), findsOneWidget);
        expect(find.text('Gold'), findsOneWidget);

        // Tap on Cyanotype chip and verify calm borderless FilmicBrassTally activation.
        await tester.tap(find.text('Cyanotype'));
        await tester.pumpAndSettle();

        expect(
          currentRecipe.typedDarkroomToner,
          equals(ChemicalTonerType.cyanotype),
        );
        final activeTally = tester.widget<FilmicBrassTally>(
          find.descendant(
            of: find.byKey(const Key('chemical_toner_chip_cyanotype')),
            matching: find.byType(FilmicBrassTally),
          ),
        );
        expect(activeTally.isActive, isTrue);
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
        final preset = bridge.presetForStock(FilmStockId.classicBw);
        final curveSamples = bridge.evaluateToneCurves(preset.recipe);
        final recipeWithToner = preset.recipe.withChemicalToner(
          ChemicalTonerType.selenium,
        );

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SingleChildScrollView(
                child: ToneCurvesPanel(
                  recipe: recipeWithToner,
                  curveSamples: curveSamples,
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
