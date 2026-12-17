import 'dart:typed_data';

import 'package:filmic/src/core/constants/filmic_widget_keys.dart';
import 'package:filmic/src/core/constants/grading_tools_constants.dart';
import 'package:filmic/src/core/constants/layout_constants.dart';
import 'package:filmic/src/core/constants/s92_ui_simplification_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/core/theme/filmic_theme.dart';
import 'package:filmic/src/features/film_lab/color_balance_wheels_widget.dart';
import 'package:filmic/src/features/film_lab/film_lab_canvas_tool_bar.dart';
import 'package:filmic/src/features/film_lab/film_lab_canvas_tool_overlay.dart';
import 'package:filmic/src/features/film_lab/film_lab_workspace.dart';
import 'package:filmic/src/rust/color_science/advanced_color.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/filmic_bridge_grading_tools.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _portraitPhoneViewport = Size(390.0, 844.0);
const Size _unfoldedDockViewport = Size(841.0, 701.0);
const Size _overlayBoxSize = Size(320.0, 240.0);
const double _tabletWheelsWidth = 420.0;
const Duration _pumpStep = Duration(milliseconds: 60);
const Duration _settleStep = Duration(milliseconds: 280);
const int _sidewaysCounterTurns = -1;
const int _sampleR = 132;
const int _sampleG = 168;
const int _sampleB = 196;
const double _sampleL = 0.69;
const double _sampleC = 0.07;
const double _sampleH = 238.0;
const double _sampleTempK = 6850.0;
const double _sampleTint = 12.0;
const String _sampleHex = '#84A8C4';

Future<void> _pumpFilmLab(
  WidgetTester tester,
  ProviderContainer container, {
  required Size viewport,
}) async {
  tester.view.physicalSize = viewport;
  tester.view.devicePixelRatio = 1.0;
  await tester.pumpWidget(
    UncontrolledProviderScope(
      container: container,
      child: MaterialApp(
        theme: FilmicTheme.buildDarkTheme(),
        home: const Scaffold(body: FilmLabWorkspace()),
      ),
    ),
  );
  await tester.pump(_pumpStep);
  await tester.pump(_settleStep);
}

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  testWidgets(
    'Portrait Film Lab shows scroll-more cue and scrollbar on open, scrolls on tap, and fades cue at bottom',
    (tester) async {
      addTearDown(tester.view.reset);
      final container = createTestContainer();
      addTearDown(container.dispose);

      await _pumpFilmLab(
        tester,
        container,
        viewport: _portraitPhoneViewport,
      );

      final cueFinder = find.byKey(FilmicFilmLabKeys.filmLabScrollMoreCue);
      expect(cueFinder, findsOneWidget);

      final cueOpacityFinder = find
          .ancestor(
            of: cueFinder,
            matching: find.byType(AnimatedOpacity),
          )
          .first;
      expect(cueOpacityFinder, findsOneWidget);
      expect(
        tester.widget<AnimatedOpacity>(cueOpacityFinder).opacity,
        equals(1.0),
        reason: 'Portrait Tone tab overflows and must show scroll-more cue',
      );

      final activeSection =
          container.read(filmicStudioControllerProvider).activeFilmLabSection;
      final scrollFinder = find.byKey(
        FilmicFilmLabKeys.filmLabSectionScroll(activeSection.code),
      );
      expect(scrollFinder, findsOneWidget);
      final scrollWidget = tester.widget<SingleChildScrollView>(scrollFinder);
      final controller = scrollWidget.controller!;
      expect(controller.position.maxScrollExtent, greaterThan(0.0));
      expect(controller.offset, equals(0.0));

      await tester.tap(cueFinder);
      await tester.pump(_pumpStep);
      await tester.pump(_settleStep);
      expect(
        controller.offset,
        greaterThan(0.0),
        reason: 'Tapping the scroll-more cue should advance the controls list',
      );

      controller.jumpTo(controller.position.maxScrollExtent);
      await tester.pump(_pumpStep);
      await tester.pump(_settleStep);
      expect(
        tester.widget<AnimatedOpacity>(cueOpacityFinder).opacity,
        equals(0.0),
        reason: 'Scroll-more cue must fade out once scrolled to the bottom',
      );
    },
  );

  testWidgets(
    'ColorBalanceWheelsWidget caches static disc faces in RepaintBoundary and separates dynamic puck painter',
    (tester) async {
      var shadowHue = 0.0;
      var shadowSat = 0.0;
      await tester.pumpWidget(
        MaterialApp(
          theme: FilmicTheme.buildDarkTheme(),
          home: Scaffold(
            body: Center(
              child: SizedBox(
                width: _tabletWheelsWidth,
                child: StatefulBuilder(
                  builder: (context, setState) => ColorBalanceWheelsWidget(
                    shadows: ColorBalanceWheelValue(
                      hueDeg: shadowHue,
                      saturation: shadowSat,
                      luma: 0.0,
                    ),
                    midtones: const ColorBalanceWheelValue(
                      hueDeg: 0.0,
                      saturation: 0.0,
                      luma: 0.0,
                    ),
                    highlights: const ColorBalanceWheelValue(
                      hueDeg: 0.0,
                      saturation: 0.0,
                      luma: 0.0,
                    ),
                    onShadowsWheelChanged: (h, s) => setState(() {
                      shadowHue = h;
                      shadowSat = s;
                    }),
                    onShadowsLumaChanged: (_) {},
                    onMidtonesWheelChanged: (_, __) {},
                    onMidtonesLumaChanged: (_) {},
                    onHighlightsWheelChanged: (_, __) {},
                    onHighlightsLumaChanged: (_) {},
                  ),
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pump();

      final shadowsDisc = find.byKey(GradingToolsKeys.colorWheelShadows);
      expect(shadowsDisc, findsOneWidget);

      final cachedFacePaint = find.descendant(
        of: shadowsDisc,
        matching: find.byWidgetPredicate(
          (w) => w is CustomPaint && w.isComplex && !w.willChange,
        ),
      );
      expect(cachedFacePaint, findsOneWidget);
      expect(
        find.ancestor(
          of: cachedFacePaint,
          matching: find.byType(RepaintBoundary),
        ),
        findsWidgets,
      );

      final dynamicPuckPaint = find.descendant(
        of: shadowsDisc,
        matching: find.byWidgetPredicate(
          (w) => w is CustomPaint && w.willChange && !w.isComplex,
        ),
      );
      expect(dynamicPuckPaint, findsOneWidget);

      await tester.drag(shadowsDisc, const Offset(16.0, -8.0));
      await tester.pump(_settleStep);
      expect(shadowSat, greaterThan(0.0));
    },
  );

  testWidgets(
    'Sideways FilmLabCanvasToolOverlay counter-rotates sampler loupe labels upright',
    (tester) async {
      final recipe = const FilmicBridgeService()
          .presetForStock(FilmStockId.standard)
          .recipe;
      final toolNotifier = ValueNotifier<FilmLabCanvasToolState>(
        const FilmLabCanvasToolState(
          mode: FilmLabCanvasToolMode.wbEyedropper,
        ),
      );
      addTearDown(toolNotifier.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: FilmicTheme.buildDarkTheme(),
          home: Scaffold(
            body: Center(
              child: SizedBox(
                width: _overlayBoxSize.width,
                height: _overlayBoxSize.height,
                child: FilmLabCanvasToolOverlay(
                  recipe: recipe,
                  gradedBytes: Uint8List(0),
                  ungradedBytes: Uint8List(0),
                  toolNotifier: toolNotifier,
                  showFloatingBar: false,
                  labelCounterQuarterTurns: _sidewaysCounterTurns,
                  colorSampler: (_, __, ___) => const SampledPhotoColor(
                    srgbR: _sampleR,
                    srgbG: _sampleG,
                    srgbB: _sampleB,
                    hex: _sampleHex,
                    oklchL: _sampleL,
                    oklchC: _sampleC,
                    oklchHDeg: _sampleH,
                    suggestedTemperatureK: _sampleTempK,
                    suggestedTint: _sampleTint,
                  ),
                  onUpdateRecipe: (_) {},
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pump();

      final overlayCenter = tester.getCenter(
        find.byKey(GradingToolsKeys.canvasToolOverlay),
      );
      final gesture = await tester.startGesture(overlayCenter);
      await tester.pump(_pumpStep);

      final loupeFinder = find.byType(FilmLabCanvasSamplerLoupe);
      expect(loupeFinder, findsOneWidget);
      final rotatedAncestor = find.ancestor(
        of: loupeFinder,
        matching: find.byWidgetPredicate(
          (w) => w is RotatedBox && w.quarterTurns == _sidewaysCounterTurns,
        ),
      );
      expect(rotatedAncestor, findsOneWidget);

      await gesture.up();
      await tester.pump(_pumpStep);
    },
  );

  testWidgets(
    'Side-dock Overlay toggle meets 44x44 minimum touch target size',
    (tester) async {
      addTearDown(tester.view.reset);
      final container = createTestContainer();
      addTearDown(container.dispose);
      container
          .read(filmicStudioControllerProvider.notifier)
          .setTabletShutterPlacement(TabletShutterPlacement.rightSide);

      await _pumpFilmLab(
        tester,
        container,
        viewport: _unfoldedDockViewport,
      );

      final overlayToggleFinder = find.byKey(
        S92UiPolishKeys.filmLabSideDockOverlayToggle,
      );
      expect(overlayToggleFinder, findsOneWidget);
      final rect = tester.getRect(overlayToggleFinder);
      expect(
        rect.width,
        greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
      );
      expect(
        rect.height,
        greaterThanOrEqualTo(LayoutConstants.minTouchTargetSize),
      );
    },
  );

  testWidgets(
    'Nested vertical ListView in FilmLabHistoryPanel does not hijack outer scroll-more cue',
    (tester) async {
      addTearDown(tester.view.reset);
      final container = createTestContainer();
      addTearDown(container.dispose);
      final ctrl = container.read(filmicStudioControllerProvider.notifier);
      for (var i = 1; i <= 14; i++) {
        ctrl.updateRecipe(
          container
              .read(filmicStudioControllerProvider)
              .activeRecipe
              .copyWith(contrast: 0.8 + i * 0.03),
        );
      }

      // Tall viewport so the outer SingleChildScrollView has zero overflow while
      // the nested fixed-height History ListView overflows internally.
      await _pumpFilmLab(
        tester,
        container,
        viewport: const Size(1280.0, 1024.0),
      );

      final undoButton = find.byKey(FilmicFilmLabKeys.filmLabUndoButton);
      expect(undoButton, findsOneWidget);
      await tester.ensureVisible(undoButton);
      await tester.pump(_pumpStep);
      await tester.longPress(undoButton);
      await tester.pump(_settleStep);

      final historyScrollFinder = find.byKey(
        FilmicFilmLabKeys.filmLabSectionScroll('HIST'),
      );
      expect(historyScrollFinder, findsOneWidget);
      final nestedLists = find.descendant(
        of: historyScrollFinder,
        matching: find.byType(ListView),
      );
      expect(nestedLists, findsOneWidget);

      final innerScrollable = tester.state<ScrollableState>(
        find
            .descendant(
              of: nestedLists,
              matching: find.byType(Scrollable),
            )
            .first,
      );
      expect(
        innerScrollable.position.maxScrollExtent,
        greaterThan(10.0),
        reason: 'Seeded 14 history entries must overflow inner ListView',
      );
      final outerScroll = tester.widget<SingleChildScrollView>(
        historyScrollFinder,
      );
      expect(
        outerScroll.controller!.position.maxScrollExtent,
        lessThanOrEqualTo(1.0),
        reason:
            'Outer history scroll view must fit without overflow at 1024px height',
      );

      await tester.drag(nestedLists, const Offset(0.0, -120.0));
      await tester.pump(_settleStep);

      final cueOpacity = tester
          .widget<AnimatedOpacity>(
            find
                .ancestor(
                  of: find.byKey(FilmicFilmLabKeys.filmLabScrollMoreCue),
                  matching: find.byType(AnimatedOpacity),
                )
                .first,
          )
          .opacity;
      expect(
        cueOpacity,
        equals(0.0),
        reason:
            'Inner depth-1 ListView scroll metrics must not light up outer scroll-more cue',
      );
    },
  );
}
