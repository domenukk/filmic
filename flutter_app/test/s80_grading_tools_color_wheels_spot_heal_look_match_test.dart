import 'dart:math' as math;
import 'dart:typed_data';

import 'package:filmic/src/core/constants/grading_tools_constants.dart';
import 'package:filmic/src/core/models/recipe_extensions.dart';
import 'package:filmic/src/features/darkroom/selective_paste_look_dialog.dart';
import 'package:filmic/src/features/film_lab/color_balance_wheels_widget.dart';
import 'package:filmic/src/features/film_lab/film_lab_canvas_tool_overlay.dart';
import 'package:filmic/src/features/film_lab/grain_and_optics_panel.dart';
import 'package:filmic/src/features/film_lab/hsl_color_mixer_panel.dart';
import 'package:filmic/src/features/film_lab/photo_look_match_sheet.dart';
import 'package:filmic/src/features/film_lab/split_toning_panel.dart';
import 'package:filmic/src/rust/color_science/advanced_color.dart';
import 'package:filmic/src/rust/color_science/look_extract.dart';
import 'package:filmic/src/rust/color_science/spot_heal.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/rust/recipe.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/haptic_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

FilmRecipe _neutralRecipe() =>
    const FilmicBridgeService().presetForStock(FilmStockId.standard).recipe;

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    filmLabCanvasToolNotifier.value = const FilmLabCanvasToolState();
  });

  group('ColorBalanceWheelsWidget responsive layouts', () {
    testWidgets(
      'shows 3 side-by-side wheels on tablet/desktop width and updates vectors',
      (tester) async {
        double shadowHue = 0.0;
        double shadowSat = 0.0;
        double midHue = 0.0;
        double midSat = 0.0;
        double midLuma = 0.0;
        var resetCount = 0;

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SizedBox(
                width: 420.0,
                child: StatefulBuilder(
                  builder: (context, setState) => ColorBalanceWheelsWidget(
                    shadows: ColorBalanceWheelValue(
                      hueDeg: shadowHue,
                      saturation: shadowSat,
                      luma: 0.0,
                    ),
                    midtones: ColorBalanceWheelValue(
                      hueDeg: midHue,
                      saturation: midSat,
                      luma: midLuma,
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
                    onMidtonesWheelChanged: (h, s) => setState(() {
                      midHue = h;
                      midSat = s;
                    }),
                    onMidtonesLumaChanged: (l) => setState(() => midLuma = l),
                    onHighlightsWheelChanged: (_, _) {},
                    onHighlightsLumaChanged: (_) {},
                    onResetAll: () => setState(() {
                      shadowHue = 0.0;
                      shadowSat = 0.0;
                      midHue = 0.0;
                      midSat = 0.0;
                      midLuma = 0.0;
                      resetCount += 1;
                    }),
                  ),
                ),
              ),
            ),
          ),
        );

        expect(find.byKey(GradingToolsKeys.colorWheelShadows), findsOneWidget);
        expect(find.byKey(GradingToolsKeys.colorWheelMidtones), findsOneWidget);
        expect(
          find.byKey(GradingToolsKeys.colorWheelHighlights),
          findsOneWidget,
        );

        final midRect = tester.getRect(
          find.byKey(GradingToolsKeys.colorWheelMidtones),
        );
        await tester.tapAt(midRect.center + Offset(midRect.width * 0.30, 0.0));
        await tester.pumpAndSettle();
        expect(midSat, greaterThan(0.35));

        final lumaRect = tester.getRect(
          find.byKey(GradingToolsKeys.colorWheelMidtonesLuma),
        );
        await tester.tapAt(Offset(lumaRect.center.dx, lumaRect.top + 8.0));
        await tester.pumpAndSettle();
        expect(midLuma, greaterThan(0.15));

        await tester.tap(find.byKey(GradingToolsKeys.colorWheelsResetButton));
        await tester.pumpAndSettle();
        expect(resetCount, equals(1));
        expect(midSat, equals(0.0));
        expect(midLuma, equals(0.0));
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'collapses to 1 wheel + 3 zone tabs cleanly at 320dp portrait width',
      (tester) async {
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SizedBox(
                width: 300.0,
                child: ColorBalanceWheelsWidget(
                  shadows: const ColorBalanceWheelValue(
                    hueDeg: 210.0,
                    saturation: 0.25,
                    luma: -0.05,
                  ),
                  midtones: const ColorBalanceWheelValue(
                    hueDeg: 0.0,
                    saturation: 0.0,
                    luma: 0.0,
                  ),
                  highlights: const ColorBalanceWheelValue(
                    hueDeg: 40.0,
                    saturation: 0.18,
                    luma: 0.04,
                  ),
                  onShadowsWheelChanged: (_, _) {},
                  onShadowsLumaChanged: (_) {},
                  onMidtonesWheelChanged: (_, _) {},
                  onMidtonesLumaChanged: (_) {},
                  onHighlightsWheelChanged: (_, _) {},
                  onHighlightsLumaChanged: (_) {},
                ),
              ),
            ),
          ),
        );

        expect(find.byKey(GradingToolsKeys.colorWheelMidtones), findsOneWidget);
        expect(find.byKey(GradingToolsKeys.colorWheelShadows), findsNothing);

        await tester.tap(find.byKey(GradingToolsKeys.colorWheelShadowsTab));
        await tester.pumpAndSettle();
        expect(find.byKey(GradingToolsKeys.colorWheelShadows), findsOneWidget);
        expect(tester.takeException(), isNull);
      },
    );

    test(
      'perceptual radial curve expands low-saturation precision and round-trips',
      () {
        const lowSat = 0.10;
        const minExpandedLowRadius = 0.18;
        const roundTripEps = 1e-6;
        final lowR = colorWheelDisplayRadiusFromSaturation(lowSat);
        expect(lowR, greaterThan(minExpandedLowRadius));
        expect(
          colorWheelSaturationFromDisplayRadius(lowR),
          closeTo(lowSat, roundTripEps),
        );
        expect(colorWheelDisplayRadiusFromSaturation(0.0), equals(0.0));
        expect(colorWheelDisplayRadiusFromSaturation(1.0), equals(1.0));
        expect(colorWheelSaturationFromDisplayRadius(0.0), equals(0.0));
        expect(colorWheelSaturationFromDisplayRadius(1.0), equals(1.0));
      },
    );

    testWidgets(
      'drag enlarges wheel inside dock without jumping or scrolling, locks luma bar, resets to baseline on double-tap, and disposes cleanly',
      (tester) async {
        const dockWidth = 380.0;
        const previewWidth = 460.0;
        const stageHeight = 700.0;
        const scrollTailHeight = 600.0;
        const initialHue = 215.0;
        const initialSat = 0.15;
        const baselineLuma = 0.05;
        const minExpandedRatio = 1.75;
        const microDragDx = 24.0;
        const microDragDy = -10.0;
        const fineMaxSatJump = 0.22;
        const lumaDragDy = -28.0;
        const minExpandedLumaH = 160.0;
        const holdExpandWait = Duration(milliseconds: 170);
        const holdMicroDx = 4.0;
        const collapseWait = Duration(milliseconds: 220);

        addTearDown(tester.view.reset);
        tester.view.physicalSize = const Size(
          previewWidth + dockWidth,
          stageHeight,
        );
        tester.view.devicePixelRatio = 1.0;

        FilmicHapticService.instance.clearHistory();
        final scrollCtrl = ScrollController();
        addTearDown(scrollCtrl.dispose);

        var shadowHue = initialHue;
        var shadowSat = initialSat;
        var shadowLuma = baselineLuma;
        const baselineShadow = ColorBalanceWheelValue(
          hueDeg: initialHue,
          saturation: initialSat,
          luma: baselineLuma,
        );

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Row(
                children: <Widget>[
                  const SizedBox(width: previewWidth, height: stageHeight),
                  SizedBox(
                    width: dockWidth,
                    height: stageHeight,
                    child: SingleChildScrollView(
                      controller: scrollCtrl,
                      child: StatefulBuilder(
                        builder: (context, setState) => Column(
                          children: <Widget>[
                            ColorBalanceWheelsWidget(
                              shadows: ColorBalanceWheelValue(
                                hueDeg: shadowHue,
                                saturation: shadowSat,
                                luma: shadowLuma,
                              ),
                              midtones: ColorBalanceWheelValue.neutral,
                              highlights: ColorBalanceWheelValue.neutral,
                              baselineShadows: baselineShadow,
                              onShadowsWheelChanged: (h, s) => setState(() {
                                shadowHue = h;
                                shadowSat = s;
                              }),
                              onShadowsLumaChanged: (l) =>
                                  setState(() => shadowLuma = l),
                              onMidtonesWheelChanged: (_, _) {},
                              onMidtonesLumaChanged: (_) {},
                              onHighlightsWheelChanged: (_, _) {},
                              onHighlightsLumaChanged: (_) {},
                            ),
                            const SizedBox(height: scrollTailHeight),
                          ],
                        ),
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        );

        final restingRect = tester.getRect(
          find.byKey(GradingToolsKeys.colorWheelShadows),
        );
        final restingRootHeight = tester
            .getRect(find.byKey(GradingToolsKeys.colorWheelsRoot))
            .height;

        final touchStart = restingRect.topLeft + const Offset(10.0, 10.0);
        final gesture = await tester.startGesture(touchStart);
        await gesture.moveBy(const Offset(microDragDx, microDragDy));
        await tester.pump();
        await tester.pump(collapseWait);

        expect(
          find.byKey(GradingToolsKeys.colorWheelExpandedOverlay),
          findsOneWidget,
        );
        final expandedDiscRect = tester.getRect(
          find.byKey(GradingToolsKeys.colorWheelExpandedDisc),
        );
        expect(
          expandedDiscRect.width,
          greaterThan(restingRect.width * minExpandedRatio),
        );
        // Finger-anchored expansion: enlarged puck spawns directly at touchStart.dx
        // (0.0 dp horizontal jump) rather than jumping sideways to the center of the row.
        final expandedTravel = expandedDiscRect.width * 0.5 - 6.5 - 1.5;
        final displayR = colorWheelDisplayRadiusFromSaturation(initialSat);
        final rad = initialHue * math.pi / 180.0;
        final expectedPuck = Offset(
          expandedDiscRect.center.dx +
              math.cos(rad) * displayR * expandedTravel,
          expandedDiscRect.center.dy +
              math.sin(rad) * displayR * expandedTravel,
        );
        expect(
          (expectedPuck.dx - touchStart.dx).abs(),
          lessThan(0.5),
          reason:
              'Expanded wheel puck anchors horizontally directly under finger',
        );
        expect(
          tester.getRect(find.byKey(GradingToolsKeys.colorWheelsRoot)).height,
          closeTo(restingRootHeight, 0.5),
          reason: 'Zero layout shift while wheel expands',
        );
        expect(scrollCtrl.offset, equals(0.0));
        expect(
          (shadowSat - initialSat).abs(),
          lessThan(fineMaxSatJump),
          reason: 'Relative drag never jumps to initial touch-down corner',
        );

        // Move a small vertical amount too; parent scroll view stays locked.
        await gesture.moveBy(const Offset(0.0, microDragDy));
        await tester.pump();
        expect(scrollCtrl.offset, equals(0.0));

        await gesture.up();
        await tester.pump(collapseWait);
        await tester.pumpAndSettle();
        expect(
          find.byKey(GradingToolsKeys.colorWheelExpandedOverlay),
          findsNothing,
        );

        // Hold (> 140 ms) expands without crossing touch slop and allows micro-nudge.
        final satBeforeHold = shadowSat;
        final holdGesture = await tester.startGesture(restingRect.center);
        await tester.pump(holdExpandWait);
        expect(
          find.byKey(GradingToolsKeys.colorWheelExpandedDisc),
          findsOneWidget,
        );
        await holdGesture.moveBy(const Offset(holdMicroDx, 0.0));
        await tester.pump();
        expect((shadowSat - satBeforeHold).abs(), lessThan(fineMaxSatJump));
        await holdGesture.up();
        await tester.pumpAndSettle();
        expect(
          find.byKey(GradingToolsKeys.colorWheelExpandedOverlay),
          findsNothing,
        );

        // Double-tap resets straight back to stock baseline & fires detent haptic.
        FilmicHapticService.instance.clearHistory();
        await tester.tap(find.byKey(GradingToolsKeys.colorWheelShadows));
        await tester.pump(const Duration(milliseconds: 40));
        await tester.tap(find.byKey(GradingToolsKeys.colorWheelShadows));
        await tester.pumpAndSettle();
        expect(shadowHue, closeTo(initialHue, 0.5));
        expect(shadowSat, closeTo(initialSat, 0.01));
        expect(
          FilmicHapticService.instance.history,
          contains(HapticPattern.dialDetent),
        );

        // Vertical luma bar drag expands precision bar without scrolling parent.
        final lumaRect = tester.getRect(
          find.byKey(GradingToolsKeys.colorWheelShadowsLuma),
        );
        final lumaGesture = await tester.startGesture(lumaRect.center);
        await lumaGesture.moveBy(const Offset(0.0, lumaDragDy));
        await tester.pump();
        // Zero-jump on initial drag engagement; subsequent upward drag lifts lightness.
        expect(shadowLuma, closeTo(baselineLuma, 0.001));
        await lumaGesture.moveBy(const Offset(0.0, lumaDragDy));
        await tester.pump(collapseWait);
        expect(
          find.byKey(GradingToolsKeys.colorWheelExpandedLuma),
          findsOneWidget,
        );
        expect(
          find.ancestor(
            of: find.byKey(GradingToolsKeys.colorWheelExpandedOverlay),
            matching: find.byWidgetPredicate(
              (w) => w is Material && w.type == MaterialType.transparency,
            ),
          ),
          findsOneWidget,
        );
        expect(
          tester
              .getRect(find.byKey(GradingToolsKeys.colorWheelExpandedOverlay))
              .width,
          lessThanOrEqualTo(34.0),
          reason:
              'Expanded luma bar is an ultra-slim straight Vernier strip, not a rounded pill or square',
        );
        expect(
          (tester
                      .getRect(
                        find.byKey(GradingToolsKeys.colorWheelExpandedOverlay),
                      )
                      .center
                      .dx -
                  lumaRect.center.dx)
              .abs(),
          lessThan(2.0),
          reason: 'Expanded luma capsule anchors directly on the touched bar',
        );
        expect(
          tester
              .getRect(find.byKey(GradingToolsKeys.colorWheelExpandedLuma))
              .height,
          greaterThanOrEqualTo(minExpandedLumaH),
        );
        expect(scrollCtrl.offset, equals(0.0));
        expect(shadowLuma, greaterThan(baselineLuma));

        // Disposing mid-drag cleanly removes OverlayEntry without throwing.
        await tester.pumpWidget(const MaterialApp(home: SizedBox.shrink()));
        await lumaGesture.cancel();
        await tester.pumpAndSettle();
        expect(
          find.byKey(GradingToolsKeys.colorWheelExpandedOverlay),
          findsNothing,
        );
        expect(tester.takeException(), isNull);
      },
    );
  });

  group('FilmLabCanvasToolOverlay WB, Color Slice & Spot Heal interactions', () {
    testWidgets(
      'wbEyedropper shows loupe and commits manual temperature & tint',
      (tester) async {
        var recipe = _neutralRecipe();
        final notifier = ValueNotifier<FilmLabCanvasToolState>(
          const FilmLabCanvasToolState(
            mode: FilmLabCanvasToolMode.wbEyedropper,
          ),
        );
        addTearDown(notifier.dispose);

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SizedBox(
                width: 320.0,
                height: 240.0,
                child: FilmLabCanvasToolOverlay(
                  recipe: recipe,
                  gradedBytes: Uint8List.fromList(<int>[1, 2, 3]),
                  ungradedBytes: Uint8List.fromList(<int>[1, 2, 3]),
                  toolNotifier: notifier,
                  colorSampler: (_, _, _) => const SampledPhotoColor(
                    srgbR: 132,
                    srgbG: 168,
                    srgbB: 196,
                    hex: '#84A8C4',
                    oklchL: 0.69,
                    oklchC: 0.07,
                    oklchHDeg: 238.0,
                    suggestedTemperatureK: 6850.0,
                    suggestedTint: 12.0,
                  ),
                  onUpdateRecipe: (next) => recipe = next,
                ),
              ),
            ),
          ),
        );

        final gesture = await tester.startGesture(const Offset(160.0, 120.0));
        await tester.pump();
        expect(find.byKey(GradingToolsKeys.canvasToolLoupe), findsOneWidget);
        expect(find.text('6850 K'), findsOneWidget);

        await gesture.up();
        await tester.pumpAndSettle();
        expect(recipe.smartAwb, isFalse);
        expect(recipe.temperature, closeTo(6850.0, 0.5));
        expect(recipe.tint, closeTo(12.0, 0.5));
        expect(notifier.value.mode, equals(FilmLabCanvasToolMode.none));
      },
    );

    testWidgets('colorSlicePicker appends TargetedColorSlice up to cap', (
      tester,
    ) async {
      var recipe = _neutralRecipe();
      final notifier = ValueNotifier<FilmLabCanvasToolState>(
        const FilmLabCanvasToolState(
          mode: FilmLabCanvasToolMode.colorSlicePicker,
        ),
      );
      addTearDown(notifier.dispose);

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SizedBox(
              width: 320.0,
              height: 240.0,
              child: FilmLabCanvasToolOverlay(
                recipe: recipe,
                gradedBytes: Uint8List.fromList(<int>[1, 2, 3]),
                ungradedBytes: Uint8List(0),
                toolNotifier: notifier,
                colorSampler: (_, _, _) => const SampledPhotoColor(
                  srgbR: 60,
                  srgbG: 145,
                  srgbB: 82,
                  hex: '#3C9152',
                  oklchL: 0.58,
                  oklchC: 0.13,
                  oklchHDeg: 146.0,
                  suggestedTemperatureK: 5500.0,
                  suggestedTint: 0.0,
                ),
                onUpdateRecipe: (next) => recipe = next,
              ),
            ),
          ),
        ),
      );

      await tester.tapAt(const Offset(160.0, 120.0));
      await tester.pumpAndSettle();
      expect(recipe.colorSlices.length, equals(1));
      expect(recipe.colorSlices.first.targetHueDeg, closeTo(146.0, 0.1));
      expect(notifier.value.mode, equals(FilmLabCanvasToolMode.none));
    });

    testWidgets(
      'spotHeal paints capsule, suggests source, drags source ring, and exits on Done',
      (tester) async {
        var recipe = _neutralRecipe();
        final notifier = ValueNotifier<FilmLabCanvasToolState>(
          const FilmLabCanvasToolState(mode: FilmLabCanvasToolMode.spotHeal),
        );
        addTearDown(notifier.dispose);

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SizedBox(
                width: 320.0,
                height: 240.0,
                child: StatefulBuilder(
                  builder: (context, setState) => FilmLabCanvasToolOverlay(
                    recipe: recipe,
                    gradedBytes: Uint8List.fromList(<int>[1, 2, 3]),
                    ungradedBytes: Uint8List.fromList(<int>[1, 2, 3]),
                    toolNotifier: notifier,
                    spotSourceSuggester: (_, _, _, _, _, _) =>
                        const SpotHealOffsetSuggestion(
                          sourceDx: 0.25,
                          sourceDy: 0.0,
                          matchError: 0.01,
                        ),
                    onUpdateRecipe: (next) => setState(() => recipe = next),
                  ),
                ),
              ),
            ),
          ),
        );

        await tester.tapAt(const Offset(160.0, 120.0));
        await tester.pumpAndSettle();
        expect(recipe.spotHeals.length, equals(1));
        expect(recipe.spotHeals.first.sourceDx, closeTo(0.25, 0.01));

        // Drag the source ring (center at x = 0.75 * 320 = 240, y = 120) upward.
        await tester.dragFrom(
          const Offset(240.0, 120.0),
          const Offset(0.0, -48.0),
        );
        await tester.pumpAndSettle();
        expect(recipe.spotHeals.first.sourceDy, lessThan(-0.12));

        await tester.tap(find.byKey(GradingToolsKeys.canvasToolDoneButton));
        await tester.pumpAndSettle();
        expect(notifier.value.mode, equals(FilmLabCanvasToolMode.none));
      },
    );
  });

  group('Panels, Look Match, and Selective Paste Look', () {
    testWidgets(
      'HslColorMixerPanel, SplitToningPanel, and GrainAndOpticsPanel render cleanly on 390dp phone',
      (tester) async {
        var recipe = _neutralRecipe().copyWith(
          colorSlices: const <TargetedColorSlice>[
            TargetedColorSlice(
              targetHueDeg: 142.0,
              targetChroma: 0.12,
              targetLightness: 0.56,
              smoothnessDeg: 28.0,
              hueShiftDeg: 0.0,
              saturationDelta: -0.20,
              lightnessDelta: 0.0,
              uniformity: 0.25,
              isolateRangePreview: false,
            ),
          ],
          spotHeals: const <SpotHealStroke>[
            SpotHealStroke(
              startX: 0.4,
              startY: 0.4,
              endX: 0.4,
              endY: 0.4,
              radius: 0.04,
              feather: 0.35,
              sourceDx: 0.15,
              sourceDy: 0.0,
              opacity: 1.0,
              mode: SpotHealMode.heal,
            ),
          ],
        );

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SingleChildScrollView(
                child: SizedBox(
                  width: 390.0,
                  child: StatefulBuilder(
                    builder: (context, setState) => Column(
                      children: <Widget>[
                        HslColorMixerPanel(
                          recipe: recipe,
                          onUpdateRecipe: (next) =>
                              setState(() => recipe = next),
                        ),
                        SplitToningPanel(
                          recipe: recipe,
                          onUpdateRecipe: (next) =>
                              setState(() => recipe = next),
                        ),
                        GrainAndOpticsPanel(
                          recipe: recipe,
                          isEditingPhoto: true,
                          onUpdateRecipe: (next) =>
                              setState(() => recipe = next),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ),
        );

        expect(find.byKey(GradingToolsKeys.wbEyedropperButton), findsOneWidget);
        expect(
          find.byKey(GradingToolsKeys.colorSlicePickerButton),
          findsOneWidget,
        );
        expect(
          find.byKey(GradingToolsKeys.hslRowColorPickerShortcut),
          findsOneWidget,
        );
        expect(
          find.byKey(GradingToolsKeys.colorSliceHueRangeBar),
          findsOneWidget,
        );
        expect(find.byKey(GradingToolsKeys.colorWheelsRoot), findsOneWidget);
        expect(
          find.byKey(GradingToolsKeys.spotHealToggleButton),
          findsOneWidget,
        );

        // Tapping the HSL row eyedropper shortcut enters colorSlicePicker mode.
        await tester.tap(
          find.byKey(GradingToolsKeys.hslRowColorPickerShortcut),
        );
        await tester.pump();
        expect(
          filmLabCanvasToolNotifier.value.mode,
          equals(FilmLabCanvasToolMode.colorSlicePicker),
        );
        await tester.tap(
          find.byKey(GradingToolsKeys.hslRowColorPickerShortcut),
        );
        await tester.pump();
        expect(
          filmLabCanvasToolNotifier.value.mode,
          equals(FilmLabCanvasToolMode.none),
        );

        // Tapping the hue-range spectrum bar scrubs the slice's target hue.
        final barRect = tester.getRect(
          find.byKey(GradingToolsKeys.colorSliceHueRangeBar),
        );
        await tester.tapAt(
          Offset(barRect.left + barRect.width * 0.75, barRect.center.dy),
        );
        await tester.pump();
        expect(recipe.colorSlices.first.targetHueDeg, closeTo(270.0, 5.0));

        await tester.tap(find.byKey(GradingToolsKeys.colorSliceIsolateToggle));
        await tester.pumpAndSettle();
        expect(recipe.colorSlices.first.isolateRangePreview, isTrue);
        expect(
          recipe
              .withoutRangeIsolationPreview()
              .colorSlices
              .first
              .isolateRangePreview,
          isFalse,
        );

        await tester.ensureVisible(
          find.byKey(GradingToolsKeys.spotHealUndoButton),
        );
        await tester.tap(find.byKey(GradingToolsKeys.spotHealUndoButton));
        await tester.pumpAndSettle();
        expect(recipe.spotHeals, isEmpty);
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'PhotoLookMatchControls renders extracted swatches and applies LUT cleanly',
      (tester) async {
        String? importedLut;
        var appliedCount = 0;
        final sampleLook = ExtractedPhotoLook(
          recipe: _neutralRecipe().copyWith(contrast: 1.15),
          cubeLutText:
              'LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n',
          shadowSwatchHex: '#23303B',
          midtoneSwatchHex: '#8C7A68',
          highlightSwatchHex: '#EFE4D2',
          paletteHexes: const <String>['#23303B', '#8C7A68', '#EFE4D2'],
          summary: 'Cool shadows · golden highlights · crisp contrast',
          estimatedContrast: 1.15,
          estimatedSaturation: 1.04,
          estimatedGrain: 0.08,
        );

        await tester.pumpWidget(
          ProviderScope(
            child: MaterialApp(
              home: Scaffold(
                body: SizedBox(
                  width: 320.0,
                  child: PhotoLookMatchControls(
                    initialExtractedLook: sampleLook,
                    onImportCustomCubeLut: (lut) => importedLut = lut,
                    onApplied: () => appliedCount += 1,
                  ),
                ),
              ),
            ),
          ),
        );

        expect(find.textContaining('Cool shadows'), findsOneWidget);
        await tester.tap(find.byKey(GradingToolsKeys.matchLookApplyLutButton));
        await tester.pumpAndSettle();
        expect(importedLut, contains('LUT_3D_SIZE 2'));
        expect(appliedCount, equals(1));
      },
    );

    testWidgets(
      'Selective paste dialog and mergeSelectiveLookFrom isolate categories',
      (tester) async {
        final base = _neutralRecipe().copyWith(
          temperature: 5200.0,
          exposureCompensation: -0.3,
          saturation: 1.0,
          grainAmount: 0.05,
          spotHeals: const <SpotHealStroke>[],
        );
        final source = _neutralRecipe().copyWith(
          filmStock: FilmStockId.golden200,
          stockIntensity: 0.72,
          temperature: 7100.0,
          exposureCompensation: 0.8,
          saturation: 1.24,
          grainAmount: 0.30,
          spotHeals: const <SpotHealStroke>[
            SpotHealStroke(
              startX: 0.5,
              startY: 0.5,
              endX: 0.5,
              endY: 0.5,
              radius: 0.05,
              feather: 0.35,
              sourceDx: 0.1,
              sourceDy: 0.0,
              opacity: 1.0,
              mode: SpotHealMode.heal,
            ),
          ],
        );

        final merged = base.mergeSelectiveLookFrom(
          source,
          const <RecipeCopyCategory>{RecipeCopyCategory.filmStockAndColor},
        );
        expect(merged.stockIntensity, closeTo(0.72, 1e-4));
        expect(merged.saturation, closeTo(1.24, 1e-4));
        expect(merged.temperature, closeTo(5200.0, 1e-4));
        expect(merged.grainAmount, closeTo(0.05, 1e-4));
        expect(merged.spotHeals, isEmpty);

        Set<RecipeCopyCategory>? chosen;
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Builder(
                builder: (context) => ElevatedButton(
                  onPressed: () async {
                    chosen = await showSelectivePasteLookDialog(
                      context,
                      sourceLabel: 'Golden 200',
                      hasSpotHeals: true,
                    );
                  },
                  child: const Text('Open'),
                ),
              ),
            ),
          ),
        );
        await tester.tap(find.text('Open'));
        await tester.pumpAndSettle();
        expect(
          find.byKey(GradingToolsKeys.selectivePasteDialog),
          findsOneWidget,
        );
        await tester.tap(find.text(GradingToolsStrings.copyCategorySpotHeals));
        await tester.pumpAndSettle();
        await tester.tap(
          find.byKey(GradingToolsKeys.selectivePasteConfirmButton),
        );
        await tester.pumpAndSettle();
        expect(chosen, contains(RecipeCopyCategory.spotHeals));
        expect(chosen, contains(RecipeCopyCategory.filmStockAndColor));
      },
    );
  });
}
