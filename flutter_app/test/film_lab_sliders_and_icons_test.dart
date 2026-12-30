import 'dart:typed_data';

import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/widgets/filmic_dial_parameter_vector_icons.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_panel.dart';
import 'package:filmic/src/features/film_lab/raw_sensor_panel.dart';
import 'package:filmic/src/features/film_lab/tone_curves_panel.dart';
import 'package:filmic/src/features/viewfinder/roll_thumbnail_button.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/rust/recipe.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  test(
    'DialParameterIconKind assigns dedicated glyphs across all Film Lab dials',
    () {
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.opticsHighlightHeadroomDialLabel,
        ),
        equals(DialParameterIconKind.headroom),
      );
      expect(
        DialParameterIconKind.fromLabel(FilmicFilmLabStrings.rawLocalToneLabel),
        equals(DialParameterIconKind.localTone),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.opticsDiffusionLabel,
        ),
        equals(DialParameterIconKind.atmosphere),
      );
      expect(
        DialParameterIconKind.fromLabel(FilmicFilmLabStrings.opticsDehazeLabel),
        equals(DialParameterIconKind.dehaze),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.opticsDefringeLabel,
        ),
        equals(DialParameterIconKind.lensPrism),
      );
      expect(
        DialParameterIconKind.fromLabel(FilmicFilmLabStrings.opticsMoireLabel),
        equals(DialParameterIconKind.moire),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.opticsAberrationLabel,
        ),
        equals(DialParameterIconKind.chromaticAberration),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.opticsDispersionLabel,
        ),
        equals(DialParameterIconKind.dispersion),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.opticsDistortionLabel,
        ),
        equals(DialParameterIconKind.lensDistortion),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.opticsCropZoomLabel,
        ),
        equals(DialParameterIconKind.cropZoom),
      );
      expect(
        DialParameterIconKind.fromLabel(StringConstants.opticsHorizonLabel),
        equals(DialParameterIconKind.horizonLevel),
      );
      expect(
        DialParameterIconKind.fromLabel(
          StringConstants.opticsVerticalTiltLabel,
        ),
        equals(DialParameterIconKind.verticalKeystone),
      );
      expect(
        DialParameterIconKind.fromLabel(
          StringConstants.opticsHorizontalTiltLabel,
        ),
        equals(DialParameterIconKind.horizontalKeystone),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.opticsHalationLabel,
        ),
        equals(DialParameterIconKind.halation),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.opticsIrisGhostsLabel,
        ),
        equals(DialParameterIconKind.irisGhosts),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.opticsLightLeakLabel,
        ),
        equals(DialParameterIconKind.lightLeak),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.opticsStreakFlareLabel,
        ),
        equals(DialParameterIconKind.flareStreak),
      );
      expect(
        DialParameterIconKind.fromLabel(StringConstants.rawCaptureDetailLabel),
        equals(DialParameterIconKind.captureDetail),
      );
      expect(
        DialParameterIconKind.fromLabel(
          StringConstants.chemistryEdgeAcutanceLabel,
        ),
        equals(DialParameterIconKind.edgeAcutance),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.opticsSharpeningLabel,
        ),
        equals(DialParameterIconKind.sharpening),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.opticsClarityLabel,
        ),
        equals(DialParameterIconKind.clarity),
      );
      expect(
        DialParameterIconKind.fromLabel(FilmicFilmLabStrings.tonePivotLabel),
        equals(DialParameterIconKind.pivot),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.chemistryHdGammaLabel,
        ),
        equals(DialParameterIconKind.gamma),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.opticsGrainSizeLabel,
        ),
        equals(DialParameterIconKind.grainSize),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.sensorLensShadingHeader,
        ),
        equals(DialParameterIconKind.lensShading),
      );
      expect(
        DialParameterIconKind.fromLabel(
          StringConstants.settingsPeakingSensitivityLabel,
        ),
        equals(DialParameterIconKind.peakingSensitivity),
      );
      expect(
        DialParameterIconKind.fromLabel('Red Hue'),
        equals(DialParameterIconKind.hueWheel),
      );
      expect(
        DialParameterIconKind.fromLabel('Red Sat'),
        equals(DialParameterIconKind.saturation),
      );
      expect(
        DialParameterIconKind.fromLabel(
          FilmicFilmLabStrings.chemistrySolarizationIntensityLabel,
        ),
        equals(DialParameterIconKind.chemistryIntensity),
      );
    },
  );

  testWidgets(
    'Film Lab Optics & Sensor panels eliminate duplicate preset pills and co-locate single Denoise & Headroom sliders',
    (tester) async {
      const bridge = FilmicBridgeService();
      FilmRecipe recipe = bridge.defaultRecipe();

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SingleChildScrollView(
              child: StatefulBuilder(
                builder: (context, setState) => GrainAndOpticsPanel(
                  recipe: recipe,
                  onUpdateRecipe: (next) => setState(() => recipe = next),
                ),
              ),
            ),
          ),
        ),
      );
      expect(
        find.text(FilmicFilmLabStrings.opticsFilmAndGrainHeader),
        findsOneWidget,
      );
      expect(
        find.byKey(FilmicFilmLabKeys.opticDialGrainAmount),
        findsOneWidget,
      );
      expect(
        find.text(FilmicFilmLabStrings.opticsAtmosphereHeader),
        findsOneWidget,
      );
      expect(find.text(S92UiPolishStrings.opticsLensFixTitle), findsOneWidget);
      expect(
        find.text(FilmicFilmLabStrings.opticsDesqueezeLabel),
        findsOneWidget,
      );
      expect(find.text(FilmicFilmLabStrings.opticsAspectLabel), findsOneWidget);
      expect(find.byKey(FilmicFilmLabKeys.opticDialHdrHeadroom), findsNothing);
      expect(find.byKey(FilmicFilmLabKeys.opticDialCropZoom), findsNothing);

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SingleChildScrollView(
              child: StatefulBuilder(
                builder: (context, setState) => RawSensorPanel(
                  recipe: recipe,
                  onUpdateRecipe: (next) => setState(() => recipe = next),
                ),
              ),
            ),
          ),
        ),
      );
      expect(
        find.text(S92UiPolishStrings.sensorColorPipelineTitle),
        findsOneWidget,
      );
      expect(
        find.text(FilmicFilmLabStrings.sensorNoiseReductionHeader),
        findsOneWidget,
      );
      // Single HDR Gain & Denoise sliders remain.
      expect(
        find.byKey(FilmicFilmLabKeys.opticDialHdrHeadroom),
        findsOneWidget,
      );
      expect(
        find.text(FilmicFilmLabStrings.opticsHighlightHeadroomDialLabel),
        findsOneWidget,
      );
      expect(find.byKey(FilmicFilmLabKeys.opticDialLumaNr), findsOneWidget);
      expect(find.text(RawSensorPanel.lumaDenoiseLabel), findsOneWidget);
      expect(find.byKey(FilmicFilmLabKeys.opticDialChromaNr), findsOneWidget);
      expect(find.text(RawSensorPanel.chromaDenoiseLabel), findsOneWidget);
      expect(find.text('HDR'), findsNothing);
      expect(find.text(FilmicFilmLabStrings.toneHighlightsLabel), findsNothing);

      final lumaDial = find.byKey(FilmicFilmLabKeys.opticDialLumaNr);
      await tester.ensureVisible(lumaDial);
      await tester.drag(lumaDial, const Offset(80.0, 0.0));
      await tester.pump();
      expect(recipe.denoiseLuma, greaterThan(0.0));

      final chromaDial = find.byKey(FilmicFilmLabKeys.opticDialChromaNr);
      await tester.ensureVisible(chromaDial);
      await tester.drag(chromaDial, const Offset(80.0, 0.0));
      await tester.pumpAndSettle();
      expect(recipe.denoiseChroma, greaterThan(0.0));
    },
  );

  testWidgets(
    'ToneCurvesPanel displays clear section headers for Master Tone, H&D, and RGB',
    (tester) async {
      const bridge = FilmicBridgeService();
      final recipe = bridge.defaultRecipe();
      final curveSamples = bridge.evaluateToneCurves(recipe);

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SingleChildScrollView(
              child: ToneCurvesPanel(
                recipe: recipe,
                curveSamples: curveSamples,
                onUpdateRecipe: (_) {},
              ),
            ),
          ),
        ),
      );

      expect(
        find.byKey(FilmicFilmLabKeys.toneCurveInteractiveCanvas),
        findsOneWidget,
      );
      expect(
        find.text(FilmicFilmLabStrings.toneSensitometrySectionHeader),
        findsOneWidget,
      );
      expect(
        find.text(FilmicFilmLabStrings.toneRgbChannelsSectionHeader),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'RollThumbnailButton renders Image.memory directly without zero-sigma ImageFiltered',
    (tester) async {
      const bridge = FilmicBridgeService();
      final preset = bridge.presetForStock(FilmStockId.chrome64);
      final frame = bridge.developRgbFrame(
        rgbBytes: Uint8List.fromList(List<int>.filled(8 * 8 * 3, 180)),
        width: 8,
        height: 8,
        recipe: preset.recipe,
        stockId: FilmStockId.chrome64,
      );
      final record = CapturedFrameRecord(
        id: 'FRM-0001',
        timestampIso: '2026-11-26T04:50:00Z',
        captureMode: CaptureMode.singleFilmJpeg,
        stockPreset: preset,
        recipeSnapshot: preset.recipe,
        developed: DevelopedFrameSummary.of(frame),
        shutterSpeedS: 1.0 / 125.0,
        focusDistanceM: 2.0,
        lensFocalMm: 24.0,
      );

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: RollThumbnailButton(
              latestCapture: record,
              rollCount: 1,
              filmRollSession: FilmRollSession.unloaded(),
              onTap: () {},
              onRewindRoll: () {},
            ),
          ),
        ),
      );

      expect(find.byType(Image), findsOneWidget);
      expect(find.byType(ImageFiltered), findsNothing);
    },
  );
}
