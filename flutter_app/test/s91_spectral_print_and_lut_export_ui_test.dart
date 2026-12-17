import 'package:filmic/src/core/constants/s79_grading_constants.dart';
import 'package:filmic/src/core/constants/s91_lut_and_spectral_constants.dart';
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import 'package:filmic/src/features/film_lab/optical_mist_and_grad_nd_section.dart';
import 'package:filmic/src/features/film_lab/pro_lut_export_sheet.dart';
import 'package:filmic/src/features/film_lab/raw_sensor_panel.dart';
import 'package:filmic/src/features/film_lab/spectral_filter_and_emulsion_section.dart';
import 'package:filmic/src/rust/api/lut_export.dart';
import 'package:filmic/src/rust/color_science/aces_cct.dart';
import 'package:filmic/src/rust/color_science/working_space.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

Widget _wrapNarrowDock(
  Widget child, {
  double width = 248.0,
  double height = 680.0,
}) {
  return MaterialApp(
    theme: ThemeData.dark(),
    home: Scaffold(
      body: SizedBox(
        width: width,
        height: height,
        child: SingleChildScrollView(child: child),
      ),
    ),
  );
}

void _expectZeroFourSidedBorders(WidgetTester tester, Finder root) {
  final boxes = find.descendant(
    of: root,
    matching: find.byWidgetPredicate(
      (w) => w is Container || w is DecoratedBox,
    ),
  );
  for (final element in boxes.evaluate()) {
    final dec = switch (element.widget) {
      final Container c => c.decoration,
      final DecoratedBox d => d.decoration,
      _ => null,
    };
    if (dec is BoxDecoration && dec.border is Border) {
      final b = dec.border! as Border;
      final isFourSided = b.top.style != BorderStyle.none &&
          b.right.style != BorderStyle.none &&
          b.bottom.style != BorderStyle.none &&
          b.left.style != BorderStyle.none;
      expect(isFourSided, isFalse, reason: 'Unexpected Border.all: $dec');
    }
  }
}

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  testWidgets(
    'SpectralEmulsionPrintEnlargerSection seeds spectralEnlargerConfig on spectral41BandCascade and exposes negative, paper, grade, and glare without overflow at 248dp',
    (tester) async {
      var recipe = const FilmicBridgeService()
          .defaultRecipe()
          .copyWith(name: 'Test Look');
      late StateSetter rebuildHost;

      await tester.pumpWidget(
        StatefulBuilder(
          builder: (context, setState) {
            rebuildHost = setState;
            return _wrapNarrowDock(
              SpectralEmulsionPrintEnlargerSection(
                recipe: recipe,
                onUpdateRecipe: (next) => setState(() => recipe = next),
              ),
            );
          },
        ),
      );
      expect(tester.takeException(), isNull);
      expect(recipe.spectralEnlargerConfig, isNull);

      // Tapping Spectral (41-band) must seed spectralEnlargerConfig immediately.
      final spectralPill = find.byKey(
        S79GradingKeys.spectralEmulsionModePill(
          SpectralEmulsionMode.spectral41BandCascade.name,
        ),
      );
      await tester.ensureVisible(spectralPill);
      await tester.tap(spectralPill);
      await tester.pumpAndSettle();

      expect(
        recipe.spectralEmulsionMode,
        SpectralEmulsionMode.spectral41BandCascade,
      );
      expect(recipe.spectralEnlargerConfig, isNotNull);
      expect(
        find.byKey(S91LutAndSpectralKeys.enlargerPaperContrastDial),
        findsOneWidget,
      );
      expect(
        find.byKey(S91LutAndSpectralKeys.enlargerPrintGlareDial),
        findsOneWidget,
      );
      // Bespoke SVG hairline icons are mounted on mode, negative, and paper pills.
      expect(find.byType(FilmicHairlineSvgGlyph), findsWidgets);

      // Select Portrait Soft Neg and Warm Fiber Paper.
      final portraitNeg = find.byKey(
        S91LutAndSpectralKeys.negativeProfilePill(
          NegativeEmulsionProfile.portraitSoftNeg.name,
        ),
      );
      await tester.ensureVisible(portraitNeg);
      await tester.tap(portraitNeg);
      await tester.pumpAndSettle();
      expect(
        recipe.spectralEnlargerConfig!.negativeProfile,
        NegativeEmulsionProfile.portraitSoftNeg,
      );
      expect(
        recipe.spectralEmulsionMode,
        SpectralEmulsionMode.spectral41BandCascade,
      );

      final warmFiber = find.byKey(
        S91LutAndSpectralKeys.printPaperPill(
          PrintPaperProfile.warmFiberPrint.name,
        ),
      );
      await tester.ensureVisible(warmFiber);
      await tester.tap(warmFiber);
      await tester.pumpAndSettle();
      expect(
        recipe.spectralEnlargerConfig!.printPaper,
        PrintPaperProfile.warmFiberPrint,
      );

      // Switching to Direct Negative Scan hides Paper Glare.
      final directScan = find.byKey(
        S91LutAndSpectralKeys.printPaperPill(
          PrintPaperProfile.directNegativeScan.name,
        ),
      );
      await tester.ensureVisible(directScan);
      await tester.tap(directScan);
      await tester.pumpAndSettle();
      expect(
        recipe.spectralEnlargerConfig!.printPaper,
        PrintPaperProfile.directNegativeScan,
      );
      expect(
        find.byKey(S91LutAndSpectralKeys.enlargerPrintGlareDial),
        findsNothing,
      );
      expect(
        find.byKey(S91LutAndSpectralKeys.enlargerPaperContrastDial),
        findsOneWidget,
      );
      rebuildHost(() {});
      await tester.pump();
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'HalationMultiBounceControls exposes Highlight Boost dial and updates halationHighlightBoost cleanly at 248dp',
    (tester) async {
      var recipe = const FilmicBridgeService()
          .defaultRecipe()
          .copyWith(name: 'Night Halation', halationAmount: 0.6);
      await tester.pumpWidget(
        StatefulBuilder(
          builder: (context, setState) => _wrapNarrowDock(
            HalationMultiBounceControls(
              recipe: recipe,
              onUpdateRecipe: (next) => setState(() => recipe = next),
            ),
          ),
        ),
      );
      expect(tester.takeException(), isNull);
      final dial = find.byKey(S91LutAndSpectralKeys.halationHighlightBoostDial);
      expect(dial, findsOneWidget);

      await tester.drag(dial, const Offset(80.0, 0.0));
      await tester.pumpAndSettle();
      expect(recipe.halationHighlightBoost, greaterThan(0.0));
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'RawSensorPanel renders all 4 DirCouplerMode SVG pills without overflow at 248dp',
    (tester) async {
      var recipe = const FilmicBridgeService()
          .defaultRecipe()
          .copyWith(name: 'Slide Test');
      await tester.pumpWidget(
        StatefulBuilder(
          builder: (context, setState) => _wrapNarrowDock(
            RawSensorPanel(
              recipe: recipe,
              onUpdateRecipe: (next) => setState(() => recipe = next),
            ),
          ),
        ),
      );
      expect(tester.takeException(), isNull);
      final pipelineDisclosure =
          find.byKey(S92UiPolishKeys.sensorColorPipelineDisclosure);
      await tester.ensureVisible(pipelineDisclosure);
      await tester.tap(pipelineDisclosure);
      await tester.pumpAndSettle();
      for (final mode in DirCouplerMode.values) {
        expect(
          find.byKey(S79GradingKeys.dirCouplerModePill(mode.name)),
          findsOneWidget,
        );
      }
      final slidePill = find.byKey(
        S79GradingKeys.dirCouplerModePill(
          DirCouplerMode.positiveSlideComplement.name,
        ),
      );
      await tester.ensureVisible(slidePill);
      await tester.tap(slidePill);
      await tester.pumpAndSettle();
      expect(recipe.dirCouplerMode, DirCouplerMode.positiveSlideComplement);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'ProLutExportSheet toggles Hald levels, split <33 warning, V-Log header, SDR headroom, and renders QA badge',
    (tester) async {
      ProLutExportSelection? captured;
      await tester.pumpWidget(
        MaterialApp(
          theme: ThemeData.dark(),
          home: Scaffold(
            body: SizedBox(
              width: 360.0,
              height: 640.0,
              child: ProLutExportSheet(
                recipeTitle: 'Golden Cine',
                onExport: (sel) async {
                  captured = sel;
                  return const ExportedLutBundleOutcome(
                    primaryPath: '/tmp/golden_cine_ocio/config.ocio',
                    artifactRelativePaths: <String>[
                      'golden_cine_ocio/config.ocio',
                      'golden_cine_ocio/luts/golden_cine_negative.cube',
                      'golden_cine_ocio/luts/golden_cine_print.cube',
                    ],
                    summary: 'Exported OCIO v2 split 33³ bundle',
                    qa: FrbLutExportQaSummary(
                      dimension: 33,
                      negativeJacobianCells: 0,
                      neutralReversals: 0,
                      maxSecondDiff: 0.04,
                      meanDeltaE00: 0.14,
                      p99DeltaE00: 0.62,
                      maxDeltaE00: 0.78,
                      lowSplitDimensionWarning: false,
                    ),
                  );
                },
              ),
            ),
          ),
        ),
      );
      expect(tester.takeException(), isNull);
      _expectZeroFourSidedBorders(
        tester,
        find.byKey(S91LutAndSpectralKeys.proLutExportSheet),
      );

      // Hald PNG16 swaps lattice size chips for Hald level chips.
      await tester.tap(
        find.byKey(
          S91LutAndSpectralKeys.proLutFormatChip(
            FrbLutExportFormat.haldPng16.name,
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(S91LutAndSpectralKeys.proLutHaldLevelChip(8)),
        findsOneWidget,
      );
      expect(
        find.byKey(S91LutAndSpectralKeys.proLutDimensionChip(33)),
        findsNothing,
      );

      // Panasonic V-Log + .cube exposes the V-Log real-time camera header toggle.
      await tester.tap(
        find.byKey(
          S91LutAndSpectralKeys.proLutFormatChip(FrbLutExportFormat.cube.name),
        ),
      );
      await tester.tap(
        find.byKey(
          S91LutAndSpectralKeys.proLutInputSpaceChip(
            LutInputSpace.panasonicVLog.name,
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(S91LutAndSpectralKeys.proLutLumixHeaderToggle),
        findsOneWidget,
      );

      // sRGB exposes the SDR Headroom dial.
      await tester.tap(
        find.byKey(
          S91LutAndSpectralKeys.proLutInputSpaceChip(LutInputSpace.srgb.name),
        ),
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(S91LutAndSpectralKeys.proLutSdrHeadroomDial),
        findsOneWidget,
      );
      expect(
        find.byKey(S91LutAndSpectralKeys.proLutLumixHeaderToggle),
        findsNothing,
      );

      // Split topology at 17³ displays precision warning; 33³ hides it.
      await tester.tap(
        find.byKey(
          S91LutAndSpectralKeys.proLutFormatChip(
            FrbLutExportFormat.ocioV2SplitNegPrint.name,
          ),
        ),
      );
      await tester.tap(
        find.byKey(S91LutAndSpectralKeys.proLutDimensionChip(17)),
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(S91LutAndSpectralKeys.proLutSplitDimWarning),
        findsOneWidget,
      );
      await tester.tap(
        find.byKey(S91LutAndSpectralKeys.proLutDimensionChip(33)),
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(S91LutAndSpectralKeys.proLutSplitDimWarning),
        findsNothing,
      );

      // Switch to ARRI LogC4 + Display P3 and submit.
      await tester.tap(
        find.byKey(
          S91LutAndSpectralKeys.proLutInputSpaceChip(
            LutInputSpace.arriLogC4.name,
          ),
        ),
      );
      final displayP3Chip = find.byKey(
        S91LutAndSpectralKeys.proLutOutputSpaceChip(
          OutputColorSpace.displayP3.name,
        ),
      );
      await tester.ensureVisible(displayP3Chip);
      await tester.tap(displayP3Chip);
      await tester.pumpAndSettle();
      final submit = find.byKey(S91LutAndSpectralKeys.proLutSubmitButton);
      await tester.ensureVisible(submit);
      await tester.tap(submit);
      await tester.pumpAndSettle();

      expect(captured, isNotNull);
      expect(captured!.format, FrbLutExportFormat.ocioV2SplitNegPrint);
      expect(captured!.inputSpace, LutInputSpace.arriLogC4);
      expect(captured!.outputSpace, OutputColorSpace.displayP3);
      expect(captured!.dimension, 33);
      expect(captured!.runQa, isTrue);
      expect(
        find.byKey(S91LutAndSpectralKeys.proLutQaBadge),
        findsOneWidget,
      );
      expect(find.textContaining('0.14 avg'), findsOneWidget);
      expect(find.textContaining('(+2)'), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );
}
