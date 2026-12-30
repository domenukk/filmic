import 'package:filmic/main.dart' hide GravitySource, GravityVector;
import 'package:filmic/src/core/constants/grading_tools_constants.dart';
import 'package:filmic/src/core/constants/s79_grading_constants.dart';
import 'package:filmic/src/core/widgets/filmic_vector_icons.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_transport_widgets.dart';
import 'package:filmic/src/features/dials/rotary_dial_wheel.dart';
import 'package:filmic/src/features/film_lab/color_balance_wheels_widget.dart';
import 'package:filmic/src/features/film_lab/local_adjustment_masks_section.dart';
import 'package:filmic/src/features/film_lab/optical_mist_and_grad_nd_section.dart';
import 'package:filmic/src/features/film_lab/targeted_color_editor_section.dart';
import 'package:filmic/src/features/film_lab/tone_curve_canvas.dart';
import 'package:filmic/src/features/film_lab/video_timeline_scrubber.dart';
import 'package:filmic/src/features/shortcuts/filmic_shortcuts_overlay.dart';
import 'package:filmic/src/features/shortcuts/speed_key_hud_badge.dart';
import 'package:filmic/src/features/shortcuts/speed_key_scrub_controller.dart';
import 'package:filmic/src/features/shortcuts/speed_key_target.dart';
import 'package:filmic/src/features/viewfinder/viewfinder_filter_strips.dart';
import 'package:filmic/src/rust/color_science/diffusion_psf.dart'
    show OpticalMistProfile;
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const Size _desktopViewport = Size(1280.0, 800.0);
const double _compactDockWidth = 280.0;
const double _narrowPhoneWidth = 320.0;
const double _regularScrubberWidth = 480.0;
const double _minCompactRulerWidthDp = 240.0;
const double _widthJitterTolerance = 0.5;
const double _wheelUpDy = -120.0;
const double _wheelDownDy = 120.0;
const double _wheelRightDx = 120.0;
const double _initialTargetHueDeg = 120.0;
const double _floatTol = 1e-3;
const Duration _doubleTapInterval = Duration(milliseconds: 60);
const Duration _settlePump = Duration(milliseconds: 80);
const int _scrubberFrameCount = 12;
const int _scrubberDurationMs = 5000;
const int _scrubberFps = 24;
const int _scrubberWidth = 320;
const int _scrubberHeight = 240;

VideoRollItem _makeScrubberVideoClip({
  int selectedIdx = 4,
  int? selectedTimeMs = 2000,
  int? trimStartMs = 500,
  int? trimEndMs = 4500,
}) {
  const bridge = FilmicBridgeService();
  final recipe = bridge.presetForStock(FilmStockId.chrome64).recipe;
  return VideoRollItem(
    id: 'vid_s90_scrubber',
    capturedAt: DateTime.utc(2026, 12, 3, 11),
    videoFilePath: 'clip.mp4',
    fileStatus: VideoClipFileStatus.recorded,
    posterBmpBytes: Uint8List(0),
    recordedFrameBmps: List<Uint8List>.generate(
      _scrubberFrameCount,
      (_) => Uint8List(0),
    ),
    selectedPreviewFrameIndex: selectedIdx,
    selectedPreviewTimeMs: selectedTimeMs,
    trimStartMs: trimStartMs,
    trimEndMs: trimEndMs,
    width: _scrubberWidth,
    height: _scrubberHeight,
    fps: _scrubberFps,
    duration: const Duration(milliseconds: _scrubberDurationMs),
    droppedFrames: 0,
    is10BitLog: false,
    logSourceLabel: 'SDR',
    stockId: FilmStockId.chrome64,
    recipeSnapshot: recipe,
  );
}

MouseRegion _nearestMouseRegionFor(WidgetTester tester, Finder target) =>
    tester.widget<MouseRegion>(
      find.ancestor(of: target, matching: find.byType(MouseRegion)).first,
    );

void main() {
  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group(
    'S90.3/4 P1-1: Pro Speed-Key HUD Bipolar Bar, Zero Jitter, Reset & Settings Discoverability',
    () {
      test(
        'SpeedKeyTarget distinguishes origin-anchored bipolar targets from unipolar highlightRolloff/grain',
        () {
          const bridge = FilmicBridgeService();
          final baseline = bridge.presetForStock(FilmStockId.standard).recipe;
          expect(SpeedKeyTarget.highlightRolloff.isOriginAnchored, isFalse);
          expect(SpeedKeyTarget.grain.isOriginAnchored, isFalse);
          expect(
            SpeedKeyTarget.highlightRolloff.originNormalizedFor(baseline),
            isNull,
          );
          expect(SpeedKeyTarget.grain.originNormalizedFor(baseline), isNull);

          for (final target in const <SpeedKeyTarget>[
            SpeedKeyTarget.exposure,
            SpeedKeyTarget.contrast,
            SpeedKeyTarget.temperature,
            SpeedKeyTarget.tint,
            SpeedKeyTarget.shadowLift,
            SpeedKeyTarget.hdToe,
            SpeedKeyTarget.hdShoulder,
            SpeedKeyTarget.saturation,
            SpeedKeyTarget.clarity,
            SpeedKeyTarget.dehaze,
          ]) {
            expect(target.isOriginAnchored, isTrue, reason: target.name);
            final origin = target.originNormalizedFor(baseline);
            expect(origin, isNotNull, reason: target.name);
            expect(origin!, inInclusiveRange(0.0, 1.0), reason: target.name);
          }
        },
      );

      testWidgets(
        'SpeedKeyHudBadge maintains zero horizontal width jitter on Shift toggle and mounts SpeedKeyProgressPainter with bipolar origin',
        (tester) async {
          const normalSnapshot = SpeedKeyScrubSnapshot(
            target: SpeedKeyTarget.exposure,
            currentValue: 0.75,
            normalizedValue: 0.625,
            formattedValue: '+0.75 EV',
            isFineMode: false,
            didScrub: true,
            originNormalized: 0.5,
          );
          const fineSnapshot = SpeedKeyScrubSnapshot(
            target: SpeedKeyTarget.exposure,
            currentValue: 0.75,
            normalizedValue: 0.625,
            formattedValue: '+0.75 EV',
            isFineMode: true,
            didScrub: true,
            originNormalized: 0.5,
          );

          await tester.pumpWidget(
            const MaterialApp(
              home: Scaffold(
                body: Center(child: SpeedKeyHudBadge(snapshot: normalSnapshot)),
              ),
            ),
          );
          await tester.pump();
          final normalWidth = tester
              .getSize(find.byKey(FilmicViewfinderKeys.speedKeyHudBadge))
              .width;
          expect(
            find.byKey(FilmicViewfinderKeys.speedKeyHudFineBadge),
            findsNothing,
          );

          final painter =
              tester
                      .widget<CustomPaint>(
                        find.descendant(
                          of: find.byKey(FilmicViewfinderKeys.speedKeyHudBadge),
                          matching: find.byWidgetPredicate(
                            (w) =>
                                w is CustomPaint &&
                                w.painter is SpeedKeyProgressPainter,
                          ),
                        ),
                      )
                      .painter!
                  as SpeedKeyProgressPainter;
          expect(painter.originNormalized, closeTo(0.5, _floatTol));
          expect(painter.normalized, closeTo(0.625, _floatTol));

          await tester.pumpWidget(
            const MaterialApp(
              home: Scaffold(
                body: Center(child: SpeedKeyHudBadge(snapshot: fineSnapshot)),
              ),
            ),
          );
          await tester.pump();
          expect(
            find.byKey(FilmicViewfinderKeys.speedKeyHudFineBadge),
            findsOneWidget,
          );
          final fineWidth = tester
              .getSize(find.byKey(FilmicViewfinderKeys.speedKeyHudBadge))
              .width;
          expect(
            (fineWidth - normalWidth).abs(),
            lessThanOrEqualTo(_widthJitterTolerance),
          );
        },
      );

      testWidgets(
        'Speed Key hold supports secondary-button right-click reset AND double-click reset while suppressing tap-release action',
        (tester) async {
          tester.view.physicalSize = _desktopViewport;
          tester.view.devicePixelRatio = 1.0;
          await tester.binding.setSurfaceSize(_desktopViewport);
          addTearDown(() {
            tester.view.resetPhysicalSize();
            tester.view.resetDevicePixelRatio();
            tester.binding.setSurfaceSize(null);
          });

          final container = createTestContainer();
          addTearDown(container.dispose);
          await tester.runAsync(() => selectCalibrationBench(container));
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          ctrl.selectWorkspace(WorkspaceTab.filmLab);
          ctrl.selectFilmLabSection(FilmLabSection.hslColorMixer);

          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: const FilmicCameraApp(),
            ),
          );
          await tester.pumpAndSettle();

          final baselineContrast = ctrl.activeFilmSimBaselineRecipe.contrast;

          // 1. Right-click reset during Speed Key `2` (Contrast) hold.
          ctrl.updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(contrast: 1.6),
          );
          await tester.pump();
          await tester.sendKeyDownEvent(LogicalKeyboardKey.digit2);
          await tester.pump();
          expect(
            find.byKey(FilmicViewfinderKeys.speedKeyGestureLayer),
            findsOneWidget,
          );
          final layerCenter = tester.getCenter(
            find.byKey(FilmicViewfinderKeys.speedKeyGestureLayer),
          );
          final rightClick = await tester.startGesture(
            layerCenter,
            kind: PointerDeviceKind.mouse,
            buttons: kSecondaryMouseButton,
          );
          await rightClick.up();
          await tester.sendKeyUpEvent(LogicalKeyboardKey.digit2);
          await tester.pumpAndSettle();

          expect(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .contrast,
            closeTo(baselineContrast, _floatTol),
          );
          // Tap-release action (`2` -> toneCurves) must be suppressed because reset marked didScrub.
          expect(
            container.read(filmicStudioControllerProvider).activeFilmLabSection,
            equals(FilmLabSection.hslColorMixer),
          );

          // 2. Double-click reset during Speed Key `2` hold.
          ctrl.updateRecipe(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .copyWith(contrast: 1.7),
          );
          await tester.pump();
          await tester.sendKeyDownEvent(LogicalKeyboardKey.digit2);
          await tester.pump();
          final click1 = await tester.startGesture(
            layerCenter,
            kind: PointerDeviceKind.mouse,
          );
          await click1.up();
          await tester.pump(_doubleTapInterval);
          final click2 = await tester.startGesture(
            layerCenter,
            kind: PointerDeviceKind.mouse,
          );
          await click2.up();
          await tester.sendKeyUpEvent(LogicalKeyboardKey.digit2);
          await tester.pumpAndSettle();

          expect(
            container
                .read(filmicStudioControllerProvider)
                .activeRecipe
                .contrast,
            closeTo(baselineContrast, _floatTol),
          );
          expect(
            container.read(filmicStudioControllerProvider).activeFilmLabSection,
            equals(FilmLabSection.hslColorMixer),
          );
        },
      );

      testWidgets(
        'Settings Keyboard Shortcuts footer button opens FilmicShortcutsOverlay modal',
        (tester) async {
          tester.view.physicalSize = _desktopViewport;
          tester.view.devicePixelRatio = 1.0;
          await tester.binding.setSurfaceSize(_desktopViewport);
          addTearDown(() {
            tester.view.resetPhysicalSize();
            tester.view.resetDevicePixelRatio();
            tester.binding.setSurfaceSize(null);
          });

          final container = createTestContainer();
          addTearDown(container.dispose);
          final ctrl = container.read(filmicStudioControllerProvider.notifier);
          ctrl.selectWorkspace(WorkspaceTab.diagnostics);

          await tester.pumpWidget(
            UncontrolledProviderScope(
              container: container,
              child: const FilmicCameraApp(),
            ),
          );
          await tester.pumpAndSettle();

          final shortcutsBtn = find.byKey(
            FilmicSettingsKeys.settingsKeyboardShortcutsButton,
          );
          await tester.ensureVisible(shortcutsBtn);
          expect(shortcutsBtn, findsOneWidget);
          await tester.tap(shortcutsBtn);
          await tester.pumpAndSettle();

          expect(find.byType(FilmicShortcutsOverlay), findsOneWidget);
        },
      );
    },
  );

  group(
    'S90.3/4 P1-3: Compact < 360 dp VideoTimelineScrubberBar Stacked Layout',
    () {
      for (final width in const <double>[
        _compactDockWidth,
        _narrowPhoneWidth,
      ]) {
        testWidgets(
          'width ${width.round()} dp stacks ruler on full-width row (>= 240 dp) with zero overflow',
          (tester) async {
            final clip = _makeScrubberVideoClip();
            await tester.pumpWidget(
              MaterialApp(
                theme: FilmicTheme.buildDarkTheme(),
                home: Scaffold(
                  body: Center(
                    child: SizedBox(
                      width: width,
                      child: VideoTimelineScrubberBar(
                        clip: clip,
                        onSelectFrame: (_) {},
                        onToggleKeyframe: () {},
                        onSeekTimeMs: (_) {},
                        onStepFrame: (_) {},
                        onDragTrimStartMs: (_) {},
                        onDragTrimEndMs: (_) {},
                        onToggleTrimStart: () {},
                        onToggleTrimEnd: () {},
                        onSelectSpeed: (_) {},
                      ),
                    ),
                  ),
                ),
              ),
            );
            await tester.pump(_settlePump);

            expect(tester.takeException(), isNull);
            final rulerFinder = find.byKey(
              FilmicFilmLabKeys.videoTimelineScrubRuler,
            );
            final readoutFinder = find.byKey(
              FilmicFilmLabKeys.videoFrameScrubberReadout,
            );
            expect(rulerFinder, findsOneWidget);
            expect(readoutFinder, findsOneWidget);

            final rulerRect = tester.getRect(rulerFinder);
            final readoutRect = tester.getRect(readoutFinder);
            expect(
              rulerRect.width,
              greaterThanOrEqualTo(_minCompactRulerWidthDp),
            );
            // Ruler sits cleanly above the controls row (non-overlapping).
            expect(rulerRect.bottom, lessThanOrEqualTo(readoutRect.top + 1.0));
          },
        );
      }

      testWidgets('width >= 360 dp preserves single-row inline ruler layout', (
        tester,
      ) async {
        final clip = _makeScrubberVideoClip();
        await tester.pumpWidget(
          MaterialApp(
            theme: FilmicTheme.buildDarkTheme(),
            home: Scaffold(
              body: Center(
                child: SizedBox(
                  width: _regularScrubberWidth,
                  child: VideoTimelineScrubberBar(
                    clip: clip,
                    onSelectFrame: (_) {},
                    onToggleKeyframe: () {},
                    onSeekTimeMs: (_) {},
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump(_settlePump);

        final rulerRect = tester.getRect(
          find.byKey(FilmicFilmLabKeys.videoTimelineScrubRuler),
        );
        final readoutRect = tester.getRect(
          find.byKey(FilmicFilmLabKeys.videoFrameScrubberReadout),
        );
        // Same row: vertical center overlaps.
        expect(
          (rulerRect.center.dy - readoutRect.center.dy).abs(),
          lessThan(LayoutConstants.space12),
        );
      });
    },
  );

  group(
    'S90.3/4 P1-2: Multi-Modal Mouse Drag, Wheel, Hover Cursor & Double-Tap Reset',
    () {
      testWidgets(
        'ColorBalanceWheelsWidget luma bar & wheel disc support hover cursors, wheel stepping (coarse + Shift fine), and double-tap reset',
        (tester) async {
          var shadows = ColorBalanceWheelValue.neutral;
          await tester.pumpWidget(
            MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: StatefulBuilder(
                  builder: (context, setState) => Center(
                    child: SizedBox(
                      width: 440.0,
                      child: ColorBalanceWheelsWidget(
                        shadows: shadows,
                        midtones: ColorBalanceWheelValue.neutral,
                        highlights: ColorBalanceWheelValue.neutral,
                        onShadowsWheelChanged: (h, s) => setState(
                          () => shadows = ColorBalanceWheelValue(
                            hueDeg: h,
                            saturation: s,
                            luma: shadows.luma,
                          ),
                        ),
                        onShadowsLumaChanged: (l) => setState(
                          () => shadows = ColorBalanceWheelValue(
                            hueDeg: shadows.hueDeg,
                            saturation: shadows.saturation,
                            luma: l,
                          ),
                        ),
                        onMidtonesWheelChanged: (_, _) {},
                        onMidtonesLumaChanged: (_) {},
                        onHighlightsWheelChanged: (_, _) {},
                        onHighlightsLumaChanged: (_) {},
                      ),
                    ),
                  ),
                ),
              ),
            ),
          );
          await tester.pump();

          final wheelFinder = find.byKey(GradingToolsKeys.colorWheelShadows);
          final lumaFinder = find.byKey(GradingToolsKeys.colorWheelShadowsLuma);
          expect(
            _nearestMouseRegionFor(tester, wheelFinder).cursor,
            equals(SystemMouseCursors.grab),
          );
          expect(
            _nearestMouseRegionFor(tester, lumaFinder).cursor,
            equals(SystemMouseCursors.resizeUpDown),
          );

          // Coarse mouse wheel up steps luma up.
          final mouse = TestPointer(1, PointerDeviceKind.mouse);
          final lumaCenter = tester.getCenter(lumaFinder);
          await tester.sendEventToBinding(mouse.hover(lumaCenter));
          await tester.sendEventToBinding(
            mouse.scroll(const Offset(0.0, _wheelUpDy)),
          );
          await tester.pump();
          final afterCoarse = shadows.luma;
          expect(afterCoarse, greaterThan(0.0));

          // Shift + mouse wheel steps finely (< coarse delta).
          await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
          await tester.sendEventToBinding(
            mouse.scroll(const Offset(0.0, _wheelUpDy)),
          );
          await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
          await tester.pump();
          final fineDelta = shadows.luma - afterCoarse;
          expect(fineDelta, greaterThan(0.0));
          expect(fineDelta, lessThan(afterCoarse));

          // Double-tap resets luma back to baseline 0.0.
          await tester.tapAt(lumaCenter);
          await tester.pump(_doubleTapInterval);
          await tester.tapAt(lumaCenter);
          await tester.pumpAndSettle();
          expect(shadows.luma, closeTo(0.0, _floatTol));
        },
      );

      testWidgets(
        'TargetedColorEditorSection hue bar supports resizeLeftRight cursor, drag, wheel + Shift fine step, and double-tap reset',
        (tester) async {
          const bridge = FilmicBridgeService();
          var recipe = bridge
              .presetForStock(FilmStockId.standard)
              .recipe
              .copyWith(
                colorSlices: const <TargetedColorSlice>[
                  TargetedColorSlice(
                    targetHueDeg: _initialTargetHueDeg,
                    targetChroma: 0.14,
                    targetLightness: 0.62,
                    smoothnessDeg: 28.0,
                    hueShiftDeg: 0.0,
                    saturationDelta: 0.0,
                    lightnessDelta: 0.0,
                    uniformity: 0.0,
                    isolateRangePreview: false,
                  ),
                ],
              );
          await tester.pumpWidget(
            MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: StatefulBuilder(
                  builder: (context, setState) => SingleChildScrollView(
                    child: TargetedColorEditorSection(
                      recipe: recipe,
                      onUpdateRecipe: (next) => setState(() => recipe = next),
                    ),
                  ),
                ),
              ),
            ),
          );
          await tester.pump();

          final barFinder = find.byKey(GradingToolsKeys.colorSliceHueRangeBar);
          expect(
            _nearestMouseRegionFor(tester, barFinder).cursor,
            equals(SystemMouseCursors.resizeLeftRight),
          );

          final barCenter = tester.getCenter(barFinder);
          final mouse = TestPointer(2, PointerDeviceKind.mouse);
          await tester.sendEventToBinding(mouse.hover(barCenter));
          await tester.sendEventToBinding(
            mouse.scroll(const Offset(0.0, _wheelUpDy)),
          );
          await tester.pump();
          final afterCoarse = recipe.colorSlices.first.targetHueDeg;
          expect(afterCoarse, closeTo(_initialTargetHueDeg + 5.0, _floatTol));

          await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
          await tester.sendEventToBinding(
            mouse.scroll(const Offset(0.0, _wheelUpDy)),
          );
          await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
          await tester.pump();
          expect(
            recipe.colorSlices.first.targetHueDeg,
            closeTo(_initialTargetHueDeg + 6.0, _floatTol),
          );

          // Double-tap resets target hue back to initial anchor.
          await tester.tapAt(barCenter);
          await tester.pump(_doubleTapInterval);
          await tester.tapAt(barCenter);
          await tester.pumpAndSettle();
          expect(
            recipe.colorSlices.first.targetHueDeg,
            closeTo(_initialTargetHueDeg, _floatTol),
          );
        },
      );

      testWidgets(
        'ToneCurveCanvas, LocalAdjustmentMasksSection, OpticalMistSubSection, VideoTimelineScrubberBar, DarkroomVideoTransportCapsule, RotaryDialWheel & QuickFilmStockStrip support multi-modal mouse wheel/drag/cursor/reset',
        (tester) async {
          const bridge = FilmicBridgeService();
          final baseRecipe = bridge.presetForStock(FilmStockId.chrome64).recipe;
          var curveRecipe = baseRecipe;
          var maskRecipe = baseRecipe.copyWith(
            localLayers: <LocalAdjustmentLayer>[
              LocalAdjustmentLayerCopyX.defaultForKind(
                LocalMaskKind.linearGradient,
              ),
            ],
          );
          var mistRecipe = baseRecipe.copyWith(
            opticalMistProfile: OpticalMistProfile.softMicro,
            opticalMistStrength: 0.35,
          );
          var scrubbedMs = 2000;
          var steppedFrames = 0;
          var transportFrac = 0.4;
          var rotarySteps = 0;
          final catalog = bridge.loadFilmStockCatalog();
          var activeStock = catalog.first.id;

          await tester.pumpWidget(
            MaterialApp(
              theme: FilmicTheme.buildDarkTheme(),
              home: Scaffold(
                body: StatefulBuilder(
                  builder: (context, setState) => SingleChildScrollView(
                    child: Column(
                      children: <Widget>[
                        ToneCurveCanvasCard(
                          curveSamples: bridge.evaluateToneCurves(curveRecipe),
                          midpointPivot: 0.5,
                          toner: curveRecipe.typedDarkroomToner,
                          recipe: curveRecipe,
                          baselineRecipe: baseRecipe,
                          onUpdateRecipe: (r) =>
                              setState(() => curveRecipe = r),
                        ),
                        LocalAdjustmentMasksSection(
                          recipe: maskRecipe,
                          onUpdateRecipe: (r) => setState(() => maskRecipe = r),
                        ),
                        OpticalMistSubSection(
                          recipe: mistRecipe,
                          baselineRecipe: baseRecipe,
                          onUpdateRecipe: (r) => setState(() => mistRecipe = r),
                        ),
                        VideoTimelineScrubberBar(
                          clip: _makeScrubberVideoClip(
                            selectedTimeMs: scrubbedMs,
                          ),
                          onSelectFrame: (_) {},
                          onToggleKeyframe: () {},
                          onSeekTimeMs: (ms) => setState(() => scrubbedMs = ms),
                          onStepFrame: (d) =>
                              setState(() => steppedFrames += d),
                        ),
                        DarkroomVideoTransportCapsule(
                          playTooltip: 'Play',
                          playIconKind: VideoTransportIconKind.play,
                          onTogglePlayPause: () {},
                          elapsedLabel: '0:02',
                          durationLabel: '0:05',
                          progressFraction: transportFrac,
                          keyframeFractions: const <double>[],
                          onScrubFraction: (f) =>
                              setState(() => transportFrac = f),
                        ),
                        RotaryDialWheel(
                          parameterCode: 'EV',
                          parameterLabel: 'Exposure',
                          formattedValue: '0.0',
                          normalizedPosition: 0.5,
                          onStepDelta: (d) => setState(() => rotarySteps += d),
                        ),
                        QuickFilmStockStrip(
                          catalog: catalog,
                          activeStockId: activeStock,
                          onSelectStock: (s) => setState(() => activeStock = s),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          );
          await tester.pumpAndSettle();

          // 1. ToneCurveCanvas drag + double-tap reset.
          final curveFinder = find.byKey(
            ToneCurveCanvasCard.interactiveCanvasKey,
          );
          await tester.ensureVisible(curveFinder);
          await tester.drag(curveFinder, const Offset(0.0, -40.0));
          await tester.pump();
          expect(curveRecipe, isNot(equals(baseRecipe)));
          final curveCenter = tester.getCenter(curveFinder);
          await tester.tapAt(curveCenter);
          await tester.pump(_doubleTapInterval);
          await tester.tapAt(curveCenter);
          await tester.pumpAndSettle();
          expect(
            curveRecipe.shadowLift,
            closeTo(baseRecipe.shadowLift, _floatTol),
          );

          // 2. LocalAdjustmentMasksSection dial resizeLeftRight cursor + wheel + double-tap reset.
          final maskEvFinder = find.byKey(
            GradingToolsKeys.localMaskExposureDial,
          );
          await tester.ensureVisible(maskEvFinder);
          expect(
            _nearestMouseRegionFor(tester, maskEvFinder).cursor,
            equals(SystemMouseCursors.resizeLeftRight),
          );
          final mouse = TestPointer(3, PointerDeviceKind.mouse);
          final maskCenter = tester.getCenter(maskEvFinder);
          await tester.sendEventToBinding(mouse.hover(maskCenter));
          await tester.sendEventToBinding(
            mouse.scroll(const Offset(0.0, _wheelUpDy)),
          );
          await tester.pump();
          expect(maskRecipe.localLayers.first.exposureEv, greaterThan(0.0));

          // 3. OpticalMistSubSection dial wheel.
          final mistDial = find.byKey(S79GradingKeys.opticalMistStrengthDial);
          await tester.ensureVisible(mistDial);
          final beforeMist = mistRecipe.opticalMistStrength;
          await tester.sendEventToBinding(
            mouse.hover(tester.getCenter(mistDial)),
          );
          await tester.sendEventToBinding(
            mouse.scroll(const Offset(0.0, _wheelUpDy)),
          );
          await tester.pump();
          expect(mistRecipe.opticalMistStrength, greaterThan(beforeMist));

          // 4. VideoTimelineScrubberBar resizeLeftRight cursor + coarse wheel + Shift fine frame step.
          final rulerFinder = find.byKey(
            FilmicFilmLabKeys.videoTimelineScrubRuler,
          );
          await tester.ensureVisible(rulerFinder);
          expect(
            _nearestMouseRegionFor(tester, rulerFinder).cursor,
            equals(SystemMouseCursors.resizeLeftRight),
          );
          final beforeMs = scrubbedMs;
          await tester.sendEventToBinding(
            mouse.hover(tester.getCenter(rulerFinder)),
          );
          await tester.sendEventToBinding(
            mouse.scroll(const Offset(0.0, _wheelUpDy)),
          );
          await tester.pump();
          expect(scrubbedMs, greaterThan(beforeMs));
          await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
          await tester.sendEventToBinding(
            mouse.scroll(const Offset(0.0, _wheelUpDy)),
          );
          await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
          await tester.pump();
          expect(steppedFrames, equals(1));

          // 5. DarkroomVideoTransportCapsule resizeLeftRight cursor + coarse & Shift fine wheel.
          final transportFinder = find.byKey(
            FilmicDarkroomKeys.darkroomVideoTransportProgress,
          );
          await tester.ensureVisible(transportFinder);
          expect(
            _nearestMouseRegionFor(tester, transportFinder).cursor,
            equals(SystemMouseCursors.resizeLeftRight),
          );
          await tester.sendEventToBinding(
            mouse.hover(tester.getCenter(transportFinder)),
          );
          await tester.sendEventToBinding(
            mouse.scroll(const Offset(0.0, _wheelUpDy)),
          );
          await tester.pump();
          expect(transportFrac, closeTo(0.45, _floatTol));
          await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
          await tester.sendEventToBinding(
            mouse.scroll(const Offset(0.0, _wheelDownDy)),
          );
          await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
          await tester.pump();
          expect(transportFrac, closeTo(0.44, _floatTol));

          // 6. RotaryDialWheel drag (resize) cursor + wheel.
          final rotaryFinder = find.byKey(
            FilmicViewfinderKeys.rotaryDialGestureArea,
          );
          await tester.ensureVisible(rotaryFinder);
          expect(
            _nearestMouseRegionFor(tester, rotaryFinder).cursor,
            equals(SystemMouseCursors.resizeLeftRight),
          );
          await tester.sendEventToBinding(
            mouse.hover(tester.getCenter(rotaryFinder)),
          );
          await tester.sendEventToBinding(
            mouse.scroll(const Offset(0.0, _wheelUpDy)),
          );
          await tester.pump();
          expect(rotarySteps, equals(1));

          // 7. QuickFilmStockStrip horizontal trackpad scrollDelta.dx steps stock via pointerSignalResolver.
          final stripFinder = find.byKey(
            FilmicViewfinderKeys.quickFilmStockStrip,
          );
          await tester.ensureVisible(stripFinder);
          final stockBefore = activeStock;
          await tester.sendEventToBinding(
            mouse.hover(tester.getCenter(stripFinder)),
          );
          await tester.sendEventToBinding(
            mouse.scroll(const Offset(_wheelRightDx, 0.0)),
          );
          await tester.pump();
          expect(activeStock, isNot(equals(stockBefore)));
        },
      );
    },
  );
}
