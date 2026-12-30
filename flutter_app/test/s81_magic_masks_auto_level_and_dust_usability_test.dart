import 'dart:math' as math;
import 'dart:typed_data';

import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/grading_tools_constants.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/features/darkroom/selective_paste_look_dialog.dart';
import 'package:filmic/src/features/film_lab/film_lab_canvas_tool_overlay.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_panel.dart';
import 'package:filmic/src/features/film_lab/spot_heal_retouch_section.dart';
import 'package:filmic/src/features/film_lab/tone_curves_panel.dart';
import 'package:filmic/src/rust/color_science/auto_geometry_and_dust.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/rust/recipe.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

FilmRecipe _neutralRecipe() =>
    const FilmicBridgeService().presetForStock(FilmStockId.standard).recipe;

ToneCurveSamples _identityCurveSamples() {
  final ramp = Float32List.fromList(
    List<double>.generate(64, (i) => i / 63.0, growable: false),
  );
  return ToneCurveSamples(
    xAxis: ramp,
    masterLuma: ramp,
    red: ramp,
    green: ramp,
    blue: ramp,
  );
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    filmLabCanvasToolNotifier.value = const FilmLabCanvasToolState();
  });

  group('Multi-viewport usability, zero-overflow & >=44dp touch targets', () {
    const viewports = <Size>[
      Size(280.0, 720.0), // Narrow side-dock / compact split screen
      Size(360.0, 780.0), // Compact Android portrait
      Size(390.0, 844.0), // Standard portrait phone
      Size(834.0, 1194.0), // Tablet / Foldable inner display
      Size(1440.0, 900.0), // Desktop / Web studio
    ];

    for (final vp in viewports) {
      testWidgets(
        'ToneCurvesPanel + LocalAdjustmentMasksSection + GrainAndOpticsPanel render cleanly at ${vp.width.toInt()}x${vp.height.toInt()}',
        (tester) async {
          await tester.binding.setSurfaceSize(vp);
          addTearDown(() => tester.binding.setSurfaceSize(null));

          var recipe = _neutralRecipe().copyWith(
            localLayers: <LocalAdjustmentLayer>[
              LocalAdjustmentLayerCopyX.defaultForKind(
                LocalMaskKind.magicSelect,
              ).copyWith(
                seeds: const <MagicMaskSeed>[
                  MagicMaskSeed(x: 0.4, y: 0.4, isPositive: true),
                ],
                exposureEv: -0.6,
              ),
              LocalAdjustmentLayerCopyX.defaultForKind(
                LocalMaskKind.skyAuto,
              ).copyWith(dehaze: 0.3),
            ],
            spotHeals: const <SpotHealStroke>[
              SpotHealStroke(
                startX: 0.3,
                startY: 0.3,
                endX: 0.3,
                endY: 0.3,
                radius: 0.03,
                feather: 0.35,
                sourceDx: 0.08,
                sourceDy: 0.0,
                opacity: 1.0,
                mode: SpotHealMode.heal,
              ),
            ],
          );

          await tester.pumpWidget(
            MaterialApp(
              home: Scaffold(
                body: SizedBox(
                  width: vp.width,
                  height: vp.height,
                  child: SingleChildScrollView(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: <Widget>[
                        ToneCurvesPanel(
                          recipe: recipe,
                          curveSamples: _identityCurveSamples(),
                          onUpdateRecipe: (next) => recipe = next,
                        ),
                        GrainAndOpticsPanel(
                          recipe: recipe,
                          isEditingPhoto: true,
                          isEditingMedia: true,
                          photoBytesForAnalysis: Uint8List.fromList(<int>[
                            1,
                            2,
                            3,
                          ]),
                          onUpdateRecipe: (next) => recipe = next,
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          );
          await tester.pumpAndSettle();
          expect(tester.takeException(), isNull);

          for (final buttonKey in <Key>[
            GradingToolsKeys.localMaskAddKind(LocalMaskKind.magicSelect.name),
            GradingToolsKeys.localMaskLayerChip(0),
            GradingToolsKeys.localMaskCanvasEditButton,
            GradingToolsKeys.localMaskOverlayToggle,
            GradingToolsKeys.localMaskInvertToggle,
            GradingToolsKeys.autoLevelButton,
            GradingToolsKeys.drawHorizonLineButton,
            GradingToolsKeys.autoDustButton,
            GradingToolsKeys.spotHealToggleButton,
          ]) {
            final rect = tester.getRect(find.byKey(buttonKey));
            expect(
              rect.height,
              greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize - 0.1),
              reason:
                  '$buttonKey at $vp must meet >= 44dp touch target height, got ${rect.height}',
            );
          }
        },
      );
    }
  });

  group('Magic Select (+ Add / − Sub), Sky, Skin, Linear & Radial masks', () {
    testWidgets(
      'tapping + Magic activates canvas seed overlay, adds + and − seeds, deletes tapped pin, and clears overlay on export',
      (tester) async {
        var recipe = _neutralRecipe();
        final notifier = ValueNotifier<FilmLabCanvasToolState>(
          const FilmLabCanvasToolState(),
        );
        addTearDown(notifier.dispose);

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: StatefulBuilder(
                builder: (context, setState) => Column(
                  children: <Widget>[
                    SizedBox(
                      width: 360.0,
                      height: 240.0,
                      child: FilmLabCanvasToolOverlay(
                        recipe: recipe,
                        gradedBytes: Uint8List.fromList(<int>[1, 2, 3]),
                        ungradedBytes: Uint8List.fromList(<int>[1, 2, 3]),
                        toolNotifier: notifier,
                        onUpdateRecipe: (next) => setState(() => recipe = next),
                      ),
                    ),
                    Expanded(
                      child: SingleChildScrollView(
                        child: LocalAdjustmentMasksSection(
                          recipe: recipe,
                          toolNotifier: notifier,
                          onUpdateRecipe: (next) =>
                              setState(() => recipe = next),
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        );

        // 1. Add Magic mask -> immediately activates magicMaskSeed overlay.
        await tester.tap(
          find.byKey(
            GradingToolsKeys.localMaskAddKind(LocalMaskKind.magicSelect.name),
          ),
        );
        await tester.pumpAndSettle();
        expect(recipe.localLayers.length, equals(1));
        expect(
          recipe.localLayers.first.kind,
          equals(LocalMaskKind.magicSelect),
        );
        expect(
          notifier.value.mode,
          equals(FilmLabCanvasToolMode.magicMaskSeed),
        );

        final canvasRect = tester.getRect(
          find.byKey(GradingToolsKeys.canvasToolOverlay),
        );

        // 2. Tap center of photo -> adds positive seed.
        final posTap = Offset(
          canvasRect.left + canvasRect.width * 0.40,
          canvasRect.top + canvasRect.height * 0.55,
        );
        await tester.tapAt(posTap);
        await tester.pumpAndSettle();
        expect(recipe.localLayers.first.seeds.length, equals(1));
        expect(recipe.localLayers.first.seeds.first.isPositive, isTrue);
        expect(recipe.localLayers.first.seeds.first.x, closeTo(0.40, 0.02));

        // 3. Switch to − Sub polarity in top exit bar and tap background -> negative seed.
        await tester.tap(
          find.byKey(GradingToolsKeys.magicSeedPolarityNegative),
        );
        await tester.pumpAndSettle();
        final negTap = Offset(
          canvasRect.left + canvasRect.width * 0.75,
          canvasRect.top + canvasRect.height * 0.60,
        );
        await tester.tapAt(negTap);
        await tester.pumpAndSettle();
        expect(recipe.localLayers.first.seeds.length, equals(2));
        expect(recipe.localLayers.first.seeds[1].isPositive, isFalse);

        // 4. Tap existing positive pin -> removes just that pin.
        await tester.tapAt(posTap);
        await tester.pumpAndSettle();
        expect(recipe.localLayers.first.seeds.length, equals(1));
        expect(recipe.localLayers.first.seeds.first.isPositive, isFalse);

        // 5. Add 1-Tap Sky and Skin masks, toggle Show Mask & Invert, verify export stripping.
        await tester.tap(
          find.byKey(
            GradingToolsKeys.localMaskAddKind(LocalMaskKind.skyAuto.name),
          ),
        );
        await tester.pumpAndSettle();
        expect(recipe.localLayers.length, equals(2));
        expect(recipe.localLayers[1].kind, equals(LocalMaskKind.skyAuto));
        expect(notifier.value.mode, equals(FilmLabCanvasToolMode.none));

        await tester.tap(find.byKey(GradingToolsKeys.localMaskOverlayToggle));
        await tester.pumpAndSettle();
        expect(recipe.localLayers[1].showMaskOverlay, isTrue);
        expect(recipe.hasRangeIsolationPreview, isTrue);
        final exportSafe = recipe.withoutRangeIsolationPreview();
        expect(exportSafe.hasRangeIsolationPreview, isFalse);
        expect(exportSafe.localLayers[1].showMaskOverlay, isFalse);

        await tester.tap(find.byKey(GradingToolsKeys.localMaskInvertToggle));
        await tester.pumpAndSettle();
        expect(recipe.localLayers[1].invert, isTrue);

        await tester.tap(
          find.byKey(
            GradingToolsKeys.localMaskAddKind(LocalMaskKind.skinAuto.name),
          ),
        );
        await tester.pumpAndSettle();
        expect(recipe.localLayers.length, equals(3));
        expect(recipe.localLayers[2].kind, equals(LocalMaskKind.skinAuto));
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets('Linear and Radial gradient handles drag smoothly on canvas', (
      tester,
    ) async {
      var recipe = _neutralRecipe();
      final notifier = ValueNotifier<FilmLabCanvasToolState>(
        const FilmLabCanvasToolState(),
      );
      addTearDown(notifier.dispose);

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: StatefulBuilder(
              builder: (context, setState) => Column(
                children: <Widget>[
                  SizedBox(
                    width: 400.0,
                    height: 300.0,
                    child: FilmLabCanvasToolOverlay(
                      recipe: recipe,
                      gradedBytes: Uint8List.fromList(<int>[1, 2, 3]),
                      ungradedBytes: Uint8List.fromList(<int>[1, 2, 3]),
                      toolNotifier: notifier,
                      onUpdateRecipe: (next) => setState(() => recipe = next),
                    ),
                  ),
                  Expanded(
                    child: SingleChildScrollView(
                      child: LocalAdjustmentMasksSection(
                        recipe: recipe,
                        toolNotifier: notifier,
                        onUpdateRecipe: (next) => setState(() => recipe = next),
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      );

      // Add Linear gradient and drag end handle downward-right.
      await tester.tap(
        find.byKey(
          GradingToolsKeys.localMaskAddKind(LocalMaskKind.linearGradient.name),
        ),
      );
      await tester.pumpAndSettle();
      expect(notifier.value.mode, equals(FilmLabCanvasToolMode.linearGradient));

      final canvas = tester.getRect(
        find.byKey(GradingToolsKeys.canvasToolOverlay),
      );
      final endStart = Offset(
        canvas.left + 0.50 * canvas.width,
        canvas.top + 0.55 * canvas.height,
      );
      await tester.dragFrom(endStart, const Offset(80.0, 60.0));
      await tester.pumpAndSettle();
      expect(recipe.localLayers.first.endX, closeTo(0.70, 0.03));
      expect(recipe.localLayers.first.endY, closeTo(0.75, 0.03));

      // Add Radial gradient and drag center handle.
      await tester.tap(
        find.byKey(
          GradingToolsKeys.localMaskAddKind(LocalMaskKind.radialGradient.name),
        ),
      );
      await tester.pumpAndSettle();
      expect(notifier.value.mode, equals(FilmLabCanvasToolMode.radialGradient));

      final radialCenter = Offset(
        canvas.left + 0.50 * canvas.width,
        canvas.top + 0.50 * canvas.height,
      );
      await tester.dragFrom(radialCenter, const Offset(-60.0, -30.0));
      await tester.pumpAndSettle();
      expect(recipe.localLayers[1].centerX, closeTo(0.35, 0.03));
      expect(recipe.localLayers[1].centerY, closeTo(0.40, 0.03));
      expect(tester.takeException(), isNull);
    });
  });

  group('Auto Level, 2-Point Draw Line & Auto Dust retouching', () {
    testWidgets(
      'Auto Level applies horizon & keystone, and 2-point Draw Line levels both horizontal and vertical edges',
      (tester) async {
        var recipe = _neutralRecipe();
        final notifier = ValueNotifier<FilmLabCanvasToolState>(
          const FilmLabCanvasToolState(),
        );
        addTearDown(notifier.dispose);

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: StatefulBuilder(
                builder: (context, setState) => Column(
                  children: <Widget>[
                    SizedBox(
                      width: 300.0,
                      height: 200.0,
                      child: FilmLabCanvasToolOverlay(
                        recipe: recipe,
                        gradedBytes: Uint8List.fromList(<int>[1, 2, 3]),
                        ungradedBytes: Uint8List.fromList(<int>[1, 2, 3]),
                        toolNotifier: notifier,
                        onUpdateRecipe: (next) => setState(() => recipe = next),
                      ),
                    ),
                    HorizonAndKeystoneSubSection(
                      recipe: recipe,
                      photoBytes: Uint8List.fromList(<int>[9, 8, 7]),
                      toolNotifier: notifier,
                      autoGeometrySolver: (_) async =>
                          const AutoGeometrySuggestion(
                            horizonRollDeg: 2.8,
                            keystonePitch: -0.14,
                            confidence: 0.85,
                          ),
                      onUpdateRecipe: (next) => setState(() => recipe = next),
                    ),
                  ],
                ),
              ),
            ),
          ),
        );

        // 1-Tap Auto Level.
        await tester.tap(find.byKey(GradingToolsKeys.autoLevelButton));
        await tester.pumpAndSettle();
        expect(recipe.horizonRollDeg, closeTo(2.8, 0.01));
        expect(recipe.keystonePitch, closeTo(-0.14, 0.01));

        // Reset via the header Reset button, then use 2-Point Draw Line along a +5.0° tilted horizon.
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.opticsResetPerspectiveButton),
        );
        await tester.pumpAndSettle();
        expect(recipe.horizonRollDeg, equals(0.0));

        await tester.tap(find.byKey(GradingToolsKeys.drawHorizonLineButton));
        await tester.pumpAndSettle();
        expect(notifier.value.mode, equals(FilmLabCanvasToolMode.horizonLine));

        final canvas = tester.getRect(
          find.byKey(GradingToolsKeys.canvasToolOverlay),
        );
        const targetDeg = 5.0;
        final dyPx = 180.0 * math.tan(targetDeg * math.pi / 180.0);
        await tester.dragFrom(
          Offset(canvas.left + 60.0, canvas.top + 100.0),
          Offset(180.0, dyPx),
        );
        await tester.pumpAndSettle();

        expect(recipe.horizonRollDeg, closeTo(targetDeg, 0.15));
        expect(notifier.value.mode, equals(FilmLabCanvasToolMode.none));

        // Reset again and draw a near-vertical building edge leaning -3.5° off plumb.
        await tester.tap(
          find.byKey(FilmicFilmLabKeys.opticsResetPerspectiveButton),
        );
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(GradingToolsKeys.drawHorizonLineButton));
        await tester.pumpAndSettle();
        const vertDeg = -3.5;
        final dxPx = -110.0 * math.tan(vertDeg * math.pi / 180.0);
        await tester.dragFrom(
          Offset(canvas.left + 150.0, canvas.top + 64.0),
          Offset(dxPx, 110.0),
        );
        await tester.pumpAndSettle();
        expect(recipe.horizonRollDeg, closeTo(vertDeg, 0.15));
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'Auto Dust appends detected sensor dust spots and Selective Paste respects localMasks category',
      (tester) async {
        var recipe = _neutralRecipe();
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: StatefulBuilder(
                builder: (context, setState) => SpotHealRetouchSection(
                  recipe: recipe,
                  photoBytes: Uint8List.fromList(<int>[4, 5, 6]),
                  autoDustDetector: (_, existing) async => <SpotHealStroke>[
                    const SpotHealStroke(
                      startX: 0.22,
                      startY: 0.18,
                      endX: 0.22,
                      endY: 0.18,
                      radius: 0.012,
                      feather: 0.42,
                      sourceDx: 0.04,
                      sourceDy: 0.0,
                      opacity: 1.0,
                      mode: SpotHealMode.heal,
                    ),
                    const SpotHealStroke(
                      startX: 0.68,
                      startY: 0.24,
                      endX: 0.68,
                      endY: 0.24,
                      radius: 0.014,
                      feather: 0.42,
                      sourceDx: -0.04,
                      sourceDy: 0.0,
                      opacity: 1.0,
                      mode: SpotHealMode.heal,
                    ),
                  ],
                  onUpdateRecipe: (next) => setState(() => recipe = next),
                ),
              ),
            ),
          ),
        );

        await tester.tap(find.byKey(GradingToolsKeys.autoDustButton));
        await tester.pumpAndSettle();
        expect(recipe.spotHeals.length, equals(2));
        expect(
          find.byKey(GradingToolsKeys.spotHealCountReadout),
          findsOneWidget,
        );

        // Verify Selective Paste preserves/copies localMasks cleanly and strips showMaskOverlay.
        final src = _neutralRecipe().copyWith(
          localLayers: <LocalAdjustmentLayer>[
            LocalAdjustmentLayerCopyX.defaultForKind(
              LocalMaskKind.skyAuto,
            ).copyWith(exposureEv: -1.1, showMaskOverlay: true),
          ],
        );
        final target = _neutralRecipe();
        final withoutMasks = target.mergeSelectiveLookFrom(
          src,
          defaultSelectiveCopyCategories,
        );
        expect(withoutMasks.localLayers, isEmpty);

        final withMasks = target.mergeSelectiveLookFrom(
          src,
          const <RecipeCopyCategory>{RecipeCopyCategory.localMasks},
        );
        expect(withMasks.localLayers.length, equals(1));
        expect(withMasks.localLayers.first.exposureEv, closeTo(-1.1, 1e-4));
        expect(withMasks.localLayers.first.showMaskOverlay, isFalse);

        // Also verify Selective Paste dialog surfaces Local Adjustment Masks checkbox when present.
        Set<RecipeCopyCategory>? chosen;
        await tester.pumpWidget(
          MaterialApp(
            home: Builder(
              builder: (ctx) => TextButton(
                onPressed: () async {
                  chosen = await showSelectivePasteLookDialog(
                    ctx,
                    sourceLabel: 'FRM-0007',
                    hasSpotHeals: false,
                    hasLocalMasks: true,
                  );
                },
                child: const Text('Open'),
              ),
            ),
          ),
        );
        await tester.tap(find.text('Open'));
        await tester.pumpAndSettle();
        expect(
          find.text(GradingToolsStrings.copyCategoryLocalMasks),
          findsOneWidget,
        );
        await tester.tap(find.text(GradingToolsStrings.copyCategoryLocalMasks));
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(GradingToolsKeys.selectivePasteConfirmButton),
        );
        await tester.pumpAndSettle();
        expect(chosen, contains(RecipeCopyCategory.localMasks));
      },
    );

    testWidgets(
      'layer On/Off bypass, layer Reset dials, idempotent graded-preview Auto Level, and clean Auto Dust feedback work cleanly',
      (tester) async {
        var recipe = _neutralRecipe().copyWith(
          horizonRollDeg: 2.5,
          localLayers: <LocalAdjustmentLayer>[
            LocalAdjustmentLayerCopyX.defaultForKind(
              LocalMaskKind.skyAuto,
            ).copyWith(exposureEv: -1.2, dehaze: 0.3),
          ],
        );
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: StatefulBuilder(
                builder: (context, setState) => SingleChildScrollView(
                  child: Column(
                    children: <Widget>[
                      LocalAdjustmentMasksSection(
                        recipe: recipe,
                        onUpdateRecipe: (next) => setState(() => recipe = next),
                      ),
                      HorizonAndKeystoneSubSection(
                        recipe: recipe,
                        photoBytes: Uint8List.fromList(<int>[1, 2]),
                        photoBytesAlreadyGraded: true,
                        autoGeometrySolver: (_) async =>
                            const AutoGeometrySuggestion(
                              horizonRollDeg: 0.0,
                              keystonePitch: 0.0,
                              confidence: 0.9,
                            ),
                        onUpdateRecipe: (next) => setState(() => recipe = next),
                      ),
                      SpotHealRetouchSection(
                        recipe: recipe,
                        photoBytes: Uint8List.fromList(<int>[1, 2]),
                        autoDustDetector: (_, _) async =>
                            const <SpotHealStroke>[],
                        onUpdateRecipe: (next) => setState(() => recipe = next),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        );

        // Toggle layer On -> Off bypass without deleting layer or dials.
        await tester.tap(find.byKey(GradingToolsKeys.localMaskEnabledToggle));
        await tester.pumpAndSettle();
        expect(recipe.localLayers.first.enabled, isFalse);
        expect(recipe.localLayers.first.exposureEv, closeTo(-1.2, 1e-4));

        // Reset layer dials clears exposureEv/dehaze while preserving mask kind.
        await tester.tap(
          find.byKey(GradingToolsKeys.localMaskResetDialsButton),
        );
        await tester.pumpAndSettle();
        expect(recipe.localLayers.first.exposureEv, equals(0.0));
        expect(recipe.localLayers.first.dehaze, equals(0.0));

        // Re-tapping Auto Level on already-graded bytes preserves +2.5° and reports Already level.
        await tester.ensureVisible(
          find.byKey(GradingToolsKeys.autoLevelButton),
        );
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(GradingToolsKeys.autoLevelButton));
        await tester.pumpAndSettle();
        expect(recipe.horizonRollDeg, closeTo(2.5, 0.01));
        expect(
          find.text(GradingToolsStrings.autoLevelAlreadyLevelStatus),
          findsOneWidget,
        );

        // Tapping Auto Dust on a clean photo reports 'Clean · 0 spots'.
        await tester.ensureVisible(find.byKey(GradingToolsKeys.autoDustButton));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(GradingToolsKeys.autoDustButton));
        await tester.pumpAndSettle();
        expect(
          find.text(GradingToolsStrings.autoDustNoneFoundStatus),
          findsOneWidget,
        );
        expect(tester.takeException(), isNull);
      },
    );
  });
}
