import 'dart:ui' as ui;

import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/constants/s79_grading_constants.dart';
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/core/constants/string_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/theme/filmic_theme.dart';
import 'package:filmic/src/core/widgets/filmic_concept_preview_renderer.dart';
import 'package:filmic/src/core/widgets/filmic_disclosure_and_toggle_widgets.dart';
import 'package:filmic/src/core/widgets/filmic_frosted_overlay_surface.dart';
import 'package:filmic/src/core/widgets/filmic_spectral_and_lut_vector_icons.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart'
    show RangefinderFramelinesConstants;
import 'package:filmic/src/features/darkroom/darkroom_frosted_chrome.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_panel.dart';
import 'package:filmic/src/features/film_lab/raw_sensor_panel.dart';
import 'package:filmic/src/features/film_lab/split_toning_panel.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_canvas_chrome.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_filter_strips.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_plate.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_side_dock_and_banners.dart';
import 'package:filmic/src/rust/color_science/spectral_filter.dart';
import 'package:filmic/src/rust/recipe.dart' show LensCorrectionMode;
import 'package:filmic/src/rust/scopes.dart' show SyntheticScenePreset;
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/filmic_capture_worker.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'darkroom_stack_switcher_test_support.dart'
    show loadBundledRobotoMonoFontForTest;
import 'test_support.dart';

const double _narrowDockWidth = 248.0;
const double _narrowDockHeight = 760.0;

Widget _wrapDock(Widget child) {
  return MaterialApp(
    theme: ThemeData.dark(useMaterial3: true),
    home: Scaffold(
      body: SizedBox(
        width: _narrowDockWidth,
        height: _narrowDockHeight,
        child: SingleChildScrollView(child: child),
      ),
    ),
  );
}

void main() {
  test(
    'ViewfinderTopRightOverlays.resolveAfterCompareLabel shows After on Standard and marks edited named stocks',
    () {
      expect(
        ViewfinderTopRightOverlays.resolveAfterCompareLabel(
          stockCode: 'STD',
          stockName: 'Standard',
        ),
        S92UiPolishStrings.splitCompareAfterLabel,
      );
      expect(
        ViewfinderTopRightOverlays.resolveAfterCompareLabel(
          stockCode: 'STD',
          stockName: 'Standard',
          isRecipeModified: true,
        ),
        S92UiPolishStrings.splitCompareAfterLabel,
      );
      expect(
        ViewfinderTopRightOverlays.resolveAfterCompareLabel(
          stockCode: 'C64',
          stockName: 'Chrome 64',
        ),
        'Chrome 64',
      );
      expect(
        ViewfinderTopRightOverlays.resolveAfterCompareLabel(
          stockCode: 'C64',
          stockName: 'Chrome 64',
          isRecipeModified: true,
        ),
        'Chrome 64${S92UiPolishStrings.splitCompareEditedSuffix}',
      );
    },
  );

  testWidgets(
    'RawSensorPanel collapses technical rows by default and opens SVG Tonemap & Color Coupling (?) guides',
    (tester) async {
      var recipe = const FilmicBridgeService().defaultRecipe();
      await tester.pumpWidget(
        StatefulBuilder(
          builder: (context, setState) => _wrapDock(
            RawSensorPanel(
              recipe: recipe,
              hasBayerRawInput: true,
              onUpdateRecipe: (next) => setState(() => recipe = next),
            ),
          ),
        ),
      );
      expect(tester.takeException(), isNull);

      // Default collapsed state hides Tonemap, Gamut, COUPLER jargon, calibration & diagnostics.
      expect(find.text(StringConstants.rawTonemapLabel), findsNothing);
      expect(find.text(StringConstants.rawGamutLabel), findsNothing);
      expect(find.text('COUPLER'), findsNothing);
      expect(find.byKey(S79GradingKeys.rawDialDpcThreshold), findsNothing);
      expect(
        find.byKey(
          S79GradingKeys.gamutWarningSpacePill(
            GamutWarningSpace.displayP3.name,
          ),
        ),
        findsNothing,
      );

      // Tap Tonemap (?) guide button directly on the collapsed row and pick Sigmoid.
      final tonemapGuide = find.byKey(S92UiPolishKeys.tonemapGuideButton);
      await tester.ensureVisible(tonemapGuide);
      await tester.tap(tonemapGuide);
      await tester.pumpAndSettle();
      expect(find.byKey(S92UiPolishKeys.conceptGuideSheet), findsOneWidget);
      expect(find.text(S92UiPolishStrings.defaultBadgeLabel), findsOneWidget);
      await tester.tap(
        find.byKey(
          S92UiPolishKeys.conceptGuideOption(TonemapCurveMode.sigmoid.code),
        ),
      );
      await tester.pumpAndSettle();
      expect(
        TonemapCurveMode.fromRust(recipe.tonemapMode),
        TonemapCurveMode.sigmoid,
      );

      // Expand Color Pipeline and open Color Coupling (?) guide to select Slide.
      final pipelineRow = find.byKey(
        S92UiPolishKeys.sensorColorPipelineDisclosure,
      );
      await tester.ensureVisible(pipelineRow);
      await tester.tap(pipelineRow);
      await tester.pumpAndSettle();
      final couplerGuide = find.byKey(S92UiPolishKeys.couplerGuideButton);
      await tester.ensureVisible(couplerGuide);
      await tester.tap(couplerGuide);
      await tester.pumpAndSettle();
      expect(find.text(S92UiPolishStrings.couplerGuideTitle), findsOneWidget);
      await tester.tap(
        find.byKey(
          S92UiPolishKeys.conceptGuideOption(
            DirCouplerMode.positiveSlideComplement.name,
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(recipe.dirCouplerMode, DirCouplerMode.positiveSlideComplement);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'NegativeScanSection is a single-line SVG checkmark toggle without Off/On text and Print Enlarger auto-expands when active',
    (tester) async {
      var recipe = const FilmicBridgeService().defaultRecipe();
      var sampled = 0;
      await tester.pumpWidget(
        StatefulBuilder(
          builder: (context, setState) => _wrapDock(
            SplitToningPanel(
              recipe: recipe,
              onUpdateRecipe: (next) => setState(() => recipe = next),
              onSampleNegativeBorder: () => setState(() => sampled += 1),
            ),
          ),
        ),
      );
      expect(tester.takeException(), isNull);
      expect(find.byKey(FilmicFilmLabKeys.negativeScanOffChip), findsNothing);
      expect(find.text('NEGATIVE SCAN'), findsNothing);
      expect(
        find.byKey(
          S79GradingKeys.spectralEmulsionModePill(
            SpectralEmulsionMode.spectral41BandCascade.name,
          ),
        ),
        findsNothing,
      );

      // Single-line checkmark toggles Negative Scan on and reveals icon-only eyedropper.
      final negToggle = find.byKey(FilmicFilmLabKeys.negativeScanOnChip);
      await tester.ensureVisible(negToggle);
      await tester.tap(negToggle);
      await tester.pumpAndSettle();
      expect(recipe.negativeScanInversion, isTrue);
      expect(
        find.text(S79GradingStrings.negativeScanSampleBorderLabel),
        findsNothing,
      );
      final sampleBtn = find.byKey(
        S79GradingKeys.negativeScanSampleBorderButton,
      );
      expect(sampleBtn, findsOneWidget);
      await tester.tap(sampleBtn);
      await tester.pump();
      expect(sampled, 1);

      // Tap Print Enlarger (?) guide to pick Spectral directly.
      final enlGuide = find.byKey(S92UiPolishKeys.printEnlargerGuideButton);
      await tester.ensureVisible(enlGuide);
      await tester.tap(enlGuide);
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(
          S92UiPolishKeys.conceptGuideOption(
            SpectralEmulsionMode.spectral41BandCascade.name,
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(
        recipe.spectralEmulsionMode,
        SpectralEmulsionMode.spectral41BandCascade,
      );
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'GrainAndOpticsPanel hides inactive halation/dehaze sub-rows, uses 1-line checkmarks, and auto-expands active disclosures',
    (tester) async {
      var recipe = const FilmicBridgeService().defaultRecipe();
      await tester.pumpWidget(
        StatefulBuilder(
          builder: (context, setState) => _wrapDock(
            GrainAndOpticsPanel(
              recipe: recipe,
              onUpdateRecipe: (next) => setState(() => recipe = next),
            ),
          ),
        ),
      );
      expect(tester.takeException(), isNull);
      expect(find.byKey(S79GradingKeys.halationBounceChip(3)), findsNothing);
      expect(
        find.byKey(
          S79GradingKeys.dehazeModePill(DehazeMode.darkChannelGuided.name),
        ),
        findsNothing,
      );
      expect(find.byKey(FilmicFilmLabKeys.opticDialDefringe), findsNothing);

      // Lens Fix single-line checkmark toggles auto -> off -> auto.
      final lensFix = find.byKey(
        FilmicFilmLabKeys.lensCorrectionPill(LensCorrectionMode.auto.name),
      );
      await tester.ensureVisible(lensFix);
      await tester.tap(lensFix);
      await tester.pumpAndSettle();
      expect(recipe.lensCorrection, LensCorrectionMode.off);

      // Auto-expand Special Effects when recipe already has a glass filter active.
      final activeChem = recipe.copyWith(
        spectralGlassFilter: SpectralGlassFilter.didymiumSodiumNotch,
      );
      await tester.pumpWidget(
        _wrapDock(SplitToningPanel(recipe: activeChem, onUpdateRecipe: (_) {})),
      );
      expect(
        find.byKey(
          S79GradingKeys.spectralGlassPill(
            SpectralGlassFilter.didymiumSodiumNotch.name,
          ),
        ),
        findsOneWidget,
      );
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'DarkroomBookSplitLayout clears top safe inset and centers full-width preview when drawer is closed',
    (tester) async {
      const bookViewport = Size(2208.0, 1840.0);
      const bookCrease = Rect.fromLTWH(1094.0, 0.0, 20.0, 1840.0);
      const safeInsets = EdgeInsets.only(top: 64.0, bottom: 48.0);
      const previewMarkerKey = Key('book_preview_stage_marker');
      const controlsHeight = 200.0;

      tester.view.physicalSize = bookViewport;
      tester.view.devicePixelRatio = 1.0;
      addTearDown(() {
        tester.view.resetPhysicalSize();
        tester.view.resetDevicePixelRatio();
      });

      Widget buildBook({required bool hasOpenDrawer}) {
        return MaterialApp(
          theme: ThemeData.dark(useMaterial3: true),
          home: Scaffold(
            body: DarkroomBookSplitLayout(
              viewportWidth: bookViewport.width,
              verticalCrease: bookCrease,
              safeInsets: safeInsets,
              isChromeHidden: false,
              hasOpenDrawer: hasOpenDrawer,
              previewArea: const SizedBox.expand(key: previewMarkerKey),
              floatingPills: const SizedBox.shrink(),
              bottomControls: const SizedBox(height: controlsHeight),
            ),
          ),
        );
      }

      // Closed drawer (`DarkroomActiveDrawer.none`): photo stage spans full width and clears top inset.
      await tester.pumpWidget(buildBook(hasOpenDrawer: false));
      final closedRect = tester.getRect(find.byKey(previewMarkerKey));
      expect(closedRect.top, greaterThanOrEqualTo(safeInsets.top));
      expect(closedRect.width, closeTo(bookViewport.width, 0.5));
      expect(closedRect.center.dx, closeTo(bookViewport.width * 0.5, 0.5));
      expect(tester.takeException(), isNull);

      // Open drawer: transitions to side-by-side Book split while still clearing top safe inset.
      await tester.pumpWidget(buildBook(hasOpenDrawer: true));
      final openRect = tester.getRect(find.byKey(previewMarkerKey));
      expect(openRect.top, greaterThanOrEqualTo(safeInsets.top));
      expect(openRect.right, lessThanOrEqualTo(bookCrease.left + 0.5));
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'Narrow 3:4 front viewfinder MonoContrastFilterStrip clears bottom corner L-brackets',
    (tester) async {
      const slotWidth = 701.0;
      const slotHeight = 420.0;
      final container = createTestContainer();
      addTearDown(container.dispose);
      await tester.runAsync(() => selectCalibrationBench(container));
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      final base = container.read(filmicStudioControllerProvider);
      controller.updateRecipe(base.activeRecipe.copyWith(saturation: 0.0));
      final monoState = container.read(filmicStudioControllerProvider);
      expect(monoState.activeRecipe.monochromeMode, isTrue);

      await tester.pumpWidget(
        MaterialApp(
          theme: ThemeData.dark(useMaterial3: true),
          home: Scaffold(
            body: Align(
              alignment: Alignment.topLeft,
              child: SizedBox(
                width: slotWidth,
                height: slotHeight,
                child: LayoutBuilder(
                  builder: (context, constraints) => Stack(
                    fit: StackFit.expand,
                    children:
                        ViewfinderSideDockAndBanners.buildFloatingFilterOverlays(
                          slotConstraints: constraints,
                          studioState: monoState,
                          controller: controller,
                          showManualDials: false,
                          overlayFilmStockStrip: false,
                          externalBelowFrameChrome: true,
                        ),
                  ),
                ),
              ),
            ),
          ),
        ),
      );
      expect(tester.takeException(), isNull);
      final stripRect = tester.getRect(find.byType(MonoContrastFilterStrip));
      const bracketTopFromBottom =
          LayoutConstants.rangefinderBrightlineInset +
          LayoutConstants.rangefinderCornerBracketLength;
      final bracketTopY = slotHeight - bracketTopFromBottom;
      expect(
        stripRect.bottom,
        lessThanOrEqualTo(
          bracketTopY - LayoutConstants.viewfinderCornerOverlayBracketGap + 0.5,
        ),
      );
    },
  );

  testWidgets(
    'Full-height unfolded viewfinder MonoContrastFilterStrip clears bottom-center reticle tick and corner L-brackets with safe inset',
    (tester) async {
      // Match the 4:3 Calibration Bench frame aspect so the frame fills the
      // full slot height (`activeCropBottom == slotHeight`, zero lower matte).
      const slotWidth = 934.0;
      const slotHeight = 700.0;
      const safeBottom = 24.0;
      final container = createTestContainer();
      addTearDown(container.dispose);
      await tester.runAsync(() => selectCalibrationBench(container));
      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      final base = container.read(filmicStudioControllerProvider);
      controller.updateRecipe(base.activeRecipe.copyWith(saturation: 0.0));
      final monoState = container.read(filmicStudioControllerProvider);

      await tester.pumpWidget(
        MaterialApp(
          theme: ThemeData.dark(useMaterial3: true),
          home: Scaffold(
            body: Align(
              alignment: Alignment.topLeft,
              child: SizedBox(
                width: slotWidth,
                height: slotHeight,
                child: LayoutBuilder(
                  builder: (context, constraints) => Stack(
                    fit: StackFit.expand,
                    children:
                        ViewfinderSideDockAndBanners.buildFloatingFilterOverlays(
                          slotConstraints: constraints,
                          studioState: monoState,
                          controller: controller,
                          showManualDials: false,
                          overlayFilmStockStrip: false,
                          externalBelowFrameChrome: true,
                          overlaySafeInsets: const EdgeInsets.only(
                            bottom: safeBottom,
                          ),
                        ),
                  ),
                ),
              ),
            ),
          ),
        ),
      );
      expect(tester.takeException(), isNull);
      final stripRect = tester.getRect(find.byType(MonoContrastFilterStrip));
      const reticleTickTopFromBottom =
          safeBottom +
          LayoutConstants.rangefinderBrightlineInset +
          RangefinderFramelinesConstants.centerIndexTickDepth;
      const bracketTopFromBottom =
          safeBottom +
          LayoutConstants.rangefinderBrightlineInset +
          LayoutConstants.rangefinderCornerBracketLength;
      expect(
        stripRect.bottom,
        lessThanOrEqualTo(
          slotHeight - reticleTickTopFromBottom - LayoutConstants.space8 + 0.5,
        ),
        reason: 'Filter pill must clear the bottom-center reticle tick cleanly',
      );
      expect(
        stripRect.bottom,
        lessThanOrEqualTo(
          slotHeight -
              bracketTopFromBottom -
              LayoutConstants.viewfinderCornerOverlayBracketGap +
              0.5,
        ),
        reason: 'Filter pill must clear bottom corner L-brackets cleanly',
      );
      expect(
        stripRect.top,
        greaterThan(slotHeight * (2.0 / 3.0)),
        reason: 'Filter pill must stay below the lower rule-of-thirds line',
      );
    },
  );

  testWidgets(
    'FilmicAdvancedDisclosure chevrons align on one vertical axis with FilmicInlineCheckToggleRow checkmarks',
    (tester) async {
      const axisTolerance = 0.5;
      for (final dockWidth in const <double>[380.0, 500.0]) {
        final expectedTrailingCenterX =
            dockWidth -
            kFilmicDisclosureTrailingEdgeInset -
            kFilmicDisclosureTrailingSlotWidth / 2.0;

        await tester.pumpWidget(
          MaterialApp(
            theme: ThemeData.dark(useMaterial3: true),
            home: Scaffold(
              body: SizedBox(
                width: dockWidth,
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    FilmicInlineCheckToggleRow(
                      toggleKey: const Key('align_check'),
                      label: S92UiPolishStrings.negativeScanToggleTitle,
                      svgPathData:
                          FilmicSpectralAndLutSvgPaths.negativeFilmInvertPath,
                      isChecked: true,
                      onChanged: (_) {},
                    ),
                    FilmicAdvancedDisclosure(
                      headerKey: const Key('align_info_summary'),
                      title: S92UiPolishStrings.sensorColorPipelineTitle,
                      svgPathData:
                          FilmicSpectralAndLutSvgPaths.colorPipelineCurvePath,
                      summary: 'AgX',
                      infoButton: FilmicConceptInfoButton(
                        buttonKey: const Key('align_info_btn'),
                        topicLabel: S92UiPolishStrings.sensorColorPipelineTitle,
                        onPressed: () {},
                      ),
                      child: const SizedBox.shrink(),
                    ),
                    FilmicAdvancedDisclosure(
                      headerKey: const Key('align_info_only'),
                      title: S92UiPolishStrings.chemistryPrintEnlargerTitle,
                      svgPathData:
                          FilmicSpectralAndLutSvgPaths.modeEnlargerPath,
                      infoButton: FilmicConceptInfoButton(
                        buttonKey: const Key('align_enlarger_info_btn'),
                        topicLabel:
                            S92UiPolishStrings.chemistryPrintEnlargerTitle,
                        onPressed: () {},
                      ),
                      child: const SizedBox.shrink(),
                    ),
                    const FilmicAdvancedDisclosure(
                      headerKey: Key('align_summary_only'),
                      title: S92UiPolishStrings.sensorHighlightRecoveryTitle,
                      svgPathData:
                          FilmicSpectralAndLutSvgPaths.highlightRecoverPath,
                      summary: 'Auto',
                      child: SizedBox.shrink(),
                    ),
                    const FilmicAdvancedDisclosure(
                      headerKey: Key('align_plain'),
                      title: S92UiPolishStrings.sensorCalibrationTitle,
                      svgPathData: FilmicSpectralAndLutSvgPaths.sensorGridPath,
                      child: SizedBox.shrink(),
                    ),
                  ],
                ),
              ),
            ),
          ),
        );
        expect(tester.takeException(), isNull);

        final checkCenterX = tester
            .getCenter(find.byType(AnimatedContainer))
            .dx;
        expect(checkCenterX, closeTo(expectedTrailingCenterX, axisTolerance));

        final chevrons = find.byType(AnimatedRotation);
        expect(chevrons, findsNWidgets(4));
        for (var i = 0; i < 4; i += 1) {
          final chevronX = tester.getCenter(chevrons.at(i)).dx;
          expect(
            chevronX,
            closeTo(checkCenterX, axisTolerance),
            reason:
                'Disclosure chevron #$i at width $dockWidth must share the exact vertical axis as checkmarks',
          );
        }

        // Summary text sits flush-right next to its trailing control (not stranded left).
        final autoRect = tester.getRect(find.text('Auto'));
        final summaryChevronLeft = tester.getTopLeft(chevrons.at(2)).dx;
        expect(
          summaryChevronLeft - autoRect.right,
          lessThanOrEqualTo(LayoutConstants.minTouchTargetSize),
        );
      }
    },
  );

  test(
    'Concept guide copy stays ultra-concise and never repeats default prose',
    () {
      const descriptions = <String>[
        S92UiPolishStrings.tonemapAgxDesc,
        S92UiPolishStrings.tonemapAcesDesc,
        S92UiPolishStrings.tonemapReinhardDesc,
        S92UiPolishStrings.tonemapSigmoidDesc,
        S92UiPolishStrings.couplerEdgeDesc,
        S92UiPolishStrings.couplerFullDesc,
        S92UiPolishStrings.couplerHighlightDesc,
        S92UiPolishStrings.couplerSlideDesc,
        S92UiPolishStrings.enlargerOffDesc,
        S92UiPolishStrings.enlargerFastDesc,
        S92UiPolishStrings.enlargerSpectralDesc,
      ];
      const subtitles = <String>[
        S92UiPolishStrings.tonemapGuideSubtitle,
        S92UiPolishStrings.couplerGuideSubtitle,
        S92UiPolishStrings.enlargerGuideSubtitle,
      ];
      for (final text in <String>[...descriptions, ...subtitles]) {
        expect(text.length, lessThanOrEqualTo(32), reason: text);
        expect(text.toLowerCase(), isNot(contains('default')), reason: text);
        expect(text.toLowerCase(), isNot(contains('everyday')), reason: text);
      }
    },
  );

  testWidgets(
    'Tonemap guide sheet renders distinct Rust-graded preview thumbnails for options',
    (tester) async {
      final bridge = const FilmicBridgeService();
      final worker =
          FilmicCaptureWorker(bridge: bridge) as PlatformExtendedCaptureWorker;
      final base = bridge.defaultRecipe();
      final agxBmp = await FilmicConceptPreviewRenderer.renderVariantBmp(
        recipe: base.copyWith(
          tonemapMode: TonemapCurveMode.agxDefault.toRust(),
        ),
        fallbackScene: SyntheticScenePreset.neonNightStreet,
        worker: worker,
      );
      final acesBmp = await FilmicConceptPreviewRenderer.renderVariantBmp(
        recipe: base.copyWith(
          tonemapMode: TonemapCurveMode.acesFilmic.toRust(),
        ),
        fallbackScene: SyntheticScenePreset.neonNightStreet,
        worker: worker,
      );
      expect(agxBmp, isNotNull);
      expect(acesBmp, isNotNull);
      expect(agxBmp!.length, greaterThan(100));
      expect(agxBmp, isNot(equals(acesBmp)));

      var recipe = base;
      await tester.pumpWidget(
        StatefulBuilder(
          builder: (context, setState) => _wrapDock(
            RawSensorPanel(
              recipe: recipe,
              hasBayerRawInput: true,
              previewSource: FilmicConceptPreviewSource(
                worker: worker,
                sourceBytes: agxBmp,
              ),
              onUpdateRecipe: (next) => setState(() => recipe = next),
            ),
          ),
        ),
      );
      final tonemapGuide = find.byKey(S92UiPolishKeys.tonemapGuideButton);
      await tester.ensureVisible(tonemapGuide);
      await tester.tap(tonemapGuide);
      await tester.pumpAndSettle();
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 120)),
      );
      await tester.pumpAndSettle();
      for (final mode in TonemapCurveMode.values) {
        expect(
          find.byKey(S92UiPolishKeys.conceptGuidePreviewThumb(mode.code)),
          findsOneWidget,
        );
      }
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'ViewfinderPlate noCamera exposes Import Photo, Darkroom, and Retry cleanly',
    (tester) async {
      var imported = 0;
      var openedDarkroom = 0;
      var retried = 0;
      await tester.pumpWidget(
        MaterialApp(
          theme: ThemeData.dark(useMaterial3: true),
          home: Scaffold(
            body: SizedBox(
              width: 640.0,
              height: 400.0,
              child: ViewfinderPlate(
                kind: ViewfinderPlateKind.noCamera,
                onImportPhoto: () => imported += 1,
                onOpenDarkroom: () => openedDarkroom += 1,
                onRetry: () => retried += 1,
              ),
            ),
          ),
        ),
      );
      expect(tester.takeException(), isNull);
      final importBtn = find.byKey(
        FilmicSettingsKeys.noCameraImportPhotoButton,
      );
      final darkroomBtn = find.byKey(
        FilmicSettingsKeys.noCameraOpenDarkroomButton,
      );
      final retryBtn = find.byKey(FilmicViewfinderKeys.liveCameraRetryButton);
      expect(importBtn, findsOneWidget);
      expect(darkroomBtn, findsOneWidget);
      expect(retryBtn, findsOneWidget);

      // Import Photo & Darkroom are recommended ahead of Retry.
      expect(
        tester.getTopLeft(importBtn).dx,
        lessThan(tester.getTopLeft(darkroomBtn).dx),
      );
      expect(
        tester.getTopLeft(darkroomBtn).dx,
        lessThan(tester.getTopLeft(retryBtn).dx),
      );

      await tester.tap(importBtn);
      await tester.tap(darkroomBtn);
      await tester.tap(retryBtn);
      await tester.pump();
      expect(imported, 1);
      expect(openedDarkroom, 1);
      expect(retried, 1);
    },
  );

  testWidgets(
    'Concept preview renderer strips monitoring overlays and Color Coupling guide uses visible preview strength without mutating recipe',
    (tester) async {
      const bridge = FilmicBridgeService();
      final worker =
          FilmicCaptureWorker(bridge: bridge) as PlatformExtendedCaptureWorker;
      final base = bridge.defaultRecipe();
      final withOverlays = base.copyWith(
        zebraStripesEnabled: true,
        falseColorEnabled: true,
        waveformEnabled: true,
        peakingSensitivity: 0.9,
      );
      final clean = withOverlays.withoutMonitoringOverlays();
      expect(clean.zebraStripesEnabled, isFalse);
      expect(clean.falseColorEnabled, isFalse);
      expect(clean.waveformEnabled, isFalse);
      expect(clean.peakingSensitivity, equals(0.0));

      final baseBmp = await FilmicConceptPreviewRenderer.renderVariantBmp(
        recipe: base,
        fallbackScene: SyntheticScenePreset.colorCheckerStudio,
        worker: worker,
      );
      final overlayBmp = await FilmicConceptPreviewRenderer.renderVariantBmp(
        recipe: withOverlays,
        fallbackScene: SyntheticScenePreset.colorCheckerStudio,
        worker: worker,
      );
      expect(baseBmp, isNotNull);
      expect(overlayBmp, equals(baseBmp));

      var recipe = base.copyWith(dirCouplerStrength: 0.0);
      await tester.pumpWidget(
        StatefulBuilder(
          builder: (context, setState) => _wrapDock(
            RawSensorPanel(
              recipe: recipe,
              hasBayerRawInput: true,
              previewSource: FilmicConceptPreviewSource(worker: worker),
              onUpdateRecipe: (next) => setState(() => recipe = next),
            ),
          ),
        ),
      );
      final pipelineRow = find.byKey(
        S92UiPolishKeys.sensorColorPipelineDisclosure,
      );
      await tester.ensureVisible(pipelineRow);
      await tester.tap(pipelineRow);
      await tester.pumpAndSettle();
      final couplerGuide = find.byKey(S92UiPolishKeys.couplerGuideButton);
      await tester.ensureVisible(couplerGuide);
      await tester.tap(couplerGuide);
      await tester.pumpAndSettle();
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 120)),
      );
      await tester.pumpAndSettle();

      final thumbBytes = <Uint8List>[];
      for (final mode in DirCouplerMode.values) {
        final thumbFinder = find.byKey(
          S92UiPolishKeys.conceptGuidePreviewThumb(mode.name),
        );
        expect(thumbFinder, findsOneWidget);
        final imageWidget = tester.widget<Image>(thumbFinder);
        final provider = imageWidget.image as MemoryImage;
        thumbBytes.add(provider.bytes);
      }
      // At least two modes must differ visually even when recipe.dirCouplerStrength == 0.0.
      expect(
        thumbBytes.any((b) => !listEquals(b, thumbBytes.first)),
        isTrue,
        reason: 'Color Coupling guide thumbnails must not be pixel-identical',
      );

      // Selecting a mode must NOT mutate the user's dirCouplerStrength.
      await tester.tap(
        find.byKey(
          S92UiPolishKeys.conceptGuideOption(
            DirCouplerMode.fullDensityNeutralPreserving.name,
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(
        recipe.dirCouplerMode,
        equals(DirCouplerMode.fullDensityNeutralPreserving),
      );
      expect(recipe.dirCouplerStrength, equals(0.0));
    },
  );

  testWidgets(
    'Landscape side-dock and foldable Book controls pane resize via drag handle and double-tap reset',
    (tester) async {
      addTearDown(tester.view.reset);
      const desktopViewport = Size(1280.0, 800.0);
      const bookViewport = Size(841.0, 701.0);
      const verticalCrease = Rect.fromLTWH(416.0, 0.0, 9.0, 701.0);
      const settle = Duration(milliseconds: 220);

      final container = createTestContainer();
      addTearDown(container.dispose);
      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      ctrl.selectWorkspace(WorkspaceTab.filmLab);

      // 1. Desktop / tablet side dock: drag handle left widens, drag right narrows, double-tap resets.
      tester.view.devicePixelRatio = 1.0;
      tester.view.physicalSize = desktopViewport;
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: const Scaffold(body: FilmLabWorkspace()),
          ),
        ),
      );
      await tester.pump(settle);

      final sideDockFinder = find.descendant(
        of: find.byKey(FilmicFilmLabKeys.filmLabTabletSplitLayout),
        matching: find.byType(FilmicFrostedOverlaySurface),
      );
      final handleFinder = find.byKey(FilmicFilmLabKeys.filmLabSheetDragHandle);
      final initialWidth = tester.getSize(sideDockFinder).width;
      expect(
        initialWidth,
        closeTo(LayoutConstants.tabletFloatingPanelWidth, 1.0),
      );

      await tester.drag(handleFinder, const Offset(-90.0, 0.0));
      await tester.pump(settle);
      final widenedWidth = tester.getSize(sideDockFinder).width;
      expect(widenedWidth, greaterThan(initialWidth + 50.0));
      expect(
        widenedWidth,
        lessThanOrEqualTo(LayoutConstants.filmLabSideDockMaxWidth + 1.0),
      );

      // Long-press resets back to the canonical default width without delaying single-tap exit.
      await tester.longPress(handleFinder);
      await tester.pump(settle);
      expect(tester.getSize(sideDockFinder).width, closeTo(initialWidth, 1.0));

      // Toggling side-dock overlay mode expands the preview stage to the full viewport width.
      final splitPreviewWidth = tester
          .getSize(find.byType(FilmLabWorkspacePreviewStack))
          .width;
      expect(splitPreviewWidth, lessThan(desktopViewport.width - 100.0));
      final overlayToggle = find.byKey(
        S92UiPolishKeys.filmLabSideDockOverlayToggle,
      );
      expect(overlayToggle, findsOneWidget);
      await tester.tap(overlayToggle);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 350));
      expect(
        tester.getSize(find.byType(FilmLabWorkspacePreviewStack)).width,
        closeTo(desktopViewport.width, 1.0),
        reason:
            'Overlay mode must expand the photo preview full-bleed behind the translucent side dock',
      );
      await tester.tap(overlayToggle);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 350));
      expect(
        tester.getSize(find.byType(FilmLabWorkspacePreviewStack)).width,
        closeTo(splitPreviewWidth, 1.0),
      );

      // 2. Book Mode foldable: drag resize handle adjusts right controls width cleanly.
      tester.view.physicalSize = bookViewport;
      await tester.pumpWidget(
        UncontrolledProviderScope(
          container: container,
          child: MediaQuery(
            data: const MediaQueryData(
              size: bookViewport,
              displayFeatures: <ui.DisplayFeature>[
                ui.DisplayFeature(
                  bounds: verticalCrease,
                  type: ui.DisplayFeatureType.fold,
                  state: ui.DisplayFeatureState.postureHalfOpened,
                ),
              ],
            ),
            child: MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: const Scaffold(body: FilmLabWorkspace()),
            ),
          ),
        ),
      );
      await tester.pump(settle);

      expect(find.byKey(FilmicFilmLabKeys.filmLabBookLayout), findsOneWidget);
      final bookHandle = find.byKey(S92UiPolishKeys.filmLabBookResizeHandle);
      expect(bookHandle, findsOneWidget);
      final initialHandleX = tester.getCenter(bookHandle).dx;

      await tester.drag(bookHandle, const Offset(80.0, 0.0));
      await tester.pump(settle);
      final narrowedHandleX = tester.getCenter(bookHandle).dx;
      expect(
        narrowedHandleX,
        greaterThan(initialHandleX + 40.0),
        reason:
            'Dragging Book handle right must narrow controls and widen preview',
      );
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'FilmicAdvancedDisclosure at narrow 280dp dock width keeps Color Pipeline and Print Enlarger untruncated with right-axis alignment',
    (tester) async {
      await tester.runAsync(loadBundledRobotoMonoFontForTest);
      await tester.pump();
      const dockWidth = LayoutConstants.filmLabSideDockMinWidth;
      const axisTolerance = 0.5;
      const expectedTrailingCenterX =
          dockWidth -
          kFilmicDisclosureTrailingEdgeInset -
          kFilmicDisclosureTrailingSlotWidth * 0.5;
      const toggleKey = Key('s92_narrow_axis_toggle');
      const pipelineKey = Key('s92_narrow_pipeline_row');
      const pipelineInfoKey = Key('s92_narrow_pipeline_info');
      const enlargerKey = Key('s92_narrow_enlarger_row');
      const enlargerInfoKey = Key('s92_narrow_enlarger_info');

      await tester.pumpWidget(
        MaterialApp(
          theme: FilmicTheme.buildDarkTheme(),
          home: Scaffold(
            body: SizedBox(
              width: dockWidth,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  FilmicInlineCheckToggleRow(
                    toggleKey: toggleKey,
                    label: S92UiPolishStrings.opticsMultiScaleDetailTitle,
                    svgPathData: FilmicSpectralAndLutSvgPaths.layersDetailPath,
                    isChecked: true,
                    onChanged: (_) {},
                  ),
                  FilmicAdvancedDisclosure(
                    headerKey: pipelineKey,
                    title: S92UiPolishStrings.sensorColorPipelineTitle,
                    svgPathData:
                        FilmicSpectralAndLutSvgPaths.colorPipelineCurvePath,
                    infoButton: FilmicConceptInfoButton(
                      buttonKey: pipelineInfoKey,
                      topicLabel: S92UiPolishStrings.sensorColorPipelineTitle,
                      onPressed: () {},
                    ),
                    child: const SizedBox.shrink(),
                  ),
                  FilmicAdvancedDisclosure(
                    headerKey: enlargerKey,
                    title: S92UiPolishStrings.chemistryPrintEnlargerTitle,
                    svgPathData: FilmicSpectralAndLutSvgPaths.modeEnlargerPath,
                    infoButton: FilmicConceptInfoButton(
                      buttonKey: enlargerInfoKey,
                      topicLabel:
                          S92UiPolishStrings.chemistryPrintEnlargerTitle,
                      onPressed: () {},
                    ),
                    child: const SizedBox.shrink(),
                  ),
                ],
              ),
            ),
          ),
        ),
      );
      expect(tester.takeException(), isNull);

      for (final title in const <String>[
        S92UiPolishStrings.sensorColorPipelineTitle,
        S92UiPolishStrings.chemistryPrintEnlargerTitle,
      ]) {
        final paragraph = tester.renderObject<RenderParagraph>(
          find.text(title),
        );
        expect(
          paragraph.didExceedMaxLines,
          isFalse,
          reason:
              '"$title" must not truncate at ${dockWidth}dp when summary is null',
        );
      }

      final checkCenterX = tester.getCenter(find.byType(AnimatedContainer)).dx;
      expect(checkCenterX, closeTo(expectedTrailingCenterX, axisTolerance));
      final chevrons = find.byType(AnimatedRotation);
      expect(chevrons, findsNWidgets(2));
      for (var i = 0; i < 2; i += 1) {
        expect(
          tester.getCenter(chevrons.at(i)).dx,
          closeTo(checkCenterX, axisTolerance),
        );
      }
    },
  );

  testWidgets(
    'FilmicAdvancedDisclosure auto-expands when initiallyExpanded flips false to true while mounted',
    (tester) async {
      const headerKey = Key('s92_auto_expand_header');
      const bodyMarker = 'Filter Stack Dynamic Body';
      var initiallyExpanded = false;
      String? summary;
      late StateSetter updateHost;

      await tester.pumpWidget(
        MaterialApp(
          theme: FilmicTheme.buildDarkTheme(),
          home: Scaffold(
            body: StatefulBuilder(
              builder: (context, setState) {
                updateHost = setState;
                return FilmicAdvancedDisclosure(
                  headerKey: headerKey,
                  title: S92UiPolishStrings.chemistryFilterStackTitle,
                  svgPathData: FilmicSpectralAndLutSvgPaths.layersDetailPath,
                  summary: summary,
                  hasNonDefaultValue: initiallyExpanded,
                  initiallyExpanded: initiallyExpanded,
                  child: const Text(bodyMarker),
                );
              },
            ),
          ),
        ),
      );
      expect(find.text(bodyMarker), findsNothing);

      updateHost(() {
        initiallyExpanded = true;
        summary = '1';
      });
      await tester.pump();
      expect(
        find.text(bodyMarker),
        findsOneWidget,
        reason: 'Flipping initiallyExpanded false -> true must open disclosure',
      );

      // Manual collapse stays collapsed on subsequent summary updates while true.
      await tester.tap(find.byKey(headerKey));
      await tester.pump();
      expect(find.text(bodyMarker), findsNothing);

      updateHost(() => summary = '2');
      await tester.pump();
      expect(
        find.text(bodyMarker),
        findsNothing,
        reason: 'Staying true must respect manual user collapse',
      );
    },
  );

  test(
    'resolveFilmLabConceptPreviewSourceBytes returns null for already-graded selected photo instead of leaking unrelated frames',
    () async {
      const synthWidth = 32;
      const synthHeight = 24;
      const synthIso = 200;
      const synthShutterS = 1.0 / 125.0;
      const synthFocusM = 1.5;
      const photoFileName = 's92_concept_preview_source.dng';

      final container = createTestContainer();
      await selectCalibrationBench(container);
      final bridge = container.read(filmicBridgeServiceProvider);
      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      final rawDng = bridge.exportSyntheticDng(
        scene: SyntheticScenePreset.colorCheckerStudio,
        width: synthWidth,
        height: synthHeight,
        iso: synthIso,
        shutterSpeedS: synthShutterS,
        focusDistanceM: synthFocusM,
      );
      expect(
        ctrl.importExternalPhotoBytes(
          bytes: rawDng,
          fileName: photoFileName,
          openInFilmLab: true,
        ),
        isTrue,
      );
      await ctrl.waitForPendingCaptureFlushes();

      final photoState = container.read(filmicStudioControllerProvider);
      expect(photoState.filmLabGradesSelectedPhoto, isTrue);
      expect(photoState.capturedRoll, isNotEmpty);
      expect(
        photoState.capturedRoll.first.summary.hasInMemoryUngradedPreview,
        isTrue,
      );
      final gradedBytes = photoState.capturedRoll.first.summary.previewBmpBytes;
      final ungradedBytes =
          photoState.capturedRoll.first.summary.ungradedBmpBytes;

      // When the selected photo is already graded, never fall through to live/roll frames.
      expect(
        resolveFilmLabConceptPreviewSourceBytes(
          studioState: photoState,
          analysisSourceBytes: gradedBytes,
          analysisSourceAlreadyGraded: true,
        ),
        isNull,
      );

      // When ungraded bytes for the selected photo exist, return them verbatim.
      expect(
        resolveFilmLabConceptPreviewSourceBytes(
          studioState: photoState,
          analysisSourceBytes: ungradedBytes,
          analysisSourceAlreadyGraded: false,
        ),
        same(ungradedBytes),
      );

      // In live Film Lab mode (not grading a selected photo), fall back to live/roll bytes.
      ctrl
        ..finishPhotoEdit(keepChanges: false)
        ..selectWorkspace(WorkspaceTab.filmLab);
      final liveState = container.read(filmicStudioControllerProvider);
      expect(liveState.filmLabGradesSelectedPhoto, isFalse);
      expect(
        resolveFilmLabConceptPreviewSourceBytes(
          studioState: liveState,
          analysisSourceBytes: null,
          analysisSourceAlreadyGraded: false,
        ),
        isNotNull,
      );
    },
  );
}
