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

  group('Anamorphic Desqueeze & Framing Enums Unit Tests', () {
    test('AnamorphicDesqueezeFactor enum mapping, factors, and labels', () {
      expect(
        AnamorphicDesqueezeFactor.fromCode(0),
        equals(AnamorphicDesqueezeFactor.spherical1_0x),
      );
      expect(
        AnamorphicDesqueezeFactor.fromCode(1),
        equals(AnamorphicDesqueezeFactor.desqueeze1_25x),
      );
      expect(
        AnamorphicDesqueezeFactor.fromCode(2),
        equals(AnamorphicDesqueezeFactor.desqueeze1_33x),
      );
      expect(
        AnamorphicDesqueezeFactor.fromCode(3),
        equals(AnamorphicDesqueezeFactor.desqueeze1_50x),
      );
      expect(
        AnamorphicDesqueezeFactor.fromCode(4),
        equals(AnamorphicDesqueezeFactor.desqueeze1_60x),
      );
      expect(
        AnamorphicDesqueezeFactor.fromCode(5),
        equals(AnamorphicDesqueezeFactor.desqueeze1_80x),
      );
      expect(
        AnamorphicDesqueezeFactor.fromCode(6),
        equals(AnamorphicDesqueezeFactor.desqueeze2_00x),
      );
      // Fallback on invalid code
      expect(
        AnamorphicDesqueezeFactor.fromCode(99),
        equals(AnamorphicDesqueezeFactor.spherical1_0x),
      );

      expect(
        AnamorphicDesqueezeFactor.desqueeze1_33x.factor,
        closeTo(1.3333334, 1e-4),
      );
      expect(
        AnamorphicDesqueezeFactor.desqueeze1_33x.shortLabel,
        equals('1.33x'),
      );
      expect(
        AnamorphicDesqueezeFactor.desqueeze2_00x.shortLabel,
        equals('2.00x'),
      );
    });

    test('FramingAspectRatio enum mapping, targetAspect, and labels', () {
      expect(
        FramingAspectRatio.fromCode(0),
        equals(FramingAspectRatio.openGate),
      );
      expect(
        FramingAspectRatio.fromCode(1),
        equals(FramingAspectRatio.ratio16x9),
      );
      expect(
        FramingAspectRatio.fromCode(2),
        equals(FramingAspectRatio.ratio1_85x1),
      );
      expect(
        FramingAspectRatio.fromCode(3),
        equals(FramingAspectRatio.ratio2_35x1),
      );
      expect(
        FramingAspectRatio.fromCode(4),
        equals(FramingAspectRatio.ratio2_39x1),
      );
      expect(
        FramingAspectRatio.fromCode(5),
        equals(FramingAspectRatio.ratio2_76x1),
      );
      expect(
        FramingAspectRatio.fromCode(6),
        equals(FramingAspectRatio.ratio1_66x1),
      );
      expect(
        FramingAspectRatio.fromCode(7),
        equals(FramingAspectRatio.ratio1_375x1),
      );
      expect(
        FramingAspectRatio.fromCode(8),
        equals(FramingAspectRatio.ratio1x1),
      );
      expect(
        FramingAspectRatio.fromCode(9),
        equals(FramingAspectRatio.ratio4x5),
      );
      expect(
        FramingAspectRatio.fromCode(10),
        equals(FramingAspectRatio.ratio65x24),
      );
      expect(
        FramingAspectRatio.fromCode(11),
        equals(FramingAspectRatio.ratio3x2),
      );
      expect(
        FramingAspectRatio.fromCode(12),
        equals(FramingAspectRatio.ratio4x3),
      );
      // Fallback on invalid code
      expect(
        FramingAspectRatio.fromCode(42),
        equals(FramingAspectRatio.openGate),
      );

      expect(FramingAspectRatio.openGate.targetAspect, equals(0.0));
      expect(FramingAspectRatio.ratio2_39x1.targetAspect, closeTo(2.39, 1e-3));
      expect(FramingAspectRatio.ratio2_76x1.targetAspect, closeTo(2.76, 1e-3));
      expect(FramingAspectRatio.ratio1x1.targetAspect, closeTo(1.0, 1e-3));
      expect(FramingAspectRatio.ratio4x5.targetAspect, closeTo(0.80, 1e-3));
      expect(FramingAspectRatio.ratio2_39x1.shortLabel, equals('2.39'));
    });

    test('FramingMaskOpacity enum mapping and alpha', () {
      expect(
        FramingMaskOpacity.fromCode(0),
        equals(FramingMaskOpacity.solid100),
      );
      expect(
        FramingMaskOpacity.fromCode(1),
        equals(FramingMaskOpacity.matte75),
      );
      expect(
        FramingMaskOpacity.fromCode(2),
        equals(FramingMaskOpacity.matte50),
      );
      expect(
        FramingMaskOpacity.fromCode(3),
        equals(FramingMaskOpacity.linesOnly),
      );
      // Fallback on invalid code
      expect(
        FramingMaskOpacity.fromCode(99),
        equals(FramingMaskOpacity.solid100),
      );

      expect(FramingMaskOpacity.solid100.alpha, equals(1.0));
      expect(FramingMaskOpacity.matte75.alpha, closeTo(0.75, 1e-4));
      expect(FramingMaskOpacity.matte50.alpha, closeTo(0.50, 1e-4));
      expect(FramingMaskOpacity.linesOnly.alpha, equals(0.0));
    });
  });

  group('FilmRecipe Optical Extensions & CopyWith Tests', () {
    test('Extension getters decode typed enums correctly', () {
      const bridge = FilmicBridgeService();
      final preset = bridge.presetForStock(FilmStockId.chrome64);
      final recipe = preset.recipe;

      final modified = recipe.copyWith(
        desqueezeRatio: AnamorphicDesqueezeFactor.desqueeze1_33x.toRust(),
        framingMask: FramingAspectRatio.ratio2_39x1.toRust(),
        framingMaskMode: FramingMaskOpacity.matte75.toRust(),
        lensDistortionK2: -0.045,
      );

      expect(
        modified.typedDesqueezeRatio,
        equals(AnamorphicDesqueezeFactor.desqueeze1_33x),
      );
      expect(modified.typedFramingMask, equals(FramingAspectRatio.ratio2_39x1));
      expect(modified.typedFramingMaskMode, equals(FramingMaskOpacity.matte75));
      expect(modified.lensDistortionK2, closeTo(-0.045, 1e-4));
    });
  });

  group('FilmicStudioController Optical Mutator Tests', () {
    test(
      'Controller mutators update activeRecipe and cycling wraps correctly',
      () async {
        final container = createTestContainer();
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await selectCalibrationBench(container);

        // Set Desqueeze
        controller.setAnamorphicDesqueeze(
          AnamorphicDesqueezeFactor.desqueeze1_50x,
        );
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .typedDesqueezeRatio,
          equals(AnamorphicDesqueezeFactor.desqueeze1_50x),
        );

        // Cycle Desqueeze
        controller.cycleAnamorphicDesqueeze();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .typedDesqueezeRatio,
          equals(AnamorphicDesqueezeFactor.desqueeze1_60x),
        );

        // Set Framing Aspect Ratio
        controller.setFramingAspectRatio(FramingAspectRatio.ratio2_76x1);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .typedFramingMask,
          equals(FramingAspectRatio.ratio2_76x1),
        );

        // Cycle Framing Aspect Ratio
        controller.cycleFramingAspectRatio();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .typedFramingMask,
          equals(FramingAspectRatio.ratio1_66x1),
        );

        // Set Framing Mask Opacity
        controller.setFramingMaskOpacity(FramingMaskOpacity.matte50);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .typedFramingMaskMode,
          equals(FramingMaskOpacity.matte50),
        );

        // Cycle Framing Mask Opacity
        controller.cycleFramingMaskOpacity();
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .typedFramingMaskMode,
          equals(FramingMaskOpacity.linesOnly),
        );

        // Set lens distortion k2 and clamp bounds [-0.5, 0.5]
        controller.setLensDistortionK2(-0.25);
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .lensDistortionK2,
          closeTo(-0.25, 1e-4),
        );
        controller.setLensDistortionK2(0.99); // Clamped to 0.5
        expect(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .lensDistortionK2,
          closeTo(0.5, 1e-4),
        );
      },
    );
  });

  group('GrainAndOpticsPanel Anamorphic & Framing UI Tests', () {
    testWidgets('Renders Anamorphic and Framing selectors and updates recipe', (
      tester,
    ) async {
      tester.view.physicalSize = const Size(800, 1600);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(() {
        tester.view.resetPhysicalSize();
        tester.view.resetDevicePixelRatio();
      });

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

      // Verify Anamorphic Desqueeze pills exist and can be selected
      final desqueeze133Pill = find.byKey(
        const Key('desqueeze_pill_desqueeze1_33x'),
      );
      expect(desqueeze133Pill, findsOneWidget);
      await tester.ensureVisible(desqueeze133Pill);
      await tester.pumpAndSettle();
      await tester.tap(desqueeze133Pill);
      await tester.pumpAndSettle();
      expect(
        currentRecipe.typedDesqueezeRatio,
        equals(AnamorphicDesqueezeFactor.desqueeze1_33x),
      );

      // Verify Framing Aspect Ratio pills exist and can be selected
      final scope239Pill = find.byKey(
        const Key('framing_aspect_pill_ratio2_39x1'),
      );
      expect(scope239Pill, findsOneWidget);
      await tester.ensureVisible(scope239Pill);
      await tester.pumpAndSettle();
      await tester.tap(scope239Pill);
      await tester.pumpAndSettle();
      expect(
        currentRecipe.typedFramingMask,
        equals(FramingAspectRatio.ratio2_39x1),
      );

      // Verify redundant Framing Mask Opacity pills are decluttered from UI
      expect(
        find.byKey(const Key('framing_opacity_pill_matte50')),
        findsNothing,
      );

      // Verify Distortion k1 / k2 Vernier dials exist
      expect(find.byKey(const Key('optic_dial_distortion_k1')), findsOneWidget);
      expect(find.byKey(const Key('optic_dial_distortion_k2')), findsOneWidget);
    });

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
